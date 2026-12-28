// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

#define _GNU_SOURCE
#include "nepantla_rtc_media.h"
#include "nepantla_gst.h"
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <pthread.h>
#include <stdarg.h>
#include <stdatomic.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/eventfd.h>
#include <sys/mman.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <time.h>
#include <unistd.h>

enum { RATE = 48000, MS = RATE / 1000, SECOND = 1000000000, MILLI = 1000000 };
enum {
    LIST_WAIT = 2000,  // Maximum wait in ms on the page's main thread.
    OPEN_WAIT = 12000, // Allow for the worker's 10-second timeout.
    SPEAKER_WAIT = 1000,
    LIST = 16384,
    SOUND = 65536,
    MAX_SIDE = 8192,
    AHEAD = 40 * MS,  // Frames submitted but still waiting for the output.
    ON_WAY = 40 * MS, // Maximum additional output latency visible to the page, in frames.
    // Size the ring for both queued frames and output latency so GStreamer can meet its advertised live latency.
    SEGMENTS = (AHEAD + ON_WAY) / (10 * MS) + 2,
    QUIET = RATE / 2, // Stop sending after this many silent frames.
    PIECE = 65536,
};

static GType types[6];
static unsigned int parents[6];
enum { SOURCE, SPEAKER, DEVICE, PROVIDER, CONTENT };
#define OWN(object, kind) ((void *)((char *)(object) + parents[kind]))

static int64_t now(void)
{
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return (int64_t)t.tv_sec * SECOND + t.tv_nsec;
}

enum { CLOSED = -1, WOKEN = 0, READY = 1 };

// A negative timeout waits indefinitely.
static int ready(int fd, int wake, int ms)
{
    struct pollfd p[2] = {{fd, POLLIN, 0}, {wake, POLLIN, 0}};
    int64_t until = now() + (int64_t)ms * MILLI;
    while (poll(p, 2, ms) < 0) {
        if (errno != EINTR) return CLOSED;
        if (ms > 0 && (ms = (int)((until - now()) / MILLI)) < 0) ms = 0;
    }
    if (p[1].revents) return WOKEN;
    return !p[0].revents ? WOKEN : p[0].revents & POLLIN ? READY : CLOSED;
}

static ssize_t receive(int fd, struct iovec *v, size_t n, int *passed)
{
    union {
        char room[CMSG_SPACE(sizeof(int))];
        struct cmsghdr align;
    } control;
    struct msghdr m = {.msg_iov = v, .msg_iovlen = n, .msg_control = &control, .msg_controllen = sizeof control};
    *passed = -1;
    ssize_t size;
    do size = recvmsg(fd, &m, MSG_CMSG_CLOEXEC | MSG_DONTWAIT);
    while (size < 0 && errno == EINTR);
    struct cmsghdr *c = size >= 0 ? CMSG_FIRSTHDR(&m) : NULL;
    if (c && c->cmsg_level == SOL_SOCKET && c->cmsg_type == SCM_RIGHTS) memcpy(passed, CMSG_DATA(c), sizeof *passed);
    return size;
}

// Each question to the worker has a connection of its own, where the answer comes.
static int question(const char *text, size_t n)
{
    const char *path = getenv("NEPANTLA_RTC_MEDIA");
    struct sockaddr_un at = {.sun_family = AF_UNIX};
    if (!path || strlen(path) >= sizeof at.sun_path) return -1;
    strcpy(at.sun_path, path);
    int fd = socket(AF_UNIX, SOCK_SEQPACKET | SOCK_CLOEXEC, 0);
    if (fd >= 0 && (connect(fd, (struct sockaddr *)&at, sizeof at) != 0 || send(fd, text, n, MSG_NOSIGNAL) != (ssize_t)n)) {
        close(fd);
        fd = -1;
    }
    return fd;
}

[[gnu::format(printf, 3, 4)]] static int ask(int wake, int ms, const char *form, ...)
{
    char text[96];
    va_list more;
    va_start(more, form);
    int n = vsnprintf(text, sizeof text, form, more);
    va_end(more);
    if (n < 0 || (size_t)n >= sizeof text) return -1;
    int fd = question(text, (size_t)n), passed = -1;
    int32_t result = -1;
    struct iovec v = {&result, sizeof result};
    if (fd >= 0 && ready(fd, wake, ms) == READY && receive(fd, &v, 1, &passed) == sizeof result && result != 0 && passed >= 0) {
        close(passed);
        passed = -1;
    }
    if (passed < 0) fprintf(stderr, "nepantla-rtc: %s: no device, %d\n", text, result);
    if (fd >= 0) close(fd);
    return passed;
}

static void tell(int fd, uint32_t kind, uint32_t a, uint32_t b)
{
    struct nepantla_media m = {.kind = kind, .a = a, .b = b};
    send(fd, &m, sizeof m, MSG_NOSIGNAL | MSG_DONTWAIT);
}

// Pass frames to WebKit without copying. Release each slot when WebKit drops its last reference.
struct ring {
    atomic_int references;
    int fd;
    uint32_t number, slots, width, height;
    size_t slot;
    uint8_t *at;
};

struct lent {
    struct ring *ring;
    uint32_t slot;
};

struct source {
    int video, fd, wake, width, height, rings;
    unsigned int id;
    struct ring *ring;
    GstCaps *caps;
    int64_t next;
};

static void *source_class;

static uint32_t row(uint32_t width)
{
    return (width + 3) & ~3u;
}

static size_t luma(uint32_t width, uint32_t height)
{
    return (size_t)row(width) * ((height + 1) & ~1u);
}

static size_t whole(uint32_t width, uint32_t height)
{
    return luma(width, height) / 2 * 3;
}

static void drop(struct ring *r)
{
    if (!r || atomic_fetch_sub(&r->references, 1) != 1) return;
    munmap(r->at, r->slot * r->slots);
    close(r->fd);
    free(r);
}

static void give_back(void *data)
{
    struct lent *l = data;
    tell(l->ring->fd, NEPANTLA_MEDIA_RELEASE, l->slot, l->ring->number);
    drop(l->ring);
    free(l);
}

static void close_source(struct source *s)
{
    if (s->fd >= 0) {
        shutdown(s->fd, SHUT_RDWR); // WebKit may retain the final frames and the ring's copy of this socket.
        close(s->fd);
    }
    s->fd = -1;
    drop(s->ring);
    s->ring = NULL;
}

static int new_ring(struct source *s, const struct nepantla_media *m, int memory)
{
    uint32_t width = m->c >> 16, height = m->c & 0xffff;
    struct ring *r = memory >= 0 ? calloc(1, sizeof *r) : NULL;
    if (!r || !width || !height || width > MAX_SIDE || height > MAX_SIDE || !m->a || m->a > 64 || m->b < whole(width, height)) {
        free(r);
        return 0;
    }
    *r = (struct ring){1, fcntl(s->fd, F_DUPFD_CLOEXEC, 3), (uint32_t)s->rings++, m->a, width, height, m->b, NULL};
    // Validate the file size and seals before mapping. Access past the end of a truncated mapping can crash the page
    // process.
    off_t size = lseek(memory, 0, SEEK_END);
    if (size >= 0 && (size_t)size >= r->slot * r->slots && (fcntl(memory, F_GET_SEALS) & F_SEAL_SHRINK))
        r->at = mmap(NULL, r->slot * r->slots, PROT_READ, MAP_SHARED, memory, 0);
    if (!r->at || r->at == MAP_FAILED || r->fd < 0) {
        if (r->fd >= 0) close(r->fd);
        free(r);
        return 0;
    }
    drop(s->ring);
    s->ring = r;
    return 1;
}

// Scale one plane of interleaved samples into the destination rectangle using bilinear interpolation.
static void scale(const uint8_t *from, uint32_t fw, uint32_t fh, uint32_t from_row, uint8_t *to, uint32_t tw, uint32_t th,
                  uint32_t to_row, uint32_t step)
{
    uint32_t dx = ((fw - 1) << 16) / (tw > 1 ? tw - 1 : 1), dy = ((fh - 1) << 16) / (th > 1 ? th - 1 : 1);
    for (uint32_t y = 0, v = 0; y < th; y++, v += dy, to += to_row) {
        const uint8_t *above = from + (size_t)(v >> 16) * from_row, *below = (v >> 16) + 1 < fh ? above + from_row : above;
        uint32_t fy = v >> 8 & 255;
        for (uint32_t x = 0, u = 0; x < tw; x++, u += dx) {
            uint32_t left = (u >> 16) * step, right = (u >> 16) + 1 < fw ? left + step : left, fx = u >> 8 & 255;
            for (uint32_t i = 0; i < step; i++) {
                uint32_t a = above[left + i] * (256 - fx) + above[right + i] * fx;
                uint32_t b = below[left + i] * (256 - fx) + below[right + i] * fx;
                to[x * step + i] = (uint8_t)((a * (256 - fy) + b * fy + 32768) >> 16);
            }
        }
    }
}

// Fit frames into the negotiated dimensions and pad with black when rotation or a shared camera changes the aspect
// ratio.
static GstBuffer *fitted(const struct source *s, const uint8_t *from)
{
    const struct ring *r = s->ring;
    uint32_t w = (uint32_t)s->width, h = (uint32_t)s->height;
    GstBuffer *b = gst_buffer_new_allocate(NULL, whole(w, h), NULL);
    struct map_info m;
    if (!b || !gst_buffer_map(b, &m, MAP_WRITE)) {
        if (b) gst_mini_object_unref(b);
        return NULL;
    }
    uint32_t iw = w, ih = (uint32_t)((uint64_t)w * r->height / r->width);
    if (ih > h) ih = h, iw = (uint32_t)((uint64_t)h * r->width / r->height);
    iw = iw < 2 ? 2 : iw & ~1u, ih = ih < 2 ? 2 : ih & ~1u;
    uint32_t x = (w - iw) / 2 & ~1u, y = (h - ih) / 2 & ~1u, line = row(w);
    memset(m.data, 16, luma(w, h));
    memset(m.data + luma(w, h), 128, luma(w, h) / 2);
    scale(from, r->width, r->height, row(r->width), m.data + (size_t)y * line + x, iw, ih, line, 1);
    scale(from + luma(r->width, r->height), (r->width + 1) / 2, (r->height + 1) / 2, row(r->width),
          m.data + luma(w, h) + (size_t)(y / 2) * line + x, iw / 2, ih / 2, line, 2);
    gst_buffer_unmap(b, &m);
    return b;
}

static GstBuffer *frame(struct source *s, const struct nepantla_media *m)
{
    struct ring *r = s->ring;
    if (!r || m->a >= r->slots) return NULL;
    uint8_t *at = r->at + m->a * r->slot;
    GstBuffer *b = NULL;
    int fits = r->width == (uint32_t)s->width && r->height == (uint32_t)s->height;
    if (fits && !m->c) {
        struct lent *l = malloc(sizeof *l);
        if (!l) return NULL;
        *l = (struct lent){r, m->a};
        atomic_fetch_add(&r->references, 1);
        b = gst_buffer_new_wrapped_full(MEMORY_READONLY, at, r->slot, 0, whole(r->width, r->height), l, give_back);
    } else {
        b = fits ? gst_buffer_new_memdup(at, whole(r->width, r->height)) : fitted(s, at);
        tell(s->fd, NEPANTLA_MEDIA_RELEASE, m->a, r->number);
    }
    if (b) NUMBER(b, AT_BUFFER_OFFSET) = m->b;
    return b;
}

// WebKit runs its capture pipelines on the monotonic clock with base time 0.
static uint64_t running(void *element, int64_t t)
{
    int64_t base = (int64_t)gst_element_get_base_time(element);
    return t > base ? (uint64_t)(t - base) : 0;
}

static int create(void *element, GstBuffer **out)
{
    struct source *s = OWN(element, SOURCE);
    static _Thread_local unsigned char samples[SOUND];
    struct nepantla_media last = {};
    while (1) {
        struct nepantla_media m;
        struct iovec v[2] = {{&m, sizeof m}, {samples, sizeof samples}};
        int passed, state = ready(s->fd, s->wake, last.kind ? 0 : -1);
        if (state == WOKEN && last.kind) break; // Keep the most recent queued frame.
        if (state == WOKEN) return FLOW_FLUSHING;
        ssize_t n = state == READY ? receive(s->fd, v, 2, &passed) : -1;
        if (n < (ssize_t)sizeof m || m.kind == NEPANTLA_MEDIA_GONE) return FLOW_EOS;
        n -= (ssize_t)sizeof m;
        int64_t t = now();
        if (m.kind == NEPANTLA_MEDIA_RING && s->video) {
            int good = new_ring(s, &m, passed);
            if (passed >= 0) close(passed);
            last.kind = 0;
            if (!good) return FLOW_ERROR;
            continue;
        }
        if (passed >= 0) close(passed);
        if (m.kind == NEPANTLA_MEDIA_FRAME && s->video) {
            if (last.kind) tell(s->fd, NEPANTLA_MEDIA_RELEASE, last.a, s->ring ? s->ring->number : 0);
            last = m;
        } else if (m.kind == NEPANTLA_MEDIA_PCM && !s->video && n >= 2) {
            int64_t given = m.t > t || m.t < t - SECOND ? t : m.t, off = given - s->next;
            s->next = off > 60 * MILLI || off < -60 * MILLI ? given : s->next + off / 64;
            GstBuffer *b = gst_buffer_new_memdup(samples, (size_t)n & ~1u);
            NUMBER(b, AT_BUFFER_PTS) = running(element, s->next);
            NUMBER(b, AT_BUFFER_DURATION) = (uint64_t)(n / 2) * SECOND / RATE;
            s->next += (n / 2) * (int64_t)SECOND / RATE;
            *out = b;
            return FLOW_OK;
        }
    }
    int64_t t = now(), given = last.t > t || last.t < t - SECOND ? t : last.t;
    s->next = given > s->next ? given : s->next + 1;
    *out = frame(s, &last);
    if (!*out) return FLOW_ERROR;
    // Set DTS explicitly. Otherwise WebKit uses the arrival time and the sink can classify frames as late.
    NUMBER(*out, AT_BUFFER_PTS) = NUMBER(*out, AT_BUFFER_DTS) = running(element, s->next);
    return FLOW_OK;
}

static GstCaps *source_caps(void *element, GstCaps *filter)
{
    struct source *s = OWN(element, SOURCE);
    GstCaps *all = s->caps ? gst_mini_object_ref(s->caps) : gst_caps_new_any();
    if (!filter) return all;
    GstCaps *both = gst_caps_intersect_full(filter, all, INTERSECT_FIRST);
    gst_mini_object_unref(all);
    return both;
}

static GstCaps *source_fixate(void *element, GstCaps *caps)
{
    caps = gst_caps_truncate(gst_mini_object_make_writable(caps));
    GstStructure *s = gst_caps_get_structure(caps, 0);
    if (gst_structure_has_field(s, "framerate")) gst_structure_fixate_field_nearest_fraction(s, "framerate", 30, 1);
    return ((GstCaps * (*)(void *, GstCaps *)) SLOT(source_class, AT_SRC_FIXATE))(element, caps);
}

static int source_set_caps(void *element, GstCaps *caps)
{
    struct source *s = OWN(element, SOURCE);
    const GstStructure *f = gst_caps_get_structure(caps, 0);
    int number = 30, of = 1;
    close_source(s);
    s->rings = 0;
    s->next = 0;
    gst_base_src_set_do_timestamp(element, 0); // Preserve the app's capture timestamps.
    if (!s->video) {
        s->fd = ask(s->wake, OPEN_WAIT, "microphone %d 1", RATE);
    } else if (gst_structure_get_int(f, "width", &s->width) && gst_structure_get_int(f, "height", &s->height) && s->width > 1 &&
               s->height > 1) {
        gst_structure_get_fraction(f, "framerate", &number, &of);
        int rate = of > 0 ? (number + of / 2) / of : 30;
        s->fd = ask(s->wake, OPEN_WAIT, "camera %u %d %d %d", s->id, s->width, s->height, rate > 0 ? rate : 1);
    }
    return s->fd >= 0;
}

static int source_unlock(void *element)
{
    eventfd_write(((struct source *)OWN(element, SOURCE))->wake, 1);
    return 1;
}

static int source_unlock_stop(void *element)
{
    eventfd_t n;
    eventfd_read(((struct source *)OWN(element, SOURCE))->wake, &n);
    return 1;
}

static int source_stop(void *element)
{
    close_source(OWN(element, SOURCE));
    return 1;
}

static int source_query(void *element, GstQuery *q)
{
    struct source *s = OWN(element, SOURCE);
    if (*(unsigned int *)((char *)q + AT_QUERY_TYPE) != QUERY_LATENCY)
        return ((int (*)(void *, GstQuery *))SLOT(source_class, AT_SRC_QUERY))(element, q);
    // Frames arrive immediately after capture. Reporting an extra frame period of latency would delay delivery to
    // WebKit.
    gst_query_set_latency(q, 1, s->video ? 0 : 10 * MILLI, s->video ? SECOND / 10 : 200 * MILLI);
    return 1;
}

static void source_finalize(void *object)
{
    struct source *s = OWN(object, SOURCE);
    close_source(s);
    close(s->wake);
    if (s->caps) gst_mini_object_unref(s->caps);
    ((void (*)(void *))SLOT(source_class, AT_FINALIZE))(object);
}

static void source_class_init(void *class, void *data)
{
    (void)data;
    source_class = g_type_class_peek_parent(class);
    SLOT(class, AT_FINALIZE) = source_finalize;
    SLOT(class, AT_SRC_GET_CAPS) = source_caps;
    SLOT(class, AT_SRC_FIXATE) = source_fixate;
    SLOT(class, AT_SRC_SET_CAPS) = source_set_caps;
    SLOT(class, AT_SRC_UNLOCK) = source_unlock;
    SLOT(class, AT_SRC_UNLOCK_STOP) = source_unlock_stop;
    SLOT(class, AT_SRC_STOP) = source_stop;
    SLOT(class, AT_SRC_QUERY) = source_query;
    SLOT(class, AT_PUSH_CREATE) = create;
    gst_element_class_add_pad_template(class, gst_pad_template_new("src", PAD_SRC, PAD_ALWAYS, gst_caps_new_any()));
    gst_element_class_set_static_metadata(class, "Nepantla app capture", "Source/Audio/Video", "Camera or microphone of the Android app", "Goulielmos");
}

static void source_init(void *object, void *class)
{
    (void)class;
    struct source *s = OWN(object, SOURCE);
    *s = (struct source){.fd = -1, .wake = eventfd(0, EFD_CLOEXEC | EFD_NONBLOCK)};
    gst_base_src_set_live(object, 1);
    gst_base_src_set_format(object, FORMAT_TIME);
}

// Sound and video that the page plays from a content: address or from one of the app's own schemes. Only the worker can
// ask the app for them, and what comes back is the app's own pipe: pieces, each after its size, and a size of zero at the
// end.
struct content {
    char *address;
    int fd, wake, ended;
    uint32_t more;       // This answer is only a part, and the app has the rest.
    uint32_t next, left; // The size of the next piece, as it arrives, and what is left of this one.
    unsigned int have;
    uint64_t from, at;
    _Atomic uint64_t size;
};

struct given {
    int32_t code;
    uint32_t more;
    uint64_t size;
};

static const uint64_t unknown = UINT64_MAX;
static void *content_class;

static void close_content(struct content *c)
{
    if (c->fd >= 0) close(c->fd);
    c->fd = -1;
    c->have = c->left = 0;
}

static void set_size(void *element, struct content *c, uint64_t size)
{
    if (c->size == size) return;
    c->size = size;
    g_mutex_lock((char *)element + AT_OBJECT_LOCK);
    NUMBER(element, AT_SRC_SIZE) = size;
    g_mutex_unlock((char *)element + AT_OBJECT_LOCK);
    gst_element_post_message(element, gst_message_new_duration_changed(element));
}

static int open_content(void *element, struct content *c)
{
    size_t room = strlen(c->address) + 32;
    char *text = malloc(room);
    if (!text) return CLOSED;
    int n = snprintf(text, room, "content %llu %s", (unsigned long long)c->at, c->address), fd = question(text, (size_t)n);
    struct given g = {.code = -1};
    struct iovec v = {&g, sizeof g};
    int state = fd >= 0 ? ready(fd, c->wake, -1) : CLOSED; // The app takes as long as it wants.
    free(text);
    if (state == READY && (receive(fd, &v, 1, &c->fd) != sizeof g || g.code != 0 || c->fd < 0)) {
        close_content(c);
        state = CLOSED;
    }
    if (fd >= 0) close(fd);
    if (state != READY) return state;
    c->from = c->at;
    c->more = g.more;
    set_size(element, c, g.size);
    return READY;
}

static int content_create(void *element, GstBuffer **out)
{
    struct content *c = OWN(element, CONTENT);
    while (!c->ended) {
        int state = c->fd < 0 ? open_content(element, c) : READY;
        if (state == READY) state = ready(c->fd, c->wake, -1);
        if (state == WOKEN) return FLOW_FLUSHING;
        size_t room = !c->left ? sizeof c->next - c->have : c->left < PIECE ? c->left : PIECE;
        char *piece = c->left ? malloc(room) : NULL, *to = c->left ? piece : (char *)&c->next + c->have;
        ssize_t n = state == READY && to ? read(c->fd, to, room) : 0;
        if (n <= 0) {
            free(piece);
            gst_element_message_full(element, MESSAGE_ERROR, gst_resource_error_quark(), RESOURCE_READ, NULL, NULL, __FILE__, __func__, __LINE__);
            return FLOW_ERROR;
        }
        if (piece) {
            *out = gst_buffer_new_wrapped_full(0, piece, room, 0, (size_t)n, piece, free);
            NUMBER(*out, AT_BUFFER_OFFSET) = c->at;
            c->at += (uint64_t)n;
            NUMBER(*out, AT_BUFFER_END) = c->at;
            c->left -= (uint32_t)n;
            return FLOW_OK;
        }
        c->have = (c->have + (unsigned int)n) % sizeof c->next;
        if (c->have) continue;
        c->left = c->next;
        if (c->left > c->size - c->at) set_size(element, c, unknown); // The app gives more than it had counted.
        if (c->left) continue;
        close_content(c);
        c->ended = !c->more || c->at == c->from || c->at >= c->size;
    }
    set_size(element, c, c->at);
    return FLOW_EOS;
}

static int content_seekable(void *element)
{
    return ((struct content *)OWN(element, CONTENT))->size != unknown;
}

static int content_seek(void *element, void *segment)
{
    struct content *c = OWN(element, CONTENT);
    if (*(double *)((char *)segment + AT_SEGMENT_RATE) < 0 || *(int *)((char *)segment + AT_SEGMENT_FORMAT) != FORMAT_BYTES) return 0;
    close_content(c);
    c->at = NUMBER(segment, AT_SEGMENT_START);
    c->ended = 0;
    return 1;
}

static int content_unlock(void *element)
{
    eventfd_write(((struct content *)OWN(element, CONTENT))->wake, 1);
    return 1;
}

static int content_unlock_stop(void *element)
{
    eventfd_t n;
    eventfd_read(((struct content *)OWN(element, CONTENT))->wake, &n);
    return 1;
}

static int content_stop(void *element)
{
    struct content *c = OWN(element, CONTENT);
    close_content(c);
    c->size = unknown;
    return 1;
}

static int content_query(void *element, GstQuery *q)
{
    int good = ((int (*)(void *, GstQuery *))SLOT(content_class, AT_SRC_QUERY))(element, q), flags, least, most, align;
    if (good && *(unsigned int *)((char *)q + AT_QUERY_TYPE) == QUERY_SCHEDULING) {
        gst_query_parse_scheduling(q, &flags, &least, &most, &align);
        gst_query_set_scheduling(q, flags | BANDWIDTH_LIMITED, least, most, align); // Read ahead: the app can be as slow as a site.
    }
    return good;
}

static void content_finalize(void *object)
{
    struct content *c = OWN(object, CONTENT);
    close_content(c);
    close(c->wake);
    free(c->address);
    ((void (*)(void *))SLOT(content_class, AT_FINALIZE))(object);
}

static void content_class_init(void *class, void *data)
{
    (void)data;
    content_class = g_type_class_peek_parent(class);
    SLOT(class, AT_FINALIZE) = content_finalize;
    SLOT(class, AT_SRC_SEEKABLE) = content_seekable;
    SLOT(class, AT_SRC_SEEK) = content_seek;
    SLOT(class, AT_SRC_UNLOCK) = content_unlock;
    SLOT(class, AT_SRC_UNLOCK_STOP) = content_unlock_stop;
    SLOT(class, AT_SRC_STOP) = content_stop;
    SLOT(class, AT_SRC_QUERY) = content_query;
    SLOT(class, AT_PUSH_CREATE) = content_create;
    gst_element_class_add_pad_template(class, gst_pad_template_new("src", PAD_SRC, PAD_ALWAYS, gst_caps_new_any()));
    gst_element_class_set_static_metadata(class, "Nepantla app content", "Source", "Sound or video given by the Android app", "Goulielmos");
}

static void content_init(void *object, void *class)
{
    (void)class;
    struct content *c = OWN(object, CONTENT);
    *c = (struct content){.fd = -1, .wake = eventfd(0, EFD_CLOEXEC | EFD_NONBLOCK), .size = unknown};
    gst_base_src_set_automatic_eos(object, 0); // The app's pipe tells the end better than the size does.
}

static int content_direction(GType type)
{
    (void)type;
    return URI_SRC;
}

static const char *const *content_protocols(GType type)
{
    static const char *const all[] = {"content", "nepantla-app", NULL};
    (void)type;
    return all;
}

static char *content_address(void *element)
{
    return g_strdup(((struct content *)OWN(element, CONTENT))->address);
}

static int content_set_address(void *element, const char *address, void **error)
{
    struct content *c = OWN(element, CONTENT);
    (void)error;
    free(c->address);
    c->address = strdup(address);
    return c->address != NULL;
}

static void content_interface(void *interface, void *data)
{
    (void)data;
    SLOT(interface, AT_URI_TYPE) = content_direction;
    SLOT(interface, AT_URI_PROTOCOLS) = content_protocols;
    SLOT(interface, AT_URI_GET) = content_address;
    SLOT(interface, AT_URI_SET) = content_set_address;
}

struct device {
    int video;
    unsigned int id;
};

struct found {
    struct found *next;
    void *device;
    GstCaps *before; // Retain the old caps because another thread may still be acquiring a reference.
    char *line;
};

struct provider {
    GThread *thread;
    int fd, wake;
    struct found *found;
};

static void *create_element(void *device, const char *name)
{
    struct device *d = OWN(device, DEVICE);
    void *element = gst_element_factory_make("nepantlartcsrc", name); // WebKit expects an element factory. Direct construction with g_object_new() can crash the process.
    if (!element) return NULL;
    struct source *s = OWN(element, SOURCE);
    s->video = d->video;
    s->id = d->id;
    s->caps = gst_device_get_caps(device);
    return element;
}

static void device_class_init(void *class, void *data)
{
    (void)data;
    SLOT(class, AT_DEVICE_CREATE) = create_element;
}

// List WxH@FPS entries in ascending order. WebKit chooses the first size that meets its requirements.
static GstCaps *camera_caps(const char *sizes)
{
    struct size {
        int w, h, f;
    } all[64], one;
    size_t n = 0;
    for (const char *p = sizes; p && n < sizeof all / sizeof *all; p = strchr(p, ','), p = p ? p + 1 : NULL) {
        if (sscanf(p, "%dx%d@%d", &one.w, &one.h, &one.f) != 3 || one.w < 2 || one.h < 2 || one.w > MAX_SIDE || one.h > MAX_SIDE || one.f < 1 || one.f > 1000) continue;
        size_t i = n++;
        for (; i > 0 && (long)all[i - 1].w * all[i - 1].h > (long)one.w * one.h; i--) all[i] = all[i - 1];
        all[i] = one;
    }
    GstCaps *caps = gst_caps_new_empty();
    for (size_t i = 0; i < n; i++)
        gst_caps_append_structure(caps, gst_structure_new("video/x-raw", "format", TYPE_STRING, "NV12", "width", TYPE_INT, all[i].w, "height",
                                                          TYPE_INT, all[i].h, "framerate", gst_fraction_range_get_type(), 1, 1, all[i].f, 1,
                                                          "colorimetry", TYPE_STRING, "bt601", NULL));
    return caps;
}

static void *new_device(char *line, int *front)
{
    char *more = line, *kind = strsep(&more, "\t"), *id = strsep(&more, "\t"), *facing = NULL, label[64];
    int video = strcmp(kind, "camera") == 0;
    if (!id || (!video && strcmp(kind, "microphone") != 0)) return NULL;
    unsigned int number = (unsigned int)strtoul(id, NULL, 10);
    if (video) facing = strsep(&more, "\t");
    if (video && (!facing || !more)) return NULL;
    GstCaps *caps = video ? camera_caps(more) : gst_caps_from_string("audio/x-raw, format=S16LE, layout=interleaved, rate=48000, channels=1");
    if (gst_caps_is_empty(caps)) {
        gst_mini_object_unref(caps);
        return NULL;
    }
    // Use Chromium's Android device labels and put the front camera first so it becomes the default.
    if (video) snprintf(label, sizeof label, strcmp(facing, "external") ? "camera2 %u, facing %s" : "camera2 %u, facing external", number, facing);
    else snprintf(label, sizeof label, "Default");
    int first = video && !*front && strcmp(facing, "front") == 0;
    if (first) *front = 1;
    char node[32];
    snprintf(node, sizeof node, "nepantla.%s.%u", video ? "camera" : "microphone", number);
    GstStructure *p = gst_structure_new("nepantla", "node.name", TYPE_STRING, node, "is-default", TYPE_BOOLEAN, !video || first, NULL);
    void *device = g_object_new(types[DEVICE], "display-name", label, "device-class", video ? "Video/Source" : "Audio/Source", "caps", caps,
                                "properties", p, NULL);
    *(struct device *)OWN(device, DEVICE) = (struct device){video, number};
    gst_structure_free(p);
    gst_mini_object_unref(caps);
    return device;
}

static struct found *read_list(int fd)
{
    char text[LIST], *p = text;
    ssize_t n = recv(fd, text, sizeof text - 1, MSG_DONTWAIT);
    struct found *first = NULL, **last = &first;
    int front = 0;
    text[n > 0 ? n : 0] = 0;
    for (char *line; (line = strsep(&p, "\n"));) {
        size_t size = strlen(line) + 1;
        struct found *f = size > 1 ? calloc(1, sizeof *f) : NULL;
        if (!f) continue;
        if (!(f->line = strdup(line)) || !(f->device = new_device(line, &front))) {
            free(f->line);
            free(f);
            continue;
        }
        *last = f;
        last = &f->next;
    }
    return first;
}

static void forget(struct found *f)
{
    if (f->before) gst_mini_object_unref(f->before);
    free(f->line);
    free(f);
}

static GList *probe(void *provider)
{
    (void)provider;
    int fd = ask(-1, LIST_WAIT, "devices");
    GList *all = NULL;
    for (struct found *f = fd >= 0 && ready(fd, -1, LIST_WAIT) == READY ? read_list(fd) : NULL, *next; f; f = next) {
        all = g_list_append(all, f->device);
        next = f->next;
        forget(f);
    }
    if (fd >= 0) close(fd);
    return all;
}

// Compare device identities without the camera resolutions, which can change on rotation.
static size_t name(const char *line)
{
    const char *sizes = strncmp(line, "camera\t", 7) == 0 ? strrchr(line, '\t') : NULL;
    return sizes ? (size_t)(sizes - line) : strlen(line);
}

// Update camera capabilities after rotation without announcing a device removal or addition. WebKit reads the new
// caps when it opens the camera. GStreamer normally sets device caps only once, so check that the property still
// exists before updating it.
static int turned(struct found *old, struct found *new)
{
    void *class = g_type_class_peek_parent(*(void **)old->device), *caps = g_object_class_find_property(class, "caps");
    void (*set)(void *, unsigned int, const struct value *, void *) = SLOT(class, AT_SET_PROPERTY);
    if (!caps || !set) return 0;
    GstCaps *now = gst_device_get_caps(new->device), *before = gst_device_get_caps(old->device);
    struct value v = {};
    g_value_init(&v, *(GType *)((char *)caps + AT_PARAM_TYPE));
    g_value_set_boxed(&v, now);
    set(old->device, *(unsigned int *)((char *)caps + AT_PARAM_ID), &v, caps);
    g_value_unset(&v);
    GstCaps *is = gst_device_get_caps(old->device);
    int good = is == now;
    if (is) gst_mini_object_unref(is);
    gst_mini_object_unref(now);
    if (old->before) gst_mini_object_unref(old->before);
    old->before = before;
    if (!good) return 0;
    char *line = old->line;
    old->line = new->line;
    new->line = line;
    return 1;
}

// Advertising an unchanged device again would cause WebKit to register a duplicate.
static void now_found(void *provider, struct found *list)
{
    struct provider *p = OWN(provider, PROVIDER);
    struct found *old = p->found, *kept = NULL, **last = &kept;
    p->found = NULL;
    for (struct found *f = old, *next; f; f = next) {
        next = f->next;
        struct found **same = &list;
        while (*same && (name((*same)->line) != name(f->line) || strncmp((*same)->line, f->line, name(f->line)) != 0)) same = &(*same)->next;
        if (*same && (strcmp((*same)->line, f->line) == 0 || turned(f, *same))) {
            struct found *again = *same;
            *same = again->next;
            gst_object_unref(again->device);
            forget(again);
            f->next = NULL;
            *last = f;
            last = &f->next;
        } else {
            gst_device_provider_device_remove(provider, f->device);
            gst_object_unref(f->device);
            forget(f);
        }
    }
    *last = list;
    p->found = kept;
    for (struct found *f = list; f; f = f->next) gst_device_provider_device_add(provider, gst_object_ref(f->device));
}

static void *follow(void *provider)
{
    struct provider *p = OWN(provider, PROVIDER);
    while (ready(p->fd, p->wake, -1) == READY) {
        char one;
        if (recv(p->fd, &one, 1, MSG_PEEK | MSG_DONTWAIT) <= 0) break;
        now_found(provider, read_list(p->fd));
    }
    return NULL;
}

static int provider_start(void *provider)
{
    struct provider *p = OWN(provider, PROVIDER);
    p->fd = ask(-1, LIST_WAIT, "devices");
    if (p->fd < 0) return 0;
    if (ready(p->fd, -1, LIST_WAIT) == READY) now_found(provider, read_list(p->fd));
    p->wake = eventfd(0, EFD_CLOEXEC | EFD_NONBLOCK);
    p->thread = g_thread_new("nepantla-watch", follow, provider);
    return 1;
}

static void provider_stop(void *provider)
{
    struct provider *p = OWN(provider, PROVIDER);
    if (!p->thread) return;
    eventfd_write(p->wake, 1);
    g_thread_join(p->thread);
    p->thread = NULL;
    close(p->wake);
    close(p->fd);
    for (struct found *f; (f = p->found); forget(f)) {
        p->found = f->next;
        gst_object_unref(f->device); // Release our reference after GStreamer releases its own.
    }
}

// Hide the system device providers inside the sandbox. WebKit may probe them on every enumerateDevices() call
// when a device is missing, and each probe of the PulseAudio provider leaks file descriptors.
static void provider_init(void *object, void *class)
{
    (void)class;
    static const char others[][24] = {"alsadeviceprovider", "ossdeviceprovider", "pipewiredeviceprovider", "pulsedeviceprovider",
                                      "uvch264deviceprovider", "v4l2deviceprovider"};
    for (size_t i = 0; i < sizeof(others) / sizeof(*others); i++) gst_device_provider_hide_provider(object, others[i]);
}

static void provider_class_init(void *class, void *data)
{
    (void)data;
    SLOT(class, AT_PROVIDER_PROBE) = probe;
    SLOT(class, AT_PROVIDER_START) = provider_start;
    SLOT(class, AT_PROVIDER_STOP) = provider_stop;
    gst_device_provider_class_set_static_metadata(class, "Nepantla app devices", "Source/Audio/Video", "Cameras and microphone of the Android app", "Goulielmos");
}

// Use the output frame count as the playback clock. During silence or when no output is available, advance
// from `base` using the elapsed time measured from `since`. `skipped` counts frames that never reached this socket,
// and `writing` counts frames GStreamer has yet to record as written. During a pause, freeze the clock at
// `paused` while the output drains the frames already queued.
struct speaker {
    int fd, wake, frame, alone;
    int64_t paused, writing, sent, given, heard, at, on_way, skipped, silent, base, since, retry;
};

// Any thread can query the delay. Only the writer thread opens and closes the socket.
struct output {
    struct speaker is;
    pthread_mutex_t lock; // GObject zero-initializes the mutex storage.
};

static void lock(struct speaker *o)
{
    pthread_mutex_lock(&((struct output *)o)->lock);
}

static void unlock(struct speaker *o)
{
    pthread_mutex_unlock(&((struct output *)o)->lock);
}

static void *speaker_class;

static int64_t heard(const struct speaker *o)
{
    int64_t passed = now() - (o->alone ? o->since : o->at);
    if (o->alone) return o->base + passed / 1000 * RATE / 1000000 < o->sent ? o->base + passed / 1000 * RATE / 1000000 : o->sent;
    int64_t more = o->at ? passed / 1000 * RATE / 1000000 : 0, most = o->given - o->heard;
    if (more > 10 * MS) more = 10 * MS;
    return o->heard + o->skipped + (more < most ? more : most);
}

static void go_alone(struct speaker *o)
{
    if (o->alone) return;
    o->base = heard(o);
    o->since = now();
    o->alone = 1;
}

static void lose(struct speaker *o)
{
    go_alone(o);
    if (o->fd >= 0) close(o->fd);
    o->fd = -1;
    o->retry = now() + (o->given > RATE ? 50 * MILLI : SECOND); // Retry sooner if the previous output played for more than a second.
}

static int put(struct speaker *o, const void *samples, int64_t frames)
{
    struct nepantla_media m = {.kind = NEPANTLA_MEDIA_PCM, .a = (uint32_t)frames};
    struct iovec v[2] = {{&m, sizeof m}, {(void *)samples, (size_t)frames * 4}};
    struct msghdr h = {.msg_iov = v, .msg_iovlen = 2};
    ssize_t n;
    do n = sendmsg(o->fd, &h, MSG_NOSIGNAL);
    while (n < 0 && errno == EINTR);
    o->given += frames;
    return n > 0;
}

// Resume playback by sending any audio already queued ahead of the clock.
static void go_together(struct speaker *o)
{
    static const int16_t nothing[10 * MS * 2];
    int64_t ahead = o->sent - heard(o);
    o->skipped = o->sent - ahead - o->given;
    o->heard = o->given;
    o->at = 0;
    o->alone = 0;
    for (int64_t n; ahead > 0; ahead -= n) {
        n = ahead < 10 * MS ? ahead : 10 * MS;
        if (!put(o, nothing, n)) {
            lose(o);
            return;
        }
    }
}

static void connect_speaker(struct speaker *o, int ms)
{
    unlock(o);
    int fd = ask(-1, ms, "speaker %d 2", RATE);
    lock(o);
    o->fd = fd;
    o->given = o->heard = 0;
    o->retry = now() + SECOND;
}

// 0 when the socket is over
static int listen_to(struct speaker *o)
{
    struct nepantla_media m;
    ssize_t n;
    while ((n = recv(o->fd, &m, sizeof m, MSG_DONTWAIT)) == sizeof m) {
        if (m.kind != NEPANTLA_MEDIA_PLAYED || o->alone) continue;
        o->heard = m.t < o->heard ? o->heard : m.t < o->given ? m.t : o->given;
        o->on_way = m.a < ON_WAY ? m.a : ON_WAY;
        o->at = now();
    }
    return n > 0 || (n < 0 && (errno == EAGAIN || errno == EINTR));
}

static int speaker_open(void *sink)
{
    (void)sink;
    return getenv("NEPANTLA_RTC_MEDIA") != NULL;
}

static int speaker_close(void *sink)
{
    (void)sink;
    return 1;
}

static int speaker_prepare(void *sink, void *spec)
{
    struct speaker *o = OWN(sink, SPEAKER);
    int wake = o->wake, *segments = (int *)((char *)spec + AT_SPEC_SEGMENTS);
    if (*segments < SEGMENTS) *segments = SEGMENTS;
    lock(o);
    *o = (struct speaker){.fd = -1, .wake = wake, .frame = *(int *)((char *)spec + AT_SPEC_BPF), .paused = -1, .alone = 1, .since = now()};
    unlock(o);
    return o->frame == 4;
}

static int speaker_unprepare(void *sink)
{
    struct speaker *o = OWN(sink, SPEAKER);
    lock(o);
    if (o->fd >= 0) close(o->fd);
    o->fd = -1;
    unlock(o);
    return 1;
}

static int speaker_write(void *sink, void *data, unsigned int size)
{
    struct speaker *o = OWN(sink, SPEAKER);
    int64_t frames = size / 4;
    eventfd_t n;
    eventfd_read(o->wake, &n);
    const int64_t *word = data;
    unsigned int zero = 0;
    while (zero < size / 8 && !word[zero]) zero++;
    lock(o);
    o->silent = zero == size / 8 ? o->silent + frames : 0;
    if (o->fd >= 0 && !listen_to(o)) lose(o);
    if (!o->silent && o->fd < 0 && now() >= o->retry) connect_speaker(o, o->sent ? 100 : SPEAKER_WAIT);
    if (!o->silent && o->alone && o->fd >= 0) go_together(o);
    if (!o->alone && o->silent > QUIET) go_alone(o);
    int together = !o->alone && put(o, data, frames);
    o->sent += frames;
    o->writing = frames;
    if (!o->alone && !together) lose(o);
    for (int waited = 0; o->sent - heard(o) > AHEAD;) {
        int64_t over = o->sent - heard(o) - AHEAD;
        int ms = o->alone ? (int)(over / MS + 1) : 20, fd = o->alone ? -1 : o->fd;
        unlock(o);
        int state = ready(fd, o->wake, ms);
        lock(o);
        if (state == WOKEN && eventfd_read(o->wake, &n) == 0) break;
        if (!o->alone && state != WOKEN && !listen_to(o)) lose(o);
        waited = state == READY ? 0 : waited + ms;
        if (!o->alone && waited > 1000) lose(o); // Fall back to the local clock if the output stops responding.
    }
    o->writing = 0;
    unlock(o);
    return (int)size;
}

static int64_t at_ear(const struct speaker *o)
{
    return o->paused >= 0 ? o->paused : heard(o) - (o->alone ? 0 : o->on_way);
}

static unsigned int speaker_delay(void *sink)
{
    struct speaker *o = OWN(sink, SPEAKER);
    lock(o);
    int64_t n = o->sent - o->writing - at_ear(o);
    unlock(o);
    return n > 0 ? (unsigned int)n : 0;
}

static void speaker_pause(void *sink)
{
    struct speaker *o = OWN(sink, SPEAKER);
    lock(o);
    int64_t at = at_ear(o);
    o->paused = at > 0 ? at : 0;
    unlock(o);
    eventfd_write(o->wake, 1);
}

static void speaker_resume(void *sink)
{
    struct speaker *o = OWN(sink, SPEAKER);
    lock(o);
    o->paused = -1;
    unlock(o);
}

static void speaker_reset(void *sink)
{
    speaker_resume(sink);
    eventfd_write(((struct speaker *)OWN(sink, SPEAKER))->wake, 1);
}

static void speaker_finalize(void *object)
{
    speaker_unprepare(object);
    close(((struct speaker *)OWN(object, SPEAKER))->wake);
    ((void (*)(void *))SLOT(speaker_class, AT_FINALIZE))(object);
}

static void speaker_class_init(void *class, void *data)
{
    (void)data;
    speaker_class = g_type_class_peek_parent(class);
    SLOT(class, AT_FINALIZE) = speaker_finalize;
    SLOT(class, AT_SINK_OPEN) = speaker_open;
    SLOT(class, AT_SINK_CLOSE) = speaker_close;
    SLOT(class, AT_SINK_PREPARE) = speaker_prepare;
    SLOT(class, AT_SINK_UNPREPARE) = speaker_unprepare;
    SLOT(class, AT_SINK_WRITE) = speaker_write;
    SLOT(class, AT_SINK_DELAY) = speaker_delay;
    SLOT(class, AT_SINK_RESET) = speaker_reset;
    SLOT(class, AT_SINK_PAUSE) = speaker_pause;
    SLOT(class, AT_SINK_RESUME) = speaker_resume;
    GstCaps *caps = gst_caps_from_string("audio/x-raw, format=S16LE, layout=interleaved, rate=48000, channels=2");
    gst_element_class_add_pad_template(class, gst_pad_template_new("sink", PAD_SINK, PAD_ALWAYS, caps));
    gst_mini_object_unref(caps);
    gst_element_class_set_static_metadata(class, "Nepantla app speaker", "Sink/Audio", "Plays in the Android app", "Goulielmos");
}

static void speaker_init(void *object, void *class)
{
    (void)class;
    *(struct speaker *)OWN(object, SPEAKER) = (struct speaker){.fd = -1, .wake = eventfd(0, EFD_CLOEXEC | EFD_NONBLOCK)};
}

static int add_type(int kind, GType parent, const char *name, unsigned int class_size, void (*class_init)(void *, void *),
                    size_t own, void (*init)(void *, void *))
{
    struct type_query q = {};
    g_type_query(parent, &q);
    if (q.class_size != class_size) {
        fprintf(stderr, "nepantla-rtc: GStreamer's class of %s has %u bytes instead of %u\n", name, q.class_size, class_size);
        return 0;
    }
    parents[kind] = (q.instance_size + 15) & ~15u;
    types[kind] = g_type_register_static_simple(parent, name, class_size, class_init, parents[kind] + (unsigned int)own, init, 0);
    return types[kind] != 0;
}

static int add_content(void *plugin)
{
    static const struct interface_info address = {.init = content_interface};
    if (!add_type(CONTENT, gst_push_src_get_type(), "NepantlaContentSource", SIZE_PUSH_SRC_CLASS, content_class_init, sizeof(struct content), content_init))
        return 0;
    g_type_add_interface_static(types[CONTENT], gst_uri_handler_get_type(), &address);
    return gst_element_register(plugin, "nepantlacontentsrc", RANK_PRIMARY + 200, types[CONTENT]);
}

static int add_devices(void *plugin)
{
    return add_type(SOURCE, gst_push_src_get_type(), "NepantlaRtcSource", SIZE_PUSH_SRC_CLASS, source_class_init, sizeof(struct source), source_init) &&
           add_type(SPEAKER, gst_audio_sink_get_type(), "NepantlaRtcSpeaker", SIZE_AUDIO_SINK_CLASS, speaker_class_init, sizeof(struct output), speaker_init) &&
           add_type(DEVICE, gst_device_get_type(), "NepantlaRtcDevice", SIZE_DEVICE_CLASS, device_class_init, sizeof(struct device), NULL) &&
           add_type(PROVIDER, gst_device_provider_get_type(), "NepantlaRtcDevices", SIZE_PROVIDER_CLASS, provider_class_init, sizeof(struct provider), provider_init) &&
           gst_element_register(plugin, "nepantlartcsrc", RANK_NONE, types[SOURCE]) &&
           gst_device_provider_register(plugin, "nepantlartcdevices", RANK_PRIMARY + 10, types[PROVIDER]) &&
           gst_element_register(plugin, "nepantlartcsink", RANK_PRIMARY + 100, types[SPEAKER]);
}

static int init(void *plugin)
{
    int content = add_content(plugin);
    return add_devices(plugin) || content;
}

static const struct plugin_desc description = {1, 0, "nepantlartcmedia", "Cameras, microphone, speaker and content of the Android app", init, "1", "GPL",
                                               "nepantla", "Nepantla", "https://github.com/blacksignum/nepantla", NULL, {}};

[[gnu::visibility("default")]] const struct plugin_desc *gst_plugin_nepantlartcmedia_get_desc(void)
{
    return &description;
}

[[gnu::visibility("default")]] void gst_plugin_nepantlartcmedia_register(void)
{
    gst_plugin_register_static(description.major, description.minor, description.name, description.description, init, description.version,
                               description.license, description.source, description.package, description.origin);
}
