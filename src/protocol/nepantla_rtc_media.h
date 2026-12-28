// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

#pragma once
#include <stdint.h>

// A "devices" request returns a SOCK_STREAM socket. Read one line per device with recv.
//   camera \t ID \t front|back|external \t WxH@FPS,WxH@FPS,...
//   microphone \t ID \t RATES        speaker \t ID
// A blank line ends the list. The app sends a complete replacement list when devices change or rotation affects
// camera resolutions. Request a new list if the socket closes.
//   camera ID WIDTH HEIGHT FPS       microphone RATE CHANNELS       speaker RATE CHANNELS
// Audio runs at 48000 Hz. The app closes the socket if access is denied or the device disconnects. The client closes
// it when finished.
enum { NEPANTLA_NETF_MEDIA = 524288 };

enum {
    // Camera, app -> page. RING passes a sealed memfd via SCM_RIGHTS with `a` slots of `b` bytes each.
    // Frame dimensions are `c >> 16` by `c & 0xffff` pixels. The first RING confirms that the camera is open.
    // The socket may arrive while permission is pending. A size change triggers a new RING.
    // Each NV12 slot has a row stride of `(width + 3) & ~3` bytes. Interleaved chroma follows `(height + 1) & ~1` luma rows.
    NEPANTLA_MEDIA_RING = 5,
    NEPANTLA_MEDIA_FRAME = 6,   // a = slot, b = number of the frame, t = when it was taken; the app leaves the slot alone.
                                // From the worker on, c = 1: copy it and give the slot back at once
    NEPANTLA_MEDIA_RELEASE = 7, // page -> app: slot a of the ring b (0 for the first RING of this socket, 1 for the next...)
    // Sound, S16LE interleaved, 10 ms at a time: a = frames, then the samples; from the microphone t = when the first
    // sample was heard.
    NEPANTLA_MEDIA_PCM = 8,
    // Speaker feedback from the app to the page. Field t counts frames consumed since the socket opened. Field a
    // reports the frames still in transit, or zero if unknown. Updates arrive about every 10 ms and drive the
    // playback clock.
    NEPANTLA_MEDIA_PLAYED = 9,
    NEPANTLA_MEDIA_GONE = 10,  // app -> page: the device is gone; the socket closes next
    // A pause from the page stops output until the next PCM block. A pause from the app signals permanent audio
    // focus loss and asks the page to pause media playback.
    NEPANTLA_MEDIA_PAUSE = 11,
};

struct nepantla_media {
    uint32_t kind, a, b, c;
    int64_t t; // CLOCK_MONOTONIC in ns, except for PLAYED, which counts frames
};

_Static_assert(sizeof(struct nepantla_media) == 24, "nepantla_media layout changed");
