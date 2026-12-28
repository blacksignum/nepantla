// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

use std::ffi::OsStr;
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use crate::echo;

const GOOD: i32 = 0;
const FAILED: i32 = 1;
const OLD: i32 = 2;
const NONE: i32 = 3;

fn folder(sum: &mut DefaultHasher, dir: &Path) {
    let mut files: Vec<PathBuf> = fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).collect();
    files.sort();
    for f in files {
        let seen = fs::metadata(&f).ok().map(|m| (m.len(), m.ino(), m.modified().ok()));
        (f, seen).hash(sum);
    }
}

fn system() -> Option<u64> {
    let library = echo::place()?;
    let mut sum = DefaultHasher::new();
    fs::read("/usr/lib/os-release").unwrap_or_default().hash(&mut sum);
    folder(&mut sum, &library.with_file_name("gstreamer-1.0"));
    for dir in std::env::split_paths(&std::env::var_os("GST_PLUGIN_PATH").unwrap_or_default()) {
        folder(&mut sum, &dir);
    }
    let mut devices: Vec<_> = fs::read_dir("/dev/dri").into_iter().flatten().flatten().map(|e| e.file_name()).collect();
    devices.sort();
    devices.hash(&mut sum);
    Some(sum.finish())
}

fn stamp(system: u64, list: &[u8]) -> String {
    let mut sum = DefaultHasher::new();
    list.hash(&mut sum);
    format!("{system:016x} {:016x}\n", sum.finish())
}

fn built(system_before: u64, list: &Path) -> io::Result<i32> {
    if !echo::list_plugins() {
        return Ok(FAILED);
    }
    let bytes = fs::read(list)?;
    if bytes.is_empty() || system() != Some(system_before) {
        return Ok(FAILED);
    }
    fs::write(list.with_file_name("stamp"), stamp(system_before, &bytes))?;
    Ok(GOOD)
}

pub fn command(what: Option<&OsStr>) -> i32 {
    let (Some(system), Some(list)) = (system(), std::env::var_os("GST_REGISTRY").map(PathBuf::from)) else { return NONE };
    if what.is_some_and(|w| w == "build") {
        return built(system, &list).unwrap_or(FAILED);
    }
    match (fs::read(&list), fs::read_to_string(list.with_file_name("stamp"))) {
        (Ok(bytes), Ok(old)) if old == stamp(system, &bytes) => GOOD,
        _ => OLD,
    }
}
