#!/bin/bash
# Copyright © 2026 Goulielmos (for the Anhaven Project)
# SPDX-License-Identifier: GPL-3.0-only

set -u
export NEPANTLA_CONTROL=/run/user/1000/nepantla-control
for log in compositor worker; do
  [ "$(stat -c %s "/nepantla/logs/$log.log" 2>/dev/null || echo 0)" -gt 1048576 ] && mv -f "/nepantla/logs/$log.log" "/nepantla/logs/$log.old"
done
NEPANTLA_LINK=3 /nepantla/programs/nepantla-compositor - 540 960 4<&- 5<&- 2>>/nepantla/logs/compositor.log &
compositor=$!
exec 3<&-
until [ -S "$NEPANTLA_CONTROL-bridge/page.sock" ]; do
  kill -0 $compositor 2>/dev/null || exit 1
  sleep 0.01
done
until NEPANTLA_LINK=4 NEPANTLA_NET=5 /nepantla/programs/nepantla-worker >>/nepantla/logs/worker.log 2>&1; do
  kill -0 $compositor 2>/dev/null || exit 1
  sleep 0.2
done
kill -TERM $compositor
for _ in {1..200}; do
  grep -qs '^WebKitNetwork' /proc/[0-9]*/comm || break
  sleep 0.01
done
wait
