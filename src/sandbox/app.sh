#!/bin/bash
# Copyright © 2026 Goulielmos (for the Anhaven Project)
# SPDX-License-Identifier: GPL-3.0-only

set -euo pipefail
ulimit -c 0
HERE=$(cd "$(dirname "$0")" && pwd)
PROGRAMS=${NEPANTLA_PROGRAMS:?}
DATA=${NEPANTLA_DATA:?}
H=/run/host
[ -d "$H/usr" ] || H=
mkdir -p "$DATA/home" "$DATA/logs"
GROUP=/sys/fs/cgroup$(sed -n 's/^0:://p' /proc/self/cgroup)
script=run-app.sh
[ "${1:-}" = trim ] && script=trim.sh
args=(--ro-bind "$H/usr" /usr --symlink usr/lib64 /lib64 --symlink usr/lib /lib
  --symlink usr/bin /bin --symlink usr/sbin /sbin --ro-bind "$H/etc" /etc
  --proc /proc --dev /dev --ro-bind /sys /sys --tmpfs /tmp --tmpfs /run
  --perms 0700 --tmpfs /run/user/1000 --ro-bind "$HERE/$script" "/nepantla/programs/$script"
  --ro-bind "$PROGRAMS/nepantla-compositor" /nepantla/programs/nepantla-compositor
  --ro-bind "$PROGRAMS/nepantla-worker" /nepantla/programs/nepantla-worker
  --ro-bind "$PROGRAMS/nepantla-rtc" /nepantla/programs/nepantla-rtc
  --ro-bind "$PROGRAMS/nepantla-rtc-sound" /nepantla/programs/nepantla-rtc-sound
  --ro-bind "$PROGRAMS/extension" /nepantla/programs/extension
  --ro-bind "$PROGRAMS/gstreamer" /nepantla/programs/gstreamer
  --bind "$DATA/home" /nepantla/home --bind "$DATA/logs" /nepantla/logs
  --unshare-all --die-with-parent --new-session
  --clearenv --setenv PATH /usr/bin:/usr/sbin --setenv HOME /nepantla/home
  --setenv XDG_RUNTIME_DIR /run/user/1000 --setenv LANG C.UTF-8
  --setenv GTK_A11Y none --setenv NO_AT_BRIDGE 1
  --setenv DBUS_SESSION_BUS_ADDRESS disabled: --setenv DBUS_SYSTEM_BUS_ADDRESS disabled: --setenv GTK_USE_PORTAL 0 --setenv GIO_USE_VFS local
  --setenv GIO_USE_NETWORK_MONITOR base
  --setenv WEBKIT_GST_ALLOW_PLAYBACK_OF_INVISIBLE_VIDEOS 1 --setenv WEBKIT_GST_MAX_NUMBER_OF_AUDIO_OUTPUT_CHANNELS 2
  --setenv GST_PLUGIN_PATH /nepantla/programs/gstreamer --setenv NEPANTLA_RTC_MEDIA /run/user/1000/nepantla-control-bridge/nepantla-rtc-media --setenv WEBKIT_GST_ALLOWED_URI_PROTOCOLS content,nepantla-app
  --setenv GDK_BACKEND wayland --setenv WAYLAND_DISPLAY nepantla-0)
[ -f "$GROUP/memory.max" ] && args+=(--ro-bind "$GROUP" /sys/fs/cgroup)
[ "$script" = trim.sh ] && exec bwrap "${args[@]}" --ro-bind "$PROGRAMS/nepantla-broker" /nepantla/programs/nepantla-broker -- /bin/bash /nepantla/programs/trim.sh "$2"
if [ "${NEPANTLA_GPU:-0}" = 1 ]; then
  args+=(--dev-bind /dev/dri /dev/dri --setenv GSK_RENDERER "${NEPANTLA_GSK_RENDERER:-gl}")
  for v in NEPANTLA_MODIFIERS NEPANTLA_DRM_NODE; do [ -n "${!v:-}" ] && args+=(--setenv "$v" "${!v}"); done
else
  args+=(--setenv GSK_RENDERER cairo --setenv LIBGL_ALWAYS_SOFTWARE 1 --setenv WEBKIT_DMABUF_RENDERER_FORCE_SHM 1 --setenv WEBKIT_SKIA_ENABLE_CPU_RENDERING 1)
fi
[ "${1:-}" = plugins ] && exec bwrap "${args[@]}" --setenv GST_REGISTRY /nepantla/home/list -- /nepantla/programs/nepantla-rtc-sound plugins "$2"
[ -d "${NEPANTLA_PLUGINS:-}" ] && args+=(--ro-bind "$NEPANTLA_PLUGINS" /nepantla/plugins --setenv GST_REGISTRY /nepantla/plugins/list)
[ -n "${NEPANTLA_PACE:-}" ] && args+=(--setenv NEPANTLA_PACE "$NEPANTLA_PACE")
exec bwrap "${args[@]}" -- /bin/bash /nepantla/programs/run-app.sh
