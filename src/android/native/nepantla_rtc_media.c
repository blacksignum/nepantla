// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

#ifndef _GNU_SOURCE
#define _GNU_SOURCE
#endif
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <pthread.h>
#include <stddef.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/socket.h>
#include <sys/uio.h>
#include <time.h>
#include <unistd.h>

#include "nepantla_rtc_media.h"

#define SLOTS 6
#define MIN_SIDE 16
#define MAX_SIDE 4096
#define SOUND_ROOM (1 << 16)

struct link {
    int fd;
    pthread_mutex_t mu; // busy, seq and rings: frames are written and releases read on different threads
    uint8_t *ring;
    size_t slot;
    int width, height, stride;
    unsigned busy;
    uint32_t seq, rings; // rings sent so far
};

// A camera image plane. `at` points to the first pixel and `size` gives the number of readable bytes.
struct plane {
    const uint8_t *at;
    size_t size;
    int row, pixel;
};

static int64_t now_ns(void)
{
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return (int64_t)t.tv_sec * 1000000000 + t.tv_nsec;
}

static struct link *link_new(int *peer)
{
    struct link *l = calloc(1, sizeof *l);
    int p[2], room = SOUND_ROOM;
    if (!l) return NULL;
    if (socketpair(AF_UNIX, SOCK_SEQPACKET | SOCK_CLOEXEC, 0, p) != 0) {
        free(l);
        return NULL;
    }
    setsockopt(p[0], SOL_SOCKET, SO_SNDBUF, &room, sizeof room);
    pthread_mutex_init(&l->mu, NULL);
    l->fd = p[0];
    *peer = p[1];
    return l;
}

static void link_free(struct link *l)
{
    if (l->ring) munmap(l->ring, SLOTS * l->slot);
    close(l->fd);
    pthread_mutex_destroy(&l->mu);
    free(l);
}

// Notify the peer and shut down both directions to wake blocked readers. Free the link separately with link_free.
static void link_end(struct link *l)
{
    struct nepantla_media m = {.kind = NEPANTLA_MEDIA_GONE, .t = now_ns()};
    send(l->fd, &m, sizeof m, MSG_NOSIGNAL | MSG_DONTWAIT);
    shutdown(l->fd, SHUT_RDWR);
}

// Send a replacement frame ring when the dimensions change. Seal its size before sharing it and use GStreamer's NV12
// row layout.
static int ring_new(struct link *l, int width, int height)
{
    if (width < MIN_SIDE || height < MIN_SIDE || width > MAX_SIDE || height > MAX_SIDE) return 0;
    if ((width | height) & 1) return 0;
    int stride = (width + 3) & ~3;
    size_t page = (size_t)sysconf(_SC_PAGESIZE), slot = ((size_t)stride * height * 3 / 2 + page - 1) / page * page;
    int mem = memfd_create("nepantla-ring", MFD_CLOEXEC | MFD_ALLOW_SEALING);
    if (mem < 0) return 0;
    void *at = MAP_FAILED;
    if (ftruncate(mem, (off_t)(SLOTS * slot)) == 0)
        at = mmap(NULL, SLOTS * slot, PROT_READ | PROT_WRITE, MAP_SHARED, mem, 0);
    if (at == MAP_FAILED) {
        close(mem);
        return 0;
    }
    if (fcntl(mem, F_ADD_SEALS, F_SEAL_SHRINK | F_SEAL_GROW) != 0) goto fail;
    // F_SEAL_FUTURE_WRITE is optional on older kernels. The size seals above are mandatory.
    fcntl(mem, F_ADD_SEALS, F_SEAL_FUTURE_WRITE);
    fcntl(mem, F_ADD_SEALS, F_SEAL_SEAL);
    struct nepantla_media m = {.kind = NEPANTLA_MEDIA_RING, .a = SLOTS, .b = (uint32_t)slot,
                               .c = (uint32_t)width << 16 | (uint32_t)height, .t = now_ns()};
    struct iovec v = {&m, sizeof m};
    union {
        char bytes[CMSG_SPACE(sizeof(int))];
        struct cmsghdr head;
    } c = {0};
    struct msghdr h = {.msg_iov = &v, .msg_iovlen = 1, .msg_control = &c, .msg_controllen = sizeof c};
    struct cmsghdr *k = CMSG_FIRSTHDR(&h);
    *k = (struct cmsghdr){.cmsg_level = SOL_SOCKET, .cmsg_type = SCM_RIGHTS, .cmsg_len = CMSG_LEN(sizeof(int))};
    memcpy(CMSG_DATA(k), &mem, sizeof mem);
    if (sendmsg(l->fd, &h, MSG_NOSIGNAL | MSG_DONTWAIT) != sizeof m) goto fail;
    close(mem);
    if (l->ring) munmap(l->ring, SLOTS * l->slot);
    pthread_mutex_lock(&l->mu);
    l->rings++;
    l->busy = 0;
    pthread_mutex_unlock(&l->mu);
    l->ring = at;
    l->slot = slot;
    l->width = width;
    l->height = height;
    l->stride = stride;
    return 1;
fail:
    munmap(at, SLOTS * slot);
    close(mem);
    return 0;
}

// Process one message and reclaim any released slot. Return zero if the peer or link_end closed the socket.
static int link_released(struct link *l)
{
    struct nepantla_media m;
    ssize_t n;
    while ((n = recv(l->fd, &m, sizeof m, 0)) < 0 && errno == EINTR) {}
    if (n <= 0) return 0;
    if (n == sizeof m && m.kind == NEPANTLA_MEDIA_RELEASE && m.a < SLOTS) {
        pthread_mutex_lock(&l->mu);
        if (m.b + 1 == l->rings) l->busy &= ~(1u << m.a); // Ignore releases for a previous ring.
        pthread_mutex_unlock(&l->mu);
    }
    return 1;
}

static int fits(const struct plane *p, int width, int height)
{
    if (!p->at || p->row <= 0 || p->pixel <= 0 || p->row > 1 << 20 || p->pixel > 64) return 0;
    return (size_t)(height - 1) * p->row + (size_t)(width - 1) * p->pixel < p->size;
}

// Rotate the source plane clockwise, crop it and scale it to dw by dh using nearest-neighbor sampling. Source
// dimensions precede rotation. Output samples are step bytes apart in rows of stride bytes.
static void turn(const struct plane *p, int width, int height, int rotation, int cx, int cy, int cw, int ch,
                 uint8_t *to, int dw, int dh, int stride, int step)
{
    ptrdiff_t base = 0, dx = p->pixel, dy = p->row;
    if (rotation == 90) {
        base = (ptrdiff_t)(height - 1) * p->row;
        dx = -p->row;
        dy = p->pixel;
    } else if (rotation == 180) {
        base = (ptrdiff_t)(height - 1) * p->row + (ptrdiff_t)(width - 1) * p->pixel;
        dx = -p->pixel;
        dy = -p->row;
    } else if (rotation == 270) {
        base = (ptrdiff_t)(width - 1) * p->pixel;
        dx = p->row;
        dy = -p->pixel;
    }
    ptrdiff_t column[MAX_SIDE];
    for (int x = 0; x < dw; x++) column[x] = (cx + (int)((2 * (int64_t)x + 1) * cw / (2 * dw))) * dx;
    int straight = dx == 1 && step == 1 && cw == dw;
    for (int y = 0; y < dh; y++) {
        const uint8_t *from = p->at + base + (cy + (int)((2 * (int64_t)y + 1) * ch / (2 * dh))) * dy;
        uint8_t *line = to + (size_t)y * stride;
        if (straight)
            memcpy(line, from + column[0], (size_t)dw);
        else
            for (int x = 0; x < dw; x++) line[(size_t)x * step] = from[column[x]];
    }
}

// Convert full-range camera samples to limited-range video (16 to 235 for luma and 16 to 240 for chroma).
static void narrow(uint8_t *at, int width, int height, int stride, unsigned scale, unsigned plus)
{
    for (int y = 0; y < height; y++, at += stride)
        for (int x = 0; x < width; x++) at[x] = (uint8_t)((at[x] * scale + plus) >> 8);
}

// Rotate and center-crop a YUV_420_888 image to the output aspect ratio. Scale as needed and write NV12 rows to dst.
// Reject invalid dimensions, strides and undersized planes.
static int convert(const struct plane planes[3], int sw, int sh, int rotation, uint8_t *dst, int dw, int dh, int stride)
{
    if (sw < 2 || sh < 2 || sw > 2 * MAX_SIDE || sh > 2 * MAX_SIDE || (sw | sh | dw | dh) & 1) return 0;
    if (rotation != 0 && rotation != 90 && rotation != 180 && rotation != 270) return 0;
    if (dw < 2 || dh < 2 || dw > MAX_SIDE || dh > MAX_SIDE || stride < dw) return 0;
    if (!fits(&planes[0], sw, sh) || !fits(&planes[1], sw / 2, sh / 2) || !fits(&planes[2], sw / 2, sh / 2)) return 0;
    int rw = rotation % 180 ? sh : sw, rh = rotation % 180 ? sw : sh, cw = rw, ch = rh;
    if ((int64_t)rw * dh > (int64_t)rh * dw)
        cw = (int)((int64_t)rh * dw / dh) & ~1;
    else
        ch = (int)((int64_t)rw * dh / dw) & ~1;
    if (cw < 2 || ch < 2) return 0;
    int cx = (rw - cw) / 2 & ~1, cy = (rh - ch) / 2 & ~1;
    turn(&planes[0], sw, sh, rotation, cx, cy, cw, ch, dst, dw, dh, stride, 1);
    uint8_t *uv = dst + (size_t)stride * dh;
    const struct plane *u = &planes[1], *v = &planes[2];
    // Copy whole rows when the camera already supplies NV12.
    int nv12 = u->pixel == 2 && v->pixel == 2 && v->at == u->at + 1 && v->row == u->row;
    if (nv12 && rotation == 0 && cw == dw && ch == dh) {
        for (int y = 0; y < dh / 2; y++) {
            const uint8_t *from = u->at + (size_t)(cy / 2 + y) * u->row + cx;
            uint8_t *line = uv + (size_t)y * stride;
            memcpy(line, from, (size_t)dw - 1);
            line[dw - 1] = v->at[(size_t)(cy / 2 + y) * v->row + cx + dw - 2];
        }
        return 1;
    }
    for (int k = 0; k < 2; k++)
        turn(&planes[1 + k], sw / 2, sh / 2, rotation, cx / 2, cy / 2, cw / 2, ch / 2, uv + k, dw / 2, dh / 2, stride,
             2);
    return 1;
}

// Send a new ring if the frame dimensions change. Return 1 on success, 0 if no slot or socket space is available,
// and -1 for invalid input or a disconnected peer.
static int ring_frame(struct link *l, const struct plane planes[3], int sw, int sh, int rotation, int full, int width,
                      int height, int64_t taken)
{
    if ((!l->ring || width != l->width || height != l->height) && !ring_new(l, width, height)) return -1;
    pthread_mutex_lock(&l->mu);
    int s = __builtin_ctz(~l->busy);
    if (s < SLOTS) l->busy |= 1u << s;
    uint32_t seq = l->seq;
    pthread_mutex_unlock(&l->mu);
    if (s >= SLOTS) return 0;
    struct nepantla_media m = {.kind = NEPANTLA_MEDIA_FRAME, .a = (uint32_t)s, .b = seq, .t = taken};
    int r = -1;
    uint8_t *to = l->ring + (size_t)s * l->slot;
    if (convert(planes, sw, sh, rotation, to, width, height, l->stride)) {
        if (full) {
            narrow(to, width, height, l->stride, 220, 4224);
            narrow(to + (size_t)l->stride * height, width, height / 2, l->stride, 225, 4096);
        }
        r = send(l->fd, &m, sizeof m, MSG_NOSIGNAL | MSG_DONTWAIT) == sizeof m ? 1
            : errno == EAGAIN || errno == ENOBUFS ? 0 : -1;
    }
    pthread_mutex_lock(&l->mu);
    if (r == 1)
        l->seq = seq + 1;
    else
        l->busy &= ~(1u << s);
    pthread_mutex_unlock(&l->mu);
    return r;
}

// Send one S16LE PCM period with the capture timestamp of its first sample. Return 1 on success, 0 on backpressure
// and -1 on failure.
static int pcm_send(struct link *l, const void *pcm, int frames, int channels, int64_t taken)
{
    struct nepantla_media m = {.kind = NEPANTLA_MEDIA_PCM, .a = (uint32_t)frames, .t = taken};
    struct iovec v[2] = {{&m, sizeof m}, {(void *)pcm, (size_t)frames * channels * 2}};
    struct msghdr h = {.msg_iov = v, .msg_iovlen = 2};
    if (sendmsg(l->fd, &h, MSG_NOSIGNAL | MSG_DONTWAIT) >= 0) return 1;
    return errno == EAGAIN || errno == ENOBUFS || errno == EINTR ? 0 : -1;
}

#define PCM_PAUSE (-2)

// Return the number of complete PCM frames or PCM_PAUSE. Skip malformed or oversized messages. Return 0 on timeout
// and -1 on disconnection or error. A negative wait disables the timeout.
static int pcm_receive(struct link *l, void *pcm, size_t room, int channels, int wait)
{
    for (;;) {
        struct pollfd p = {.fd = l->fd, .events = POLLIN};
        int n = poll(&p, 1, wait);
        if (n < 0 && errno == EINTR) continue;
        if (n <= 0) return n;
        struct nepantla_media m;
        struct iovec v[2] = {{&m, sizeof m}, {pcm, room}};
        struct msghdr h = {.msg_iov = v, .msg_iovlen = 2};
        ssize_t got = recvmsg(l->fd, &h, MSG_DONTWAIT);
        if (got < 0 && (errno == EAGAIN || errno == EINTR)) continue;
        if (got <= 0) return -1;
        if ((size_t)got < sizeof m || h.msg_flags & MSG_TRUNC) continue;
        if (m.kind == NEPANTLA_MEDIA_PAUSE) return PCM_PAUSE;
        int frames = (int)(((size_t)got - sizeof m) / (2u * (unsigned)channels));
        if (m.kind == NEPANTLA_MEDIA_PCM && frames) return frames;
    }
}

// Report the frame count and output delay. If the socket is full, the next update supersedes this one.
static int played(struct link *l, int64_t frames, int on_way)
{
    struct nepantla_media m = {.kind = NEPANTLA_MEDIA_PLAYED, .a = (uint32_t)on_way, .t = frames};
    if (send(l->fd, &m, sizeof m, MSG_NOSIGNAL | MSG_DONTWAIT) >= 0) return 1;
    return errno == EAGAIN || errno == ENOBUFS || errno == EINTR;
}

// Pause page playback after permanent audio focus loss. Return zero if the notification needs to be retried.
static int suspend(struct link *l)
{
    struct nepantla_media m = {.kind = NEPANTLA_MEDIA_PAUSE};
    return send(l->fd, &m, sizeof m, MSG_NOSIGNAL | MSG_DONTWAIT) >= 0;
}

// Return the read end of the device list socket to the plugin and keep the write end.
static int list_pair(int *kept)
{
    int p[2];
    if (socketpair(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0, p) != 0) return -1;
    *kept = p[0];
    return p[1];
}

// Write the entire list atomically. Return zero if the reader disconnected or stopped reading.
static int list_tell(int fd, const void *text, size_t n)
{
    return send(fd, text, n, MSG_NOSIGNAL | MSG_DONTWAIT) == (ssize_t)n;
}

static int list_listened(int fd)
{
    struct pollfd p = {.fd = fd};
    return poll(&p, 1, 0) == 0 || !(p.revents & (POLLHUP | POLLERR));
}

#ifndef NEPANTLA_MEDIA_TEST
#include <jni.h>

#define MEDIA(name) Java_io_github_blacksignum_nepantla_Media_##name
#define LINK(handle) ((struct link *)(intptr_t)(handle))

JNIEXPORT jlong JNICALL MEDIA(link)(JNIEnv *env, jclass cls, jintArray peer)
{
    (void)cls;
    int other = -1;
    struct link *l = link_new(&other);
    if (l) (*env)->SetIntArrayRegion(env, peer, 0, 1, &(jint){other});
    return (jlong)(intptr_t)l;
}

JNIEXPORT void JNICALL MEDIA(end)(JNIEnv *env, jclass cls, jlong link)
{
    (void)env, (void)cls;
    link_end(LINK(link));
}

JNIEXPORT void JNICALL MEDIA(free)(JNIEnv *env, jclass cls, jlong link)
{
    (void)env, (void)cls;
    link_free(LINK(link));
}

JNIEXPORT void JNICALL MEDIA(drop)(JNIEnv *env, jclass cls, jint fd)
{
    (void)env, (void)cls;
    close(fd);
}

JNIEXPORT jboolean JNICALL MEDIA(ring)(JNIEnv *env, jclass cls, jlong link, jint width, jint height)
{
    (void)env, (void)cls;
    return ring_new(LINK(link), width, height) != 0;
}

JNIEXPORT jboolean JNICALL MEDIA(released)(JNIEnv *env, jclass cls, jlong link)
{
    (void)env, (void)cls;
    return link_released(LINK(link)) != 0;
}

// box holds the crop's left, top, width and height; buffers and strides the three planes of the Image.
JNIEXPORT jint JNICALL MEDIA(frame)(JNIEnv *env, jclass cls, jlong link, jobjectArray buffers, jintArray strides,
                                    jintArray box, jint rotation, jboolean full, jint out_width, jint out_height,
                                    jlong taken)
{
    (void)cls;
    jint s[6], b[4];
    (*env)->GetIntArrayRegion(env, strides, 0, 6, s);
    (*env)->GetIntArrayRegion(env, box, 0, 4, b);
    if ((*env)->ExceptionCheck(env)) return -1;
    int left = b[0] & ~1, top = b[1] & ~1, width = b[2] & ~1, height = b[3] & ~1;
    if (left < 0 || top < 0 || width < 2 || height < 2) return -1;
    struct plane p[3];
    for (int i = 0; i < 3; i++) {
        jobject buffer = (*env)->GetObjectArrayElement(env, buffers, i);
        const uint8_t *at = buffer ? (*env)->GetDirectBufferAddress(env, buffer) : NULL;
        jlong size = buffer ? (*env)->GetDirectBufferCapacity(env, buffer) : 0;
        (*env)->DeleteLocalRef(env, buffer);
        int row = s[2 * i], pixel = s[2 * i + 1], half = i ? 2 : 1;
        if (!at || row <= 0 || pixel <= 0) return -1;
        int64_t skip = (int64_t)(top / half) * row + (int64_t)(left / half) * pixel;
        if (skip >= size) return -1;
        p[i] = (struct plane){at + skip, (size_t)(size - skip), row, pixel};
    }
    return ring_frame(LINK(link), p, width, height, rotation, full, out_width, out_height, taken);
}

JNIEXPORT jint JNICALL MEDIA(send)(JNIEnv *env, jclass cls, jlong link, jobject pcm, jint frames, jint channels,
                                   jlong taken)
{
    (void)cls;
    const void *at = (*env)->GetDirectBufferAddress(env, pcm);
    jlong size = (*env)->GetDirectBufferCapacity(env, pcm);
    if (!at || frames <= 0 || channels < 1 || channels > 2 || (int64_t)frames * channels * 2 > size) return -1;
    return pcm_send(LINK(link), at, frames, channels, taken);
}

JNIEXPORT jint JNICALL MEDIA(receive)(JNIEnv *env, jclass cls, jlong link, jobject pcm, jint channels, jint wait)
{
    (void)cls;
    void *at = (*env)->GetDirectBufferAddress(env, pcm);
    jlong size = (*env)->GetDirectBufferCapacity(env, pcm);
    if (!at || size <= 0 || channels < 1 || channels > 2) return -1;
    return pcm_receive(LINK(link), at, (size_t)size, channels, wait);
}

JNIEXPORT jboolean JNICALL MEDIA(played)(JNIEnv *env, jclass cls, jlong link, jlong frames, jint on_way)
{
    (void)env, (void)cls;
    return played(LINK(link), frames, on_way) != 0;
}

JNIEXPORT jboolean JNICALL MEDIA(suspend)(JNIEnv *env, jclass cls, jlong link)
{
    (void)env, (void)cls;
    return suspend(LINK(link)) != 0;
}

JNIEXPORT jint JNICALL MEDIA(listPair)(JNIEnv *env, jclass cls, jintArray kept)
{
    (void)cls;
    int own = -1, other = list_pair(&own);
    if (other >= 0) (*env)->SetIntArrayRegion(env, kept, 0, 1, &(jint){own});
    return other;
}

JNIEXPORT jboolean JNICALL MEDIA(tell)(JNIEnv *env, jclass cls, jint fd, jbyteArray text)
{
    (void)cls;
    char b[1 << 14];
    jsize n = (*env)->GetArrayLength(env, text);
    if (n < 0 || (size_t)n > sizeof b) return 0;
    (*env)->GetByteArrayRegion(env, text, 0, n, (jbyte *)b);
    return list_tell(fd, b, (size_t)n) != 0;
}

JNIEXPORT jboolean JNICALL MEDIA(listened)(JNIEnv *env, jclass cls, jint fd)
{
    (void)env, (void)cls;
    return list_listened(fd) != 0;
}
#endif
