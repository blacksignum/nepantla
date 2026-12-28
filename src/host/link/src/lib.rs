// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

use std::ffi::CString;
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::time::Duration;

const HAND: u32 = 1;
const ASK: u32 = 2;
const CLOSE: u32 = 3;

pub enum Order {
    Hand(OwnedFd),
    Ask(u32),
    Close,
}

pub struct Answer {
    pub id: u32,
    pub open: u32,
    pub idle: Duration,
}

pub fn check(r: i32) -> io::Result<i32> {
    if r < 0 { Err(io::Error::last_os_error()) } else { Ok(r) }
}

pub fn retry(e: &io::Error) -> bool {
    matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted)
}

pub fn from_env(name: &str) -> Option<OwnedFd> {
    let fd: RawFd = std::env::var(name).ok()?.parse().ok()?;
    check(unsafe { libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC) }).ok()?;
    Some(unsafe { OwnedFd::from_raw_fd(fd) })
}

pub fn pair() -> io::Result<(OwnedFd, OwnedFd)> {
    let mut p = [0; 2];
    let kind = libc::SOCK_SEQPACKET | libc::SOCK_CLOEXEC | libc::SOCK_NONBLOCK;
    check(unsafe { libc::socketpair(libc::AF_UNIX, kind, 0, p.as_mut_ptr()) })?;
    Ok(unsafe { (OwnedFd::from_raw_fd(p[0]), OwnedFd::from_raw_fd(p[1])) })
}

pub fn send_order(link: &OwnedFd, order: &Order) -> io::Result<()> {
    let (words, fd) = match order {
        Order::Hand(fd) => ([HAND, 0], Some(fd.as_raw_fd())),
        Order::Ask(id) => ([ASK, *id], None),
        Order::Close => ([CLOSE, 0], None),
    };
    send_with_fds(link.as_raw_fd(), &bytes(&words), fd.as_slice())
}

pub fn next_order(link: &OwnedFd) -> io::Result<Order> {
    loop {
        let mut m = [0u8; 8];
        let (n, fd) = recv_with_fd(link.as_raw_fd(), &mut m);
        if n < 0 {
            return Err(io::Error::last_os_error());
        }
        match (n, word(&m, 0), fd) {
            (0, ..) | (8, CLOSE, _) => return Ok(Order::Close),
            (8, HAND, Some(fd)) => return Ok(Order::Hand(fd)),
            (8, ASK, _) => return Ok(Order::Ask(word(&m, 1))),
            _ => {}
        }
    }
}

pub fn send_answer(link: &OwnedFd, a: &Answer) -> io::Result<()> {
    let idle = a.idle.as_millis().min(u32::MAX as u128) as u32;
    send_with_fds(link.as_raw_fd(), &bytes(&[a.id, a.open, idle]), &[])
}

pub fn next_answer(link: &OwnedFd) -> io::Result<Option<Answer>> {
    loop {
        let mut m = [0u8; 12];
        match recv_with_fd(link.as_raw_fd(), &mut m).0 {
            0 => return Ok(None),
            12 => {
                let idle = Duration::from_millis(word(&m, 2) as u64);
                return Ok(Some(Answer { id: word(&m, 0), open: word(&m, 1), idle }));
            }
            n if n < 0 => return Err(io::Error::last_os_error()),
            _ => {}
        }
    }
}

fn bytes(words: &[u32]) -> Vec<u8> {
    words.iter().flat_map(|w| w.to_ne_bytes()).collect()
}

fn word(m: &[u8], i: usize) -> u32 {
    u32::from_ne_bytes(m[4 * i..4 * i + 4].try_into().unwrap())
}

pub fn listen(path: &Path, kind: i32) -> io::Result<OwnedFd> {
    let name = CString::new(path.as_os_str().as_bytes())?;
    let mut sa: libc::sockaddr_un = unsafe { std::mem::zeroed() };
    sa.sun_family = libc::AF_UNIX as libc::sa_family_t;
    if name.as_bytes().len() >= sa.sun_path.len() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "socket path too long"));
    }
    for (d, s) in sa.sun_path.iter_mut().zip(name.as_bytes()) {
        *d = *s as libc::c_char;
    }
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    let len = std::mem::size_of::<libc::sockaddr_un>() as libc::socklen_t;
    unsafe {
        let fd = OwnedFd::from_raw_fd(check(libc::socket(libc::AF_UNIX, kind | libc::SOCK_CLOEXEC | libc::SOCK_NONBLOCK, 0))?);
        check(libc::bind(fd.as_raw_fd(), (&raw const sa).cast(), len))?;
        check(libc::listen(fd.as_raw_fd(), 64))?;
        check(libc::chmod(name.as_ptr(), 0o666))?;
        Ok(fd)
    }
}

pub fn recv_with_fd(sock: RawFd, buf: &mut [u8]) -> (isize, Option<OwnedFd>) {
    let mut iov = libc::iovec { iov_base: buf.as_mut_ptr().cast(), iov_len: buf.len() };
    let mut control = [0u64; 8];
    let mut mh: libc::msghdr = unsafe { std::mem::zeroed() };
    mh.msg_iov = &mut iov;
    mh.msg_iovlen = 1;
    mh.msg_control = control.as_mut_ptr().cast();
    mh.msg_controllen = std::mem::size_of_val(&control);
    let n = unsafe { libc::recvmsg(sock, &mut mh, libc::MSG_DONTWAIT | libc::MSG_CMSG_CLOEXEC) };
    let mut first = None;
    if n >= 0 {
        unsafe {
            let mut c = libc::CMSG_FIRSTHDR(&mh);
            while !c.is_null() {
                if (*c).cmsg_level == libc::SOL_SOCKET && (*c).cmsg_type == libc::SCM_RIGHTS {
                    let k = ((*c).cmsg_len - libc::CMSG_LEN(0) as usize) / std::mem::size_of::<RawFd>();
                    for i in 0..k {
                        let fd = std::ptr::read_unaligned(libc::CMSG_DATA(c).cast::<RawFd>().add(i));
                        let fd = OwnedFd::from_raw_fd(fd);
                        first.get_or_insert(fd);
                    }
                }
                c = libc::CMSG_NXTHDR(&mh, c);
            }
        }
    }
    (n, first)
}

pub fn send_with_fds(sock: RawFd, bytes: &[u8], fds: &[RawFd]) -> io::Result<()> {
    let mut iov = libc::iovec { iov_base: bytes.as_ptr() as *mut _, iov_len: bytes.len() };
    let space = unsafe { libc::CMSG_SPACE((fds.len() * std::mem::size_of::<RawFd>()) as u32) } as usize;
    let mut control = vec![0u64; space.div_ceil(8).max(1)];
    let mut mh: libc::msghdr = unsafe { std::mem::zeroed() };
    mh.msg_iov = &mut iov;
    mh.msg_iovlen = 1;
    if !fds.is_empty() {
        mh.msg_control = control.as_mut_ptr().cast();
        mh.msg_controllen = space;
        unsafe {
            let c = libc::CMSG_FIRSTHDR(&mh);
            (*c).cmsg_level = libc::SOL_SOCKET;
            (*c).cmsg_type = libc::SCM_RIGHTS;
            (*c).cmsg_len = libc::CMSG_LEN((fds.len() * std::mem::size_of::<RawFd>()) as u32) as usize;
            std::ptr::copy_nonoverlapping(fds.as_ptr(), libc::CMSG_DATA(c).cast(), fds.len());
        }
    }
    let n = unsafe { libc::sendmsg(sock, &mh, libc::MSG_NOSIGNAL | libc::MSG_DONTWAIT) };
    if n < 0 {
        return Err(io::Error::last_os_error());
    }
    if n as usize == bytes.len() { Ok(()) } else { Err(io::ErrorKind::WriteZero.into()) }
}
