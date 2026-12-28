// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

#pragma once
#include <stddef.h>
#include <stdint.h>

typedef uint64_t nepantla_u64 __attribute__((aligned(8)));

enum {
    NEPANTLA_FRAME = 1,     // compositor -> app, carries the buffer's pool fd (SCM_RIGHTS)
    NEPANTLA_PRESENTED = 2, // app -> compositor: frame shown; frame callbacks may fire
    NEPANTLA_RELEASE = 3,   // app -> compositor: buffer no longer read; wl_buffer.release
    NEPANTLA_POINTER = 4,   // app -> compositor: pointer event in surface pixels
    NEPANTLA_FRAME_DMABUF = 5,
    NEPANTLA_BUFFER_GONE = 6,
    NEPANTLA_VSYNC = 7,
    NEPANTLA_LOAD = 8,      // app -> compositor: nepantla_load_head, then the URL and, for a page given as text, the page and
                            // its MIME type '\n' history URL; for a request with headers or a body, the body and '\0' "GET"
                            // or "POST" '\n' "name: value\n" for each header
    NEPANTLA_RESIZE = 9,    // app -> compositor: width and height in pixels, pool_size = density * 1000
    NEPANTLA_EVENT = 10,    // compositor -> app: nepantla_event_head, then UTF-8 text (URL, title, or URL '\n' description)
    NEPANTLA_SETTINGS = 11, // app -> compositor: nepantla_settings_head, the user agent, then one line each: fixed font size, text
                            // zoom, charset, the standard, fixed, sans-serif, serif, cursive and fantasy font families,
                            // WebSettings.LOAD_* of the cache, the view's key, WebSettings.MIXED_CONTENT_*, the first scale in
                            // percent, 0 for the page's own, and the color behind the page as an unsigned 0xAARRGGBB in
                            // decimal, empty until the app asks for one
    NEPANTLA_DECIDE = 12,   // app -> compositor: buffer_id = NEPANTLA_EV_NAV request id, pstate = 1 to go on, 0 to stop
    NEPANTLA_NAV = 13,      // app -> compositor: pstate = NEPANTLA_NAV_*
    NEPANTLA_KEYMAP = 14,   // app -> compositor: nepantla_event_head (kind 1 = xkb v1), then the keymap text
    NEPANTLA_KEY = 15,      // app -> compositor: buffer_id = Linux key code, pstate = 1 pressed / 0 released,
                            // width = depressed and height = locked modifiers (NEPANTLA_MOD_*)
    NEPANTLA_FOCUS = 16,    // app -> compositor: pstate = 1 while the view has the keyboard
    NEPANTLA_SCROLL = 17,   // app -> compositor: at px, py; dx vertical, dy horizontal, 120 a wheel step, + down/right
    NEPANTLA_IME = 18,      // app -> compositor: nepantla_event_head (kind = NEPANTLA_IME_*), then UTF-8 text
    NEPANTLA_JS = 19,       // app -> compositor: nepantla_event_head, then the JSON list of the app's interfaces for new documents
    NEPANTLA_EVAL = 20,     // app -> compositor: nepantla_event_head (a = id, 0 for no result; b = 1: a text result
                            // replaces the document), then the script
    NEPANTLA_BIG = 21,      // app -> compositor: nepantla_event_head (a = size) with a memfd holding a message over NEPANTLA_INLINE
    NEPANTLA_PEER = 22,     // compositor -> app: nepantla_event_head with a file descriptor, kind = NEPANTLA_STREAM_*
    NEPANTLA_COMMAND = 23,  // app -> compositor: nepantla_event_head (kind = NEPANTLA_CMD_*, a, b), then its text or bytes
    NEPANTLA_REFUSED = 24,  // app -> compositor: frame_id never shown, its DMA-BUF buffer_id has a layout Android cannot read
    NEPANTLA_TOUCH = 25,    // app -> compositor: nepantla_touch, then a nepantla_finger for each finger down, the one that changed
                            // included
    NEPANTLA_CLIP = 26,     // app -> compositor: nepantla_clip, what Android's clipboard has now
};

enum {
    NEPANTLA_STREAM_CALLS = 0,       // a stream socket of a web process of this view, for its calls
    NEPANTLA_STREAM_RESULTS = 1,     // the same for its results
    NEPANTLA_STREAM_COPIED_HTML = 2, // a pipe with what the page copied, before NEPANTLA_STREAM_COPIED_TEXT
    NEPANTLA_STREAM_COPIED_TEXT = 3,
    NEPANTLA_STREAM_PASTE_HTML = 4,  // a pipe the app writes its clipboard to
    NEPANTLA_STREAM_PASTE_TEXT = 5,
    NEPANTLA_STREAM_PICTURE = 6,     // a stream socket with uint32_t a of NEPANTLA_CMD_PICTURE, width, height, 0, then the rows,
                                     // each pixel B, G, R, A with the colors times A; no size, or no byte: there is no picture
};
enum { NEPANTLA_CLIP_TEXT = 1, NEPANTLA_CLIP_HTML = 2 };
enum { NEPANTLA_TOUCH_DOWN = 0, NEPANTLA_TOUCH_MOVE = 1, NEPANTLA_TOUCH_UP = 2, NEPANTLA_TOUCH_CANCEL = 3 };

enum {
    NEPANTLA_EV_STARTED = 1,         // b & 2 for a page that failed to load
    NEPANTLA_EV_COMMITTED = 2,
    NEPANTLA_EV_FINISHED = 3,        // b & 2 for a load given up before its page: URL, NUL, the URL the app asked for
    NEPANTLA_EV_PROGRESS = 4,
    NEPANTLA_EV_TITLE = 5,
    NEPANTLA_EV_URI = 6,
    NEPANTLA_EV_ERROR = 7,
    NEPANTLA_EV_NAV = 8,
    NEPANTLA_EV_IME = 9,             // a = 1 while a text field takes input, b = purpose | hint << 8 (text-input-v3)
    NEPANTLA_EV_SURROUNDING = 10,    // a = cursor, b = anchor, in bytes; then the text around the cursor
    NEPANTLA_EV_CARET = 11,          // a = x, b = y; then int32 width and height; surface pixels
    NEPANTLA_EV_KEY_UNHANDLED = 12,  // a = Linux key code of a press the page left alone
    NEPANTLA_EV_EVAL_LOST = 13,      // a = NEPANTLA_EVAL id that will have no NEPANTLA_PEER_RESULT, 0 = all up to id b, and
                                     // no NEPANTLA_CMD_DRAWN sent before will be answered
    NEPANTLA_EV_SAME = 14,           // the page went on in the same document; a = 1 through the history, b = 1 where the app
                                     // asked for the address it already had
    NEPANTLA_EV_ENTRY = 15,          // history entry a, b = NEPANTLA_ENTRYF_*; then its URL and, unless flagged as the same, the
                                     // URL shown to the app and the original one, and its title, with '\0' between them
    NEPANTLA_EV_HISTORY = 16,        // the entries sent are in place: a = current entry or -1, b = entries
    NEPANTLA_EV_WINDOW = 17,         // a = window id waiting for NEPANTLA_CMD_ADOPT or REFUSE, b = NEPANTLA_WINDOWF_*; then its URL
    NEPANTLA_EV_CLOSE = 18,          // the page closed its window
    NEPANTLA_EV_DIALOG = 19,         // a = id waiting for NEPANTLA_CMD_ANSWER, b = NEPANTLA_DIALOG_*; then message '\0' default text
    NEPANTLA_EV_CONSOLE = 20,        // a = NEPANTLA_CONSOLE_*, b = line; then source '\0' message
    NEPANTLA_EV_RESOURCE = 21,       // URL of a resource the page loads
    NEPANTLA_EV_RESOURCE_ERROR = 22, // as NEPANTLA_EV_ERROR, for a part of the page
    NEPANTLA_EV_DOWNLOAD = 23,       // a, b = size, low and high; then URL '\0' content disposition '\0' MIME type
    NEPANTLA_EV_GONE = 24,           // the page's process ended; a = 1 if it crashed
    NEPANTLA_EV_FOUND = 25,          // a = matches of NEPANTLA_CMD_FIND
    NEPANTLA_EV_STATE = 26,          // a part of the bytes NEPANTLA_CMD_SAVE a asked for, b = bytes still to come
    NEPANTLA_EV_PART = 27,           // the beginning of a text too long for one message; the next event brings the rest
    NEPANTLA_EV_HTTP_ERROR = 28,     // a = status, b = 1 for the page itself; then URL '\0' method '\0' reason '\0' MIME type
                                     // '\0' charset '\0' "name: value\n" for each header
    NEPANTLA_EV_TLS = 29,            // a = id waiting for NEPANTLA_CMD_TRUST, b = android.net.http.SslError; then URL '\0' DER
    NEPANTLA_EV_AUTH = 30,           // a = id waiting for NEPANTLA_CMD_PASSWORD, b = 1 the first time; then host '\0' realm
    NEPANTLA_EV_CERTIFICATE = 31,    // DER of the page's certificate, empty without one
    NEPANTLA_EV_VIEW = 32,           // the page's place and size: a = x, b = y, then nepantla_view; pixels
    NEPANTLA_EV_FULL_SCREEN = 33,    // a = 1 as an element of the page takes the whole screen, 0 as it leaves
    NEPANTLA_EV_BEYOND = 34,         // a finger drags past the edge of the page, once for each side: a = -1 left, 1 right;
                                     // b = -1 top, 1 bottom
    NEPANTLA_EV_DRAWN = 37,          // a = NEPANTLA_CMD_DRAWN id, answered with all before it
    NEPANTLA_EV_CLIENT_CERTIFICATE = 48, // a = id waiting for NEPANTLA_CMD_CLIENT_CERTIFICATE, b = port, | 65536 to use
                                          // only a certificate chosen before; then host '\0' and, for
                                          // each issuer the server accepts, uint32 length and DER name
    NEPANTLA_EV_PICK = 96,           // a = id waiting for NEPANTLA_CMD_PICKED, b = NEPANTLA_PICKF_*; then the accepted types, by commas
    NEPANTLA_EV_ICON = 160,
    NEPANTLA_EV_TOUCH_ICON = 161,
    NEPANTLA_EV_PAGE = 128,          // the page left, before the events of the next: a = last NEPANTLA_PORT_POST it could have
                                     // got, b = 1 if another page is shown, 0 if the process ended
    NEPANTLA_EV_HIT = 192,           // the last press or focus change: a = WebView.HitTestResult type; then its extra
    NEPANTLA_EV_HELD = 193,          // a cancel of the press now down can drop its click in the page
};

enum { NEPANTLA_INLINE = 128 * 1024, NEPANTLA_MAX_BIG = 64 * 1024 * 1024 };

// On a NEPANTLA_PEER socket. Web process -> app: nepantla_peer_head, then size bytes. App -> web process, one for each
// NEPANTLA_PEER_CALL: uint32_t size, then size bytes, a status byte first.
enum {
    NEPANTLA_PEER_CALL = 1,    // uint32_t object, uint32_t name length, name, uint32_t argument count, arguments
    NEPANTLA_PEER_RELEASE = 2, // uint32_t object, uint32_t references dropped
    NEPANTLA_PEER_GONE = 3,    // the document and all its references are gone
    NEPANTLA_PEER_RESULT = 4,  // uint32_t NEPANTLA_EVAL id, uint32_t 1 if a JSON text follows (0: null)
    NEPANTLA_PEER_NAV = 5,     // uint32_t NEPANTLA_NAVF_*, URL; answered like a call: status 1 stops the page's navigation
    NEPANTLA_PEER_PORT = 128,  // on the results socket, document = the page's tag: uint32_t NEPANTLA_PORT_*, port, NEPANTLA_PORTK_*,
                               // data size, data, number of ports, their numbers
    NEPANTLA_PEER_LISTEN = 129, // on the results socket, document = the page's tag: uint32_t listener, NEPANTLA_LISTENF_*,
                                // NEPANTLA_PORTK_*, origin size, the page's origin, then the data
};
enum { NEPANTLA_LISTENF_MAIN_FRAME = 1 };

// NEPANTLA_CMD_PORT and NEPANTLA_PEER_PORT. Ports the app numbers have the top bit; the page numbers its own from 1 within a
// document, told apart by the document's tag. NEPANTLA_PORT_POST and _MESSAGE come back as _DROPPED when they reach no one.
// The app counts its NEPANTLA_PORT_POST from 1; the other orders name the one their port came from, and are dropped in
// silence once its page left. The app's numbers are random: a page only knows those it was given.
enum { NEPANTLA_PORT_POST = 1, NEPANTLA_PORT_MESSAGE = 2, NEPANTLA_PORT_CLOSE = 3 };
enum { NEPANTLA_PORT_FROM_PAGE = 1, NEPANTLA_PORT_DROPPED = 2 };
enum { NEPANTLA_PORTK_TEXT = 0, NEPANTLA_PORTK_BYTES = 1, NEPANTLA_PORTK_NONE = 3 };
// TEXT: UTF-16LE code units, lone surrogates kept; BYTES: an ArrayBuffer's bytes.

enum { NEPANTLA_IME_PREEDIT = 1, NEPANTLA_IME_COMMIT = 2, NEPANTLA_IME_DELETE = 3, NEPANTLA_IME_DONE = 4 };
// PREEDIT: a..b = highlighted bytes of the text (a = b: the cursor); DELETE: a bytes before the cursor, b after.
enum {
    NEPANTLA_MOD_SHIFT = 1,
    NEPANTLA_MOD_LOCK = 2,
    NEPANTLA_MOD_CTRL = 4,
    NEPANTLA_MOD_ALT = 8,
    NEPANTLA_MOD_NUM = 16,
    NEPANTLA_MOD_SUPER = 64,
    NEPANTLA_MOD_LEVEL3 = 128,
};

enum { NEPANTLA_NAVF_GESTURE = 1, NEPANTLA_NAVF_REDIRECT = 2, NEPANTLA_NAVF_NEW_WINDOW = 4, NEPANTLA_NAVF_FRAME = 8,
       NEPANTLA_NAVF_CLICKED = 16, NEPANTLA_NAVF_RESEND = 32 };
enum { NEPANTLA_NAV_BACK = 1, NEPANTLA_NAV_FORWARD = 2, NEPANTLA_NAV_RELOAD = 3, NEPANTLA_NAV_STOP = 4 };
enum {
    NEPANTLA_SET_JS = 1,
    NEPANTLA_SET_DOM_STORAGE = 2,
    NEPANTLA_SET_DATABASE = 4,
    NEPANTLA_SET_IMAGES = 8,
    NEPANTLA_SET_MEDIA_GESTURE = 16,
    NEPANTLA_SET_JS_WINDOWS = 32,
    NEPANTLA_SET_MULTIPLE_WINDOWS = 64,
    NEPANTLA_SET_BLOCK_LOADS = 128,
    NEPANTLA_SET_OFFLINE = 256,
    NEPANTLA_SET_ASKS = 512,
    NEPANTLA_SET_FILE_FROM_FILE = 1024,
    NEPANTLA_SET_ALL_FROM_FILE = 2048,
    NEPANTLA_SET_THIRD_PARTY = 4096,
    NEPANTLA_SET_WIDE = 1 << 13,
    NEPANTLA_SET_OVERVIEW = 1 << 14,
    NEPANTLA_SET_PINCH = 1 << 15,       // two fingers change the scale
    NEPANTLA_SET_HIDDEN = 1 << 17,
    NEPANTLA_SET_FULL_SCREEN = 1 << 18, // the app can show an element on the whole screen
    NEPANTLA_SET_NATURAL = 1 << 19,     // the view takes the height of the page
    NEPANTLA_SET_WORKERS = 1 << 24,
    NEPANTLA_SET_GUARDED = 1 << 26,
};

enum {
    NEPANTLA_CMD_GO = 1,            // a = history entry
    NEPANTLA_CMD_CLEAR_HISTORY = 2, // all entries but the current one
    NEPANTLA_CMD_ANSWER = 3,        // a = NEPANTLA_EV_DIALOG id, b = 1 to accept; then a prompt's text
    NEPANTLA_CMD_ADOPT = 4,         // this view shows window a of NEPANTLA_EV_WINDOW
    NEPANTLA_CMD_REFUSE = 5,        // window a is not wanted
    NEPANTLA_CMD_FIND = 6,          // the text to mark, empty to unmark
    NEPANTLA_CMD_FIND_NEXT = 7,     // a = 1 forward, 0 backward
    NEPANTLA_CMD_SAVE = 8,          // a = id for NEPANTLA_EV_STATE
    NEPANTLA_CMD_RESTORE = 9,       // bytes of NEPANTLA_EV_STATE; a = 1 for its current entry alone, once a
                                    // NEPANTLA_CMD_CLEAR_HISTORY came after it
    NEPANTLA_CMD_END_PROCESS = 10,  // a = 1 to count as a crash
    NEPANTLA_CMD_TRUST = 11,        // a = NEPANTLA_EV_TLS id, b = 1 to go on
    NEPANTLA_CMD_PASSWORD = 12,     // a = NEPANTLA_EV_AUTH id, b = 1 to try; then user '\0' password
    NEPANTLA_CMD_CLEAR_CACHE = 13,  // a = 1 to clear the files too
    NEPANTLA_CMD_FORGET_TRUST = 14,
    NEPANTLA_CMD_SCROLL = 15,       // a = x, b = y in pixels; uint32_t number of this order, for nepantla_view
    NEPANTLA_CMD_SCALE = 16,        // a = the bits of a float the scale is multiplied by
    NEPANTLA_CMD_LEAVE_FULL_SCREEN = 17,
    NEPANTLA_CMD_LONG_PRESS = 18,   // the finger now down made one; a = 1 if the app used it
    NEPANTLA_CMD_EDIT = 19,         // a WebKit editing command, such as "Copy"
    NEPANTLA_CMD_PART = 20,         // the app shows a part of a very tall page: with the window height a, the page goes to
                                    // y = b, both in pixels; a = 0 for the whole page
    NEPANTLA_CMD_DRAWN = 21,        // a = id for NEPANTLA_EV_DRAWN, sent after a frame with all the page has now
    NEPANTLA_CMD_PICTURE = 22,      // the whole page, not only what is on the screen; a = id for NEPANTLA_STREAM_PICTURE
    NEPANTLA_CMD_CLIENT_CERTIFICATE = 48, // a = NEPANTLA_EV_CLIENT_CERTIFICATE id, b = 1 to show one; then its key and chain, PEM
    NEPANTLA_CMD_PICKED = 96,       // a = NEPANTLA_EV_PICK id, b = files, 0 for none; then name '\0' size '\0' change in ms '\0' of each
    NEPANTLA_CMD_PORT = 128,        // a = NEPANTLA_PORT_*, b = port; uint32_t post, uint32_t NEPANTLA_PORTK_*, uint32_t tag (0: the
                                    // page now shown), then target origin, data and port numbers, each as uint32_t size
                                    // and bytes
    NEPANTLA_CMD_COMPAT = 129,      // the AndroidX listeners and start scripts for new documents: uint32_t count, each
                                    // uint32_t listener, name, uint32_t rule count, rules; uint32_t count, each uint32_t
                                    // script, source, uint32_t rule count, rules; strings as uint32_t size and UTF-8; a rule
                                    // is "*", "scheme://" or "http(s)://host:port", host maybe "*." and a name
    NEPANTLA_CMD_REPLY = 130,       // a = page's tag, b = listener; uint32_t NEPANTLA_PORTK_*, then the data
};

enum { NEPANTLA_ENTRYF_SKIP = 1, NEPANTLA_ENTRYF_SHOWN = 2, NEPANTLA_ENTRYF_ORIGINAL = 4 };
// SKIP: back and forward pass over it; SHOWN, ORIGINAL: that URL is the entry's own.
enum { NEPANTLA_PICKF_MULTIPLE = 1, NEPANTLA_PICKF_CAPTURE = 2, NEPANTLA_PICKF_DIRECTORY = 4 };
enum { NEPANTLA_WINDOWF_DIALOG = 1, NEPANTLA_WINDOWF_GESTURE = 2 };
enum { NEPANTLA_DIALOG_ALERT = 0, NEPANTLA_DIALOG_CONFIRM = 1, NEPANTLA_DIALOG_PROMPT = 2, NEPANTLA_DIALOG_LEAVE = 3 };
enum { NEPANTLA_CONSOLE_INFO = 0, NEPANTLA_CONSOLE_LOG = 1, NEPANTLA_CONSOLE_WARNING = 2, NEPANTLA_CONSOLE_ERROR = 3, NEPANTLA_CONSOLE_DEBUG = 4 };

enum { NEPANTLA_PTR_MOTION = 0, NEPANTLA_PTR_PRESS = 1, NEPANTLA_PTR_RELEASE = 2,
       NEPANTLA_PTR_CANCEL = 3 }; // a release that must not click: the page's script world drops the click.
                               // Only after NEPANTLA_EV_HELD for this press
enum { NEPANTLA_PTR_AWAY = -10000 }; // x and y of a motion and a release that do the same without it
enum { NEPANTLA_BTN_CANCEL = 0x117 }; // evdev button from nepantla-compositor to nepantla-worker, before the release

// First bytes of every connection to nepantla-broker, which gives the app its own compositor and worker by its Android user
// and secret; name is the package, with ":" and the WebView data directory suffix if any, padded with zeros.
struct nepantla_hello {
    char magic[4]; // "NPT" and the version of this file: 3
    uint8_t secret[32];
    char name[480];
};

_Static_assert(sizeof(struct nepantla_hello) == 516, "nepantla_hello must stay 516 bytes");

// nepantla-net.sock, SEQPACKET: after the hello the app's nepantla-worker asks it for connections and the app answers each once,
// with the connected socket (SCM_RIGHTS) when the result is NEPANTLA_NET_OPEN.
enum { NEPANTLA_NET_HOST = 255, NEPANTLA_NET_ASK = 128 * 1024, NEPANTLA_NET_FORGET = 35 };
enum {
    NEPANTLA_NETF_CLEARTEXT = 1,
    NEPANTLA_NETF_BLOCKED = 2, // the view's settings block the network
    NEPANTLA_NETF_JUDGE = 16,
    NEPANTLA_NETF_SUPPLY = 4,  // not a connection: content the app itself may supply
    NEPANTLA_NETF_PICK = 8,    // file port of NEPANTLA_CMD_PICKED: view key '\0' id; a whole file, or a pipe of uint32_t size and bytes
    NEPANTLA_NETF_UDP = 65536,        // WebRTC: a UDP socket bound to the address in place of the host, and to port unless 0
    NEPANTLA_NETF_ADDRESSES = 131072, // WebRTC: "*"; a pipe of "name index address prefix default\n"
    NEPANTLA_NETF_RESOLVE = 262144,   // WebRTC: a pipe of "address\n" for the host
    NEPANTLA_NETF_MEDIA = 524288,     // cameras, microphone, speaker: nepantla_rtc_media.h, port 0
    NEPANTLA_NETF_WORKER = 1 << 24,
};
enum {
    NEPANTLA_NET_OPEN = 0,
    NEPANTLA_NET_NAME = 1, // the name has no address
    NEPANTLA_NET_REFUSED = 2,
    NEPANTLA_NET_TIMEOUT = 3,
    NEPANTLA_NET_UNREACHABLE = 4,
    NEPANTLA_NET_NO_PERMISSION = 5, // the app may not use the network
    NEPANTLA_NET_NO_CLEARTEXT = 6,  // the app's configuration wants TLS for this host
    NEPANTLA_NET_FAILED = 7,
    NEPANTLA_NET_NOTHING = 8,  // supply: the app has no answer of its own
    NEPANTLA_NET_NOT_MINE = 9, // supply: the view belongs to another process of the app
    NEPANTLA_NET_DENIED = 10,  // supply: the view's settings do not allow it
    NEPANTLA_NET_MISSING = 11, // supply: no such asset, resource, file or content
    NEPANTLA_NET_EMPTY = 12,   // supply: an answer with a status and no data
    NEPANTLA_NET_ONLY_CACHE = 20,
    NEPANTLA_NET_CACHE_FIRST = 21,
    NEPANTLA_NET_NO_CACHE = 22,
};

struct nepantla_net_ask {
    uint32_t id, port, flags; // then the host; without one, the connection id is no longer wanted
};

// NEPANTLA_NETF_SUPPLY: port is 1 for the main page and the ask continues with the view's key (line 11 of its settings), the
// address and the method, each ended by a zero, and "name: value\n" for each header. With NEPANTLA_NET_OPEN comes the read end
// of a pipe of frames, a size and its bytes: first "status\0reason\0mime\0charset\0" and the header lines, then the
// content, then an empty frame; without the empty frame the content was cut. For a service worker the key is "sw", and
// port 2 asks only the settings, for an address the server sent the worker on to.

struct nepantla_net_answer {
    uint32_t id;
    int32_t result;
};

_Static_assert(sizeof(struct nepantla_net_ask) == 12 && sizeof(struct nepantla_net_answer) == 8, "nepantla_net layout changed");

struct nepantla_msg {
    uint32_t type;
    uint32_t frame_id;
    uint32_t buffer_id;
    int32_t width, height, stride;
    uint32_t format, offset, pool_size;
    int32_t dx, dy, dw, dh;     // damage, buffer coordinates
    nepantla_u64 commit_ns;     // CLOCK_MONOTONIC at wl_surface.commit
    int32_t px, py;             // pointer position, surface pixels
    uint32_t pstate;
    uint32_t pad;
};

_Static_assert(sizeof(struct nepantla_msg) == 80 && offsetof(struct nepantla_msg, commit_ns) == 56, "nepantla_msg layout changed");

struct nepantla_load_head {
    uint32_t type;
    uint32_t url_len;
    uint32_t html_len;
    uint32_t extra_len;
};

_Static_assert(sizeof(struct nepantla_load_head) == 16, "nepantla_load_head must stay 16 bytes");

struct nepantla_event_head {
    uint32_t type;
    uint32_t kind;
    uint32_t a, b;
};

_Static_assert(sizeof(struct nepantla_event_head) == 16, "nepantla_event_head must stay 16 bytes");

struct nepantla_touch {
    uint32_t type;
    uint32_t action; // NEPANTLA_TOUCH_*
    int32_t finger;  // the one that changed
    uint32_t time;   // CLOCK_MONOTONIC, milliseconds
};

struct nepantla_finger {
    int32_t id, x, y; // surface pixels * 256
};

_Static_assert(sizeof(struct nepantla_touch) == 16 && sizeof(struct nepantla_finger) == 12, "nepantla_touch layout changed");

struct nepantla_clip {
    uint32_t type;
    uint32_t kinds; // NEPANTLA_CLIP_*
    uint32_t none[2];
};

_Static_assert(sizeof(struct nepantla_clip) == 16, "nepantla_clip must stay 16 bytes");

struct nepantla_view {
    int32_t width, height, css_height;
    float scale, least, most; // pixels in a CSS pixel: now, and the limits of the page
    uint32_t order;           // the last NEPANTLA_CMD_SCROLL the page had seen
    int32_t part;             // the height of the last NEPANTLA_CMD_PART whose place the frames now show
};

_Static_assert(sizeof(struct nepantla_view) == 32, "nepantla_view must stay 32 bytes");

struct nepantla_peer_head {
    uint32_t size;
    uint32_t op;
    uint32_t document;
};

_Static_assert(sizeof(struct nepantla_peer_head) == 12, "nepantla_peer_head must stay 12 bytes");

struct nepantla_settings_head {
    uint32_t type;
    uint32_t flags;
    uint32_t fonts;
    uint32_t ua_len;
};

_Static_assert(sizeof(struct nepantla_settings_head) == 16, "nepantla_settings_head must stay 16 bytes");

enum { NEPANTLA_DMABUF_FDS = 1 };

struct nepantla_dmabuf_msg {
    uint32_t type;
    uint32_t frame_id;
    uint32_t buffer_id;
    int32_t width, height;
    uint32_t fourcc;
    uint32_t planes;
    uint32_t flags;
    nepantla_u64 modifier;
    nepantla_u64 commit_ns;
    uint32_t offset[4];
    uint32_t stride[4];
    int32_t dx, dy, dw, dh;
};

_Static_assert(sizeof(struct nepantla_dmabuf_msg) == 96 && offsetof(struct nepantla_dmabuf_msg, offset) == 48,
               "nepantla_dmabuf_msg layout changed");
