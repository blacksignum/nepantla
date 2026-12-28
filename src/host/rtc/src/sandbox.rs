// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

/// `open` controls the process's dumpable flag. The core file size limit is always set to zero.
pub fn close(open: bool) {
    // SAFETY: plain system calls with constant or local arguments.
    unsafe {
        libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0);
        libc::prctl(libc::PR_SET_DUMPABLE, i32::from(open), 0, 0, 0);
        let none = libc::rlimit { rlim_cur: 0, rlim_max: 0 };
        libc::setrlimit(libc::RLIMIT_CORE, &none);
        let mut files = none;
        if libc::getrlimit(libc::RLIMIT_NOFILE, &mut files) == 0 {
            files.rlim_cur = files.rlim_max;
            libc::setrlimit(libc::RLIMIT_NOFILE, &files);
        }
        landlock();
        if !seccomp() {
            log::warn!("seccomp refused: {}", std::io::Error::last_os_error());
        }
    }
}

/// Request Landlock restrictions on filesystem access, TCP bind and connect, abstract sockets and signals where
/// supported by the kernel.
unsafe fn landlock() {
    #[repr(C)]
    struct Rules {
        fs: u64,
        net: u64,
        scoped: u64,
    }
    unsafe {
        let abi = libc::syscall(libc::SYS_landlock_create_ruleset, 0usize, 0usize, 1u32);
        if abi < 1 {
            log::warn!("landlock is missing");
            return;
        }
        let bits = [13, 14, 15, 15, 16][(abi as usize).min(5) - 1];
        let rules = Rules {
            fs: (1u64 << bits) - 1,
            net: if abi >= 4 { 3 } else { 0 },
            scoped: if abi >= 6 { 3 } else { 0 },
        };
        let size = [8usize, 8, 8, 16, 16, 24][(abi as usize).min(6) - 1];
        let fd = libc::syscall(libc::SYS_landlock_create_ruleset, &rules as *const Rules, size, 0u32);
        if fd < 0 || libc::syscall(libc::SYS_landlock_restrict_self, fd, 0u32) != 0 {
            log::warn!("landlock refused");
        }
        if fd >= 0 {
            libc::close(fd as i32);
        }
    }
}

#[cfg(any(target_arch = "x86_64", target_arch = "x86", target_arch = "aarch64"))]
fn seccomp() -> bool {
    #[cfg(target_arch = "x86_64")]
    const ARCH: u32 = 0xc000_003e;
    #[cfg(target_arch = "x86")]
    const ARCH: u32 = 0x4000_0003;
    #[cfg(target_arch = "aarch64")]
    const ARCH: u32 = 0xc000_00b7;
    let op = |code: u32, jt, jf, k| libc::sock_filter { code: code as u16, jt, jf, k };
    let load = |offset| op(libc::BPF_LD | libc::BPF_W | libc::BPF_ABS, 0, 0, offset);
    let eq = |n, yes, no| op(libc::BPF_JMP | libc::BPF_JEQ | libc::BPF_K, yes, no, n);
    let ret = |action| op(libc::BPF_RET | libc::BPF_K, 0, 0, action);
    let deny = ret(libc::SECCOMP_RET_ERRNO | libc::EPERM as u32);
    let mut code = vec![load(4), eq(ARCH, 1, 0), deny, load(0)];
    #[cfg(target_arch = "x86_64")]
    code.extend([op(libc::BPF_JMP | libc::BPF_JSET | libc::BPF_K, 0, 1, 0x4000_0000), deny]);
    for nr in [libc::SYS_socket, libc::SYS_socketpair, libc::SYS_connect, libc::SYS_io_uring_setup] {
        code.extend([eq(nr as u32, 0, 1), deny]);
    }
    #[cfg(target_arch = "x86")]
    code.extend([
        eq(libc::SYS_socketcall as u32, 1, 0), ret(libc::SECCOMP_RET_ALLOW), load(16),
        eq(1, 0, 1), deny, eq(3, 0, 1), deny, eq(8, 0, 1), deny,
    ]);
    code.push(ret(libc::SECCOMP_RET_ALLOW));
    let program = libc::sock_fprog { len: code.len() as u16, filter: code.as_mut_ptr() };
    unsafe { libc::prctl(libc::PR_SET_SECCOMP, libc::SECCOMP_MODE_FILTER, &program, 0, 0) == 0 }
}

#[cfg(not(any(target_arch = "x86_64", target_arch = "x86", target_arch = "aarch64")))]
fn seccomp() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use std::io::{Error, ErrorKind::PermissionDenied};

    #[test]
    fn nothing_is_left() {
        // Apply restrictions on a separate thread so other tests retain filesystem access.
        let r = std::thread::spawn(move || unsafe {
            libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0);
            super::landlock();
            assert!(super::seccomp());
            let made = std::fs::File::create(std::env::temp_dir().join("nepantla-rtc-test")).map(drop);
            let read = std::fs::File::open("/etc/passwd").map(drop);
            let ran = std::process::Command::new("/usr/bin/true").status().map(drop);
            for nr in [libc::SYS_socket, libc::SYS_socketpair, libc::SYS_connect, libc::SYS_io_uring_setup] {
                assert_eq!(libc::syscall(nr, -1, 0, 0, 0), -1);
                assert_eq!(Error::last_os_error().raw_os_error(), Some(libc::EPERM));
            }
            #[cfg(target_arch = "x86_64")]
            {
                assert_eq!(libc::syscall(libc::SYS_getpid | 0x4000_0000), -1);
                assert_eq!(Error::last_os_error().raw_os_error(), Some(libc::EPERM));
            }
            [made, read, ran].map(|r| r.map_err(|e| e.kind()))
        });
        assert_eq!(r.join().unwrap(), [Err(PermissionDenied); 3]);
    }
}
