#!/bin/bash
# Copyright © 2026 Goulielmos (for the Anhaven Project)
# SPDX-License-Identifier: GPL-3.0-only

set -u
H=/nepantla/home D=$H/.local/share/webkitgtk
used() { local n; n=$(/nepantla/programs/nepantla-broker --size 0 "$H" /nepantla/logs 2>/dev/null); [ -n "$n" ] && echo $((${n/$'\n'/+})); }
erase() { /nepantla/programs/nepantla-broker --erase "$@" 2>/dev/null; }
over() { local n; n=$(used) && [ "$n" -gt "$1" ]; }
erase "" "$H/.nepantla-files" "$H/.cache/webkitgtk/WebKitCache" /nepantla/logs/*
for e in "$H/.cache"/*; do
  case "${e##*/}" in nepantla-* | webkitgtk) ;; *) erase "" "$e" ;; esac
done
if over "$1"; then
  while read -r _ site; do
    erase "" "${site%/}"
    case "$site" in */CacheStorage/*) erase "" "$D/serviceworkers" ;; esac
    over "$1" || break
  done < <(for site in "$D/storage"/*/ "$H/.cache/webkitgtk/CacheStorage"/*/; do
    [ -L "${site%/}" ] || echo "$(find "$site" -type f -printf '%T@\n' | sort -n | tail -n 1 | grep . || echo 0) $site"
  done | sort -n)
fi
over "$1" && erase "$D/cookies" "$H"
used
