// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

use std::ffi::{CStr, CString};
use std::net::IpAddr;

use gtk::glib;
use webkit6::soup;

const MAX_PAIR: usize = 4096;
const MAX_ATTRIBUTE: usize = 1024;
const MAX_AGE_S: i64 = 400 * 24 * 3600;
const MONTHS: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
const PREFIXES: [(&str, bool, bool); 4] =
    [("__secure-", false, false), ("__host-http-", true, true), ("__http-", false, true), ("__host-", true, false)];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Expiry {
    Session,
    At(i64),
    Past,
}

pub struct Target {
    pub scheme: String,
    pub host: String,
    pub path: String,
    pub secure: bool,
    pub local: bool,
    pub lookup: String,
}

#[derive(Default)]
pub struct Line {
    pub name: String,
    pub value: String,
    pub secure: bool,
    pub http_only: bool,
    partitioned: bool,
    path: String,
    domain: String,
    expires: String,
    max_age: String,
    same_site: String,
}

pub struct Canonical {
    pub name: String,
    pub value: String,
    pub domain: String,
    pub path: String,
    pub expiry: Expiry,
    pub secure: bool,
    pub http_only: bool,
    pub same_site: soup::SameSitePolicy,
}

fn blank(c: char) -> bool {
    c == ' ' || c == '\t'
}

fn has_control(s: &str) -> bool {
    s.bytes().any(|c| c < 0x20 || c == 0x7f)
}

fn prefixed(s: &str) -> Option<(bool, bool)> {
    let s = s.to_ascii_lowercase();
    PREFIXES.iter().find(|p| s.starts_with(p.0)).map(|p| (p.1, p.2))
}

fn is_ip(host: &str) -> bool {
    host.parse::<IpAddr>().is_ok()
}

fn normal(url: &str) -> Option<glib::Uri> {
    if url.contains('\0') {
        return None;
    }
    let ascii: String = url.bytes().map(|b| if b.is_ascii() { char::from(b).to_string() } else { format!("%{b:02X}") }).collect();
    let url = webkit6::URIRequest::new(&ascii).uri()?;
    let uri = glib::Uri::parse(&url, glib::UriFlags::ENCODED).ok()?;
    valid(&uri.host()?).then_some(uri)
}

fn valid(host: &str) -> bool {
    if host.is_empty() || is_ip(host) {
        return true;
    }
    let last = host.trim_end_matches('.').rsplit('.').next().unwrap_or("");
    let number = !last.is_empty() && last.bytes().all(|c| c.is_ascii_digit());
    let wrong = |c: u8| !c.is_ascii_graphic() || c.is_ascii_uppercase() || b"%<>[]^|\\:".contains(&c);
    !number && !host.bytes().any(wrong)
}

pub fn base_domain(host: &str) -> Option<String> {
    let name = CString::new(host).ok()?;
    let base = unsafe { soup::ffi::soup_tld_get_base_domain(name.as_ptr(), std::ptr::null_mut()) };
    if !base.is_null() {
        return Some(unsafe { CStr::from_ptr(base) }.to_string_lossy().into_owned());
    }
    let labels: Vec<&str> = host.split('.').collect();
    let [.., second, top] = labels.as_slice() else { return None };
    (!second.is_empty() && !top.is_empty() && !soup::tld_domain_is_public_suffix(top)).then(|| format!("{second}.{top}"))
}

impl Target {
    pub fn new(url: &str) -> Option<Target> {
        let uri = normal(url)?;
        let scheme = uri.scheme().to_string();
        let secure = match scheme.as_str() {
            "http" | "ws" => false,
            "https" | "wss" => true,
            _ => return None,
        };
        let host = uri.host().filter(|h| !h.is_empty())?.to_string();
        let path = Some(uri.path().to_string()).filter(|p| !p.is_empty()).unwrap_or_else(|| "/".to_owned());
        let local = host == "localhost"
            || host.ends_with(".localhost")
            || host.parse::<IpAddr>().is_ok_and(|a| a.is_loopback());
        let shown = if host.contains(':') { format!("[{host}]") } else { host.clone() };
        let lookup = format!("{}://{shown}{path}", if secure || local { "https" } else { "http" });
        Some(Target { scheme, host, path, secure, local, lookup })
    }

    fn domain(&self, attribute: &str) -> Option<String> {
        if self.host.ends_with("..") {
            return None;
        }
        let bare = attribute.strip_prefix('.').unwrap_or(attribute);
        let same = self.host.eq_ignore_ascii_case(attribute) || self.host.eq_ignore_ascii_case(bare);
        let ip = is_ip(&self.host);
        if attribute.is_empty() || (ip && same) {
            return Some(self.host.clone());
        }
        if ip || attribute.contains(['%', ':', '/', '\\', '?', '#', '@']) {
            return None;
        }
        let Some(base) = base_domain(&self.host) else {
            return (self.host == bare.to_ascii_lowercase()).then(|| self.host.clone());
        };
        let asked = normal(&format!("http://{bare}/"))?.host()?.to_string();
        if base_domain(&asked)? != base {
            return None;
        }
        let dotted = format!(".{asked}");
        (self.host == asked || self.host.ends_with(&dotted)).then_some(dotted)
    }

    fn default_path(&self) -> String {
        match self.path.rfind('/') {
            None | Some(0) => "/".to_owned(),
            Some(i) => self.path[..i].to_owned(),
        }
    }
}

impl Line {
    pub fn parse(line: &str) -> Option<Line> {
        if line.contains(['\n', '\r', '\0']) {
            return None;
        }
        let mut parts = line.split(';');
        let first = parts.next()?;
        let (name, value) = first.split_once('=').unwrap_or(("", first));
        let (name, value) = (name.trim_matches(blank), value.trim_matches(blank));
        if (name.is_empty() && value.is_empty()) || name.len() + value.len() > MAX_PAIR || has_control(name) || has_control(value) {
            return None;
        }
        if name.is_empty() && value.contains('=') {
            return None;
        }
        let mut l = Line { name: name.to_owned(), value: value.to_owned(), ..Line::default() };
        for part in parts {
            let (key, value) = part.split_once('=').unwrap_or((part, ""));
            let (key, value) = (key.trim_matches(blank), value.trim_matches(blank));
            if has_control(key) || has_control(value) {
                return None;
            }
            if value.len() > MAX_ATTRIBUTE {
                continue;
            }
            match key.to_ascii_lowercase().as_str() {
                "path" => l.path = value.to_owned(),
                "domain" => l.domain = value.to_owned(),
                "expires" => l.expires = value.to_owned(),
                "max-age" => l.max_age = value.to_owned(),
                "samesite" => l.same_site = value.to_ascii_lowercase(),
                "secure" => l.secure = true,
                "httponly" => l.http_only = true,
                "partitioned" => l.partitioned = true,
                _ => {}
            }
        }
        Some(l)
    }

    pub fn canonical(self, t: &Target, secure_url: bool, modern: bool, now_us: i64) -> Option<Canonical> {
        if (self.partitioned && !self.secure) || (modern && self.same_site == "none" && !self.secure) {
            return None;
        }
        let domain = t.domain(&self.domain)?;
        if self.name.is_empty() {
            if prefixed(&self.value).is_some() {
                return None;
            }
        } else if let Some((host, http)) = prefixed(&self.name) {
            let bound = self.path == "/" && (self.domain.is_empty() || (is_ip(&t.host) && t.host == self.domain));
            if !self.secure || !(secure_url || t.local) || (host && !bound) || (http && !self.http_only) {
                return None;
            }
        }
        let path = if self.path.starts_with('/') { self.path.clone() } else { t.default_path() };
        let same_site = match self.same_site.as_str() {
            "strict" => soup::SameSitePolicy::Strict,
            "lax" => soup::SameSitePolicy::Lax,
            "none" if self.secure => soup::SameSitePolicy::None,
            _ if self.secure && !modern => soup::SameSitePolicy::None,
            _ => soup::SameSitePolicy::Lax,
        };
        Some(Canonical {
            expiry: expiry(&self.max_age, &self.expires, now_us),
            name: self.name,
            value: self.value,
            domain,
            path,
            secure: self.secure,
            http_only: self.http_only,
            same_site,
        })
    }
}

fn whole(s: &str) -> Option<i64> {
    let digits = s.strip_prefix('-').unwrap_or(s);
    if digits.is_empty() || !digits.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    Some(s.parse().unwrap_or(if s.starts_with('-') { i64::MIN } else { i64::MAX }))
}

fn expiry(max_age: &str, expires: &str, now_us: i64) -> Expiry {
    let now = (now_us + 999_999) / 1_000_000;
    let at = match whole(max_age) {
        Some(s) if s <= 0 => return Expiry::Past,
        Some(s) => now.saturating_add(s),
        None => match date(expires) {
            Some(at) => at,
            None => return Expiry::Session,
        },
    };
    if at <= now_us / 1_000_000 { Expiry::Past } else { Expiry::At(at.min(now + MAX_AGE_S)) }
}

fn date(s: &str) -> Option<i64> {
    let delimiter = |c: char| c == '\t' || (c.is_ascii() && (' '..='~').contains(&c) && !c.is_ascii_alphanumeric() && c != ':');
    let (mut day, mut month, mut year, mut time) = (None, None, None, None);
    for token in s.split(delimiter).filter(|t| !t.is_empty()) {
        if !token.as_bytes()[0].is_ascii_digit() {
            if month.is_none() {
                let t = token.to_ascii_lowercase();
                month = MONTHS.iter().position(|m| t.starts_with(m)).map(|i| i as i32 + 1);
            }
        } else if token.contains(':') {
            let parts: Vec<Option<i32>> = token.split(':').map(|p| whole(p).and_then(|n| i32::try_from(n).ok())).collect();
            if let (None, [Some(h), Some(m), Some(s)]) = (time, parts.as_slice()) {
                time = Some((*h, *m, *s));
            }
        } else if day.is_none() && token.len() <= 2 {
            day = whole(token).map(|n| n as i32);
        } else if year.is_none() && token.len() <= 5 {
            year = whole(token).map(|n| n as i32);
        }
    }
    let ((hour, minute, second), day, month) = (time?, day?, month?);
    let year = match year? {
        y @ 70..=99 => y + 1900,
        y @ 0..=69 => y + 2000,
        y => y,
    };
    if !(0..24).contains(&hour) || !(0..60).contains(&minute) || !(0..60).contains(&second) || !(1..=31).contains(&day) {
        return None;
    }
    if year > 9999 {
        return Some(i64::MAX);
    }
    glib::DateTime::from_utc(year, month, day, hour, minute, second as f64).ok().map(|d| d.to_unix())
}

pub fn domain_match(domain: &str, host: &str) -> bool {
    host == domain || (domain.starts_with('.') && (&domain[1..] == host || host.ends_with(domain)))
}

pub fn on_path(cookie: &str, path: &str) -> bool {
    !cookie.is_empty()
        && path.starts_with(cookie)
        && (cookie.len() == path.len() || cookie.ends_with('/') || path.as_bytes()[cookie.len()] == b'/')
}
