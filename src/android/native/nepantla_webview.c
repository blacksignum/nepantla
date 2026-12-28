// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

#include <EGL/egl.h>
#include <EGL/eglext.h>
#include <GLES3/gl3.h>
#include <GLES2/gl2ext.h>
#include <android/bitmap.h>
#include <android/choreographer.h>
#include <android/log.h>
#include <android/looper.h>
#include <errno.h>
#include <jni.h>
#include <poll.h>
#include <pthread.h>
#include <stdatomic.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <sys/syscall.h>
#include <unistd.h>

#include "nepantla_protocol.h"
#include "aw_draw_fn.h"

#define TAG "Nepantla"
#define LOG(...) __android_log_print(ANDROID_LOG_INFO, TAG, __VA_ARGS__)
#define MAXB 16
#define MAXG 64
#define MAX_WAITING 32
#define MAX_UA 4096
#define MAX_KEYMAP (192 * 1024)
#define MAX_TEXT (16 * 1024)
#define MAX_FINGERS 32
#define PARTS 4
#define STALL_MS 1000
#define RX_BUF (64 * 1024 + 16)
#define MOD_INVALID 0x00ffffffffffffffull

#ifndef EGL_LINUX_DMA_BUF_EXT
#define EGL_LINUX_DMA_BUF_EXT 0x3270
#endif
#ifndef EGL_LINUX_DRM_FOURCC_EXT
#define EGL_LINUX_DRM_FOURCC_EXT 0x3271
#endif

struct frame {
    int valid, dmabuf, told;
    int32_t top;
    uint32_t gen, frame_id, buffer_id;
    struct nepantla_msg m;
    uint8_t *map;
    size_t len;
};

struct newbuf {
    uint32_t id;
    int nfd, fds[4];
    struct nepantla_dmabuf_msg meta;
};

struct import {
    int used, gone, failed, nfd, fds[4];
    uint32_t id;
    struct nepantla_dmabuf_msg meta;
    EGLImageKHR img;
    GLuint tex;
};

struct trash {
    EGLImageKHR img;
    GLuint tex;
};

struct script {
    struct script *next;
    size_t len;
    uint8_t data[];
};

struct program {
    GLuint id;
    GLint matrix, least;
};

struct wv {
    atomic_int refs, stop, inval;
    int functor;
    jweak view, listener;
    jmethodID on_event, on_peer;
    pthread_mutex_t mu, send_mu;
    int sock;
    uint32_t gen;
    uint8_t *page, *settings, *keymap, *js, *compat;
    size_t page_len, settings_len, keymap_len, js_len, compat_len;
    struct script *scripts;
    int n_scripts;
    uint32_t last_script;
    int focused;
    int32_t width, height;
    uint32_t density;
    struct {
        int32_t height, y;
    } parts[PARTS];
    int next_part, asks_part;
    struct nepantla_event_head part;
    struct frame pending;
    struct newbuf q_new[MAXB];
    int n_new, q_reset;
    uint32_t q_gone[MAXG];
    int n_gone;
    struct frame synced, shown;
    struct import imports[MAXB];
    struct trash trash[MAXB];
    int n_trash;
    atomic_int clear;
    EGLDisplay dpy;
    EGLSyncKHR fence;
    struct program oes, flat;
    GLuint shm_tex;
    int gl_ok, shm_w, shm_h, uploaded;
    int64_t prev_frame_ns, period_ns;
};

static const char *const PATHS[] = {"/run/xdg/anhaven-window/nepantla.sock", "/run/xdg/anhaven-hub/nepantla.sock"};
static const EGLint PLANE_ATTR[4][5] = {
    {0x3272, 0x3273, 0x3274, 0x3443, 0x3444},
    {0x3275, 0x3276, 0x3277, 0x3445, 0x3446},
    {0x3278, 0x3279, 0x327A, 0x3447, 0x3448},
    {0x3440, 0x3441, 0x3442, 0x3449, 0x344A},
};

static const char CARD[] = "#extension GL_OES_EGL_image_external : require\n"
                           "precision mediump float; varying vec2 v; uniform float least; uniform samplerExternalOES t;\n"
                           "void main() { vec4 c = texture2D(t, v); gl_FragColor = vec4(c.rgb, max(c.a, least)); }\n";
static const char MEMORY[] = "precision mediump float; varying vec2 v; uniform float least; uniform sampler2D t;\n"
                             "void main() { vec4 c = texture2D(t, v); gl_FragColor = vec4(c.rgb, max(c.a, least)); }\n";

static JavaVM *jvm;
static struct nepantla_hello hello;
static jmethodID invalidate_mid;
static const struct AwDrawFnFunctionTable *table;
static int render_mode = -1;
static atomic_int clip_kinds = -1;
static PFNEGLCREATEIMAGEKHRPROC create_image;
static PFNEGLDESTROYIMAGEKHRPROC destroy_image;
static PFNGLEGLIMAGETARGETTEXTURE2DOESPROC image_target;
static PFNEGLCREATESYNCKHRPROC create_sync;
static PFNEGLCLIENTWAITSYNCKHRPROC wait_sync;
static PFNEGLDESTROYSYNCKHRPROC destroy_sync;
static struct {
    pthread_mutex_t mu;
    int state;
    EGLDisplay dpy;
    EGLSurface surface;
    EGLContext context;
    struct program oes;
} reader = {.mu = PTHREAD_MUTEX_INITIALIZER};

static void close_fds(int *fds, int n)
{
    for (int i = 0; i < n; i++)
        if (fds[i] >= 0) close(fds[i]);
}

static JNIEnv *get_env(int *attached)
{
    JNIEnv *env = NULL;
    *attached = 0;
    if ((*jvm)->GetEnv(jvm, (void **)&env, JNI_VERSION_1_6) == JNI_OK) return env;
    if ((*jvm)->AttachCurrentThread(jvm, &env, NULL) != JNI_OK) return NULL;
    *attached = 1;
    return env;
}

static int send_bytes(struct wv *v, const void *p, size_t n, int flags)
{
    pthread_mutex_lock(&v->send_mu);
    int r = v->sock >= 0 ? (int)send(v->sock, p, n, MSG_NOSIGNAL | flags) : -1;
    pthread_mutex_unlock(&v->send_mu);
    return r;
}

static void send_msg(struct wv *v, const struct nepantla_msg *m, int flags)
{
    send_bytes(v, m, sizeof *m, flags);
}

static int send_big(struct wv *v, const uint8_t *p, size_t n)
{
    if (n <= NEPANTLA_INLINE) return send_bytes(v, p, n, 0);
    int fd = (int)syscall(SYS_memfd_create, "nepantla", 1u);
    if (fd < 0) return -1;
    size_t at = 0;
    while (at < n) {
        ssize_t k = write(fd, p + at, n - at);
        if (k <= 0) break;
        at += (size_t)k;
    }
    struct nepantla_event_head head = {.type = NEPANTLA_BIG, .a = (uint32_t)n};
    struct iovec iov = {&head, sizeof head};
    union {
        char buf[CMSG_SPACE(sizeof(int))];
        struct cmsghdr align;
    } c = {{0}};
    struct msghdr mh = {.msg_iov = &iov, .msg_iovlen = 1, .msg_control = c.buf, .msg_controllen = sizeof c.buf};
    struct cmsghdr *h = CMSG_FIRSTHDR(&mh);
    h->cmsg_level = SOL_SOCKET;
    h->cmsg_type = SCM_RIGHTS;
    h->cmsg_len = CMSG_LEN(sizeof fd);
    memcpy(CMSG_DATA(h), &fd, sizeof fd);
    pthread_mutex_lock(&v->send_mu);
    int r = at == n && v->sock >= 0 ? (int)sendmsg(v->sock, &mh, MSG_NOSIGNAL) : -1;
    pthread_mutex_unlock(&v->send_mu);
    close(fd);
    return r;
}

static void send_frame_msg(struct wv *v, uint32_t gen, uint32_t type, uint32_t frame_id, uint32_t buffer_id)
{
    struct nepantla_msg m = {.type = type, .frame_id = frame_id, .buffer_id = buffer_id};
    pthread_mutex_lock(&v->send_mu);
    if (v->sock >= 0 && v->gen == gen) send(v->sock, &m, sizeof m, MSG_NOSIGNAL);
    pthread_mutex_unlock(&v->send_mu);
}

static void forget(struct wv *v, struct frame *f)
{
    if (!f->valid) return;
    send_frame_msg(v, f->gen, NEPANTLA_RELEASE, f->frame_id, f->buffer_id);
    if (f->map) munmap(f->map, f->len);
    f->map = NULL;
    f->valid = 0;
}

static void tell(struct wv *v, struct frame *f)
{
    if (!f->told) send_frame_msg(v, f->gen, NEPANTLA_PRESENTED, f->frame_id, 0);
    f->told = 1;
}

static int32_t part_of(struct wv *v, int32_t height)
{
    for (int i = 0; i < PARTS; i++)
        if (v->parts[i].height == height) return v->parts[i].y;
    return 0;
}

static void send_clip(struct wv *v, int kinds)
{
    struct nepantla_clip m = {.type = NEPANTLA_CLIP, .kinds = (uint32_t)kinds};
    send_bytes(v, &m, sizeof m, 0);
}

static int posts(const uint8_t *page, size_t len)
{
    static const char mark[] = "\0POST";
    struct nepantla_load_head h;
    memcpy(&h, page, sizeof h);
    size_t at = sizeof h + (size_t)h.url_len + h.html_len, n = sizeof mark - 1;
    return h.type == NEPANTLA_LOAD && at + n <= len && memcmp(page + at, mark, n) == 0;
}

static void send_page(struct wv *v)
{
    if (send_big(v, v->page, v->page_len) < 0) {
        LOG("page of %zu bytes not sent", v->page_len);
    } else if (posts(v->page, v->page_len)) { // A form goes out once, even if the Linux side then falls.
        free(v->page);
        v->page = NULL;
        v->page_len = 0;
    }
}

static struct script *send_state(struct wv *v)
{
    struct script *lost = NULL;
    if (v->width > 0 && v->height > 0) {
        struct nepantla_msg m = {.type = NEPANTLA_RESIZE, .width = v->width, .height = v->height, .pool_size = v->density};
        send_msg(v, &m, 0);
    }
    if (v->settings && send_bytes(v, v->settings, v->settings_len, 0) < 0) LOG("settings not sent");
    if (v->keymap && send_bytes(v, v->keymap, v->keymap_len, 0) < 0) LOG("keymap not sent");
    if (v->focused) {
        struct nepantla_msg m = {.type = NEPANTLA_FOCUS, .pstate = 1};
        send_msg(v, &m, 0);
    }
    int kinds = atomic_load(&clip_kinds);
    if (kinds >= 0) send_clip(v, kinds);
    if (v->js && send_big(v, v->js, v->js_len) < 0) LOG("interfaces not sent");
    if (v->compat && send_big(v, v->compat, v->compat_len) < 0) LOG("listeners and scripts not sent");
    if (v->asks_part) send_bytes(v, &v->part, sizeof v->part, 0);
    if (v->page) send_page(v);
    while (v->scripts) {
        struct script *s = v->scripts;
        int sent = send_big(v, s->data, s->len) >= 0;
        v->scripts = s->next;
        s->next = lost;
        if (sent) {
            struct nepantla_event_head h;
            memcpy(&h, s->data, sizeof h);
            if (h.type == NEPANTLA_EVAL && h.a) v->last_script = h.a;
            free(s);
        } else {
            LOG("script of %zu bytes not sent", s->len);
            lost = s;
        }
    }
    v->n_scripts = 0;
    return lost;
}

static void free_wv(struct wv *v)
{
    for (int i = 0; i < MAXB; i++) {
        struct import *im = &v->imports[i];
        if (!im->used) continue;
        if (im->img && destroy_image) destroy_image(v->dpy, im->img);
        close_fds(im->fds, im->nfd);
    }
    for (int i = 0; i < v->n_trash; i++)
        if (v->trash[i].img && destroy_image) destroy_image(v->dpy, v->trash[i].img);
    for (int i = 0; i < v->n_new; i++) close_fds(v->q_new[i].fds, v->q_new[i].nfd);
    if (v->pending.map) munmap(v->pending.map, v->pending.len);
    if (v->synced.map) munmap(v->synced.map, v->synced.len);
    if (v->shown.map) munmap(v->shown.map, v->shown.len);
    int attached;
    JNIEnv *env = get_env(&attached);
    if (env) {
        (*env)->DeleteWeakGlobalRef(env, v->view);
        if (v->listener) (*env)->DeleteWeakGlobalRef(env, v->listener);
        if (attached) (*jvm)->DetachCurrentThread(jvm);
    }
    free(v->page);
    free(v->settings);
    free(v->keymap);
    free(v->js);
    free(v->compat);
    while (v->scripts) {
        struct script *s = v->scripts;
        v->scripts = s->next;
        free(s);
    }
    pthread_mutex_destroy(&v->mu);
    pthread_mutex_destroy(&v->send_mu);
    free(v);
}

static void wv_unref(struct wv *v)
{
    if (atomic_fetch_sub(&v->refs, 1) == 1) free_wv(v);
}

static int connect_any(void)
{
    if (!hello.magic[0]) return -1;
    for (unsigned i = 0; i < sizeof PATHS / sizeof *PATHS; i++) {
        int s = socket(AF_UNIX, SOCK_SEQPACKET | SOCK_CLOEXEC, 0);
        if (s < 0) return -1;
        struct sockaddr_un sa = {.sun_family = AF_UNIX};
        strncpy(sa.sun_path, PATHS[i], sizeof sa.sun_path - 1);
        if (connect(s, (struct sockaddr *)&sa, sizeof sa) == 0 && send(s, &hello, sizeof hello, MSG_NOSIGNAL) == sizeof hello) {
            LOG("connected %s", PATHS[i]);
            return s;
        }
        close(s);
    }
    return -1;
}

static void nap(struct wv *v, int ms)
{
    for (int i = 0; i < ms / 20 && !atomic_load(&v->stop); i++) usleep(20000);
}

static void invalidate(struct wv *v, JNIEnv *env)
{
    if (!env || atomic_exchange(&v->inval, 1)) return;
    pthread_mutex_lock(&v->mu);
    jobject o = (*env)->NewLocalRef(env, v->view);
    pthread_mutex_unlock(&v->mu);
    if (!o) {
        atomic_store(&v->inval, 0);
        return;
    }
    (*env)->CallVoidMethod(env, o, invalidate_mid);
    if ((*env)->ExceptionCheck(env)) (*env)->ExceptionClear(env);
    (*env)->DeleteLocalRef(env, o);
}

static void put_pending(struct wv *v, const struct frame *f)
{
    if (v->pending.valid) forget(v, &v->pending);
    v->pending = *f;
    if (part_of(v, f->m.height) < 0) tell(v, &v->pending);
}

static void on_dmabuf(struct wv *v, JNIEnv *env, uint32_t gen, const struct nepantla_dmabuf_msg *d, int *fds, int nfd)
{
    pthread_mutex_lock(&v->mu);
    if ((d->flags & NEPANTLA_DMABUF_FDS) && v->n_new < MAXB && nfd == (int)d->planes) {
        struct newbuf *n = &v->q_new[v->n_new++];
        n->id = d->buffer_id;
        n->nfd = nfd;
        memcpy(n->fds, fds, sizeof(int) * (size_t)nfd);
        n->meta = *d;
        nfd = 0;
    }
    struct frame f = {.valid = 1, .dmabuf = 1, .gen = gen, .frame_id = d->frame_id, .buffer_id = d->buffer_id,
                      .m = {.width = d->width, .height = d->height}};
    put_pending(v, &f);
    pthread_mutex_unlock(&v->mu);
    close_fds(fds, nfd);
    invalidate(v, env);
}

static void on_gone(struct wv *v, uint32_t id)
{
    pthread_mutex_lock(&v->mu);
    int i = 0;
    while (i < v->n_new && v->q_new[i].id != id) i++;
    if (i < v->n_new) {
        close_fds(v->q_new[i].fds, v->q_new[i].nfd);
        v->q_new[i] = v->q_new[--v->n_new];
    } else if (v->n_gone < MAXG) {
        v->q_gone[v->n_gone++] = id;
    }
    pthread_mutex_unlock(&v->mu);
}

static void on_shm(struct wv *v, JNIEnv *env, uint32_t gen, const struct nepantla_msg *m, int fd)
{
    if (m->width <= 0 || m->height <= 0 || m->width > 8192 || m->height > 8192 || m->stride < m->width * 4 ||
        (uint64_t)m->offset + (uint64_t)m->stride * (uint64_t)m->height > m->pool_size || fd < 0) {
        if (fd >= 0) close(fd);
        send_frame_msg(v, gen, NEPANTLA_RELEASE, m->frame_id, m->buffer_id);
        return;
    }
    void *p = mmap(NULL, m->pool_size, PROT_READ, MAP_SHARED, fd, 0);
    close(fd);
    if (p == MAP_FAILED) {
        send_frame_msg(v, gen, NEPANTLA_RELEASE, m->frame_id, m->buffer_id);
        return;
    }
    struct frame f = {.valid = 1, .gen = gen, .frame_id = m->frame_id, .buffer_id = m->buffer_id, .m = *m,
                      .map = p, .len = m->pool_size};
    pthread_mutex_lock(&v->mu);
    put_pending(v, &f);
    pthread_mutex_unlock(&v->mu);
    invalidate(v, env);
}

static void on_page_event(struct wv *v, JNIEnv *env, const uint8_t *p, size_t n)
{
    struct nepantla_event_head h;
    memcpy(&h, p, sizeof h);
    if (!env || !v->listener || !v->on_event) return;
    jobject o = (*env)->NewLocalRef(env, v->listener);
    if (!o) return;
    jsize len = (jsize)(n - sizeof h);
    jbyteArray text = (*env)->NewByteArray(env, len);
    if (text) {
        (*env)->SetByteArrayRegion(env, text, 0, len, (const jbyte *)(p + sizeof h));
        (*env)->CallVoidMethod(env, o, v->on_event, (jint)h.kind, (jint)h.a, (jint)h.b, text);
        (*env)->DeleteLocalRef(env, text);
    }
    if ((*env)->ExceptionCheck(env)) (*env)->ExceptionClear(env);
    (*env)->DeleteLocalRef(env, o);
}

static void on_lost(struct wv *v, JNIEnv *env, uint32_t id, uint32_t last)
{
    struct nepantla_event_head h = {.type = NEPANTLA_EVENT, .kind = NEPANTLA_EV_EVAL_LOST, .a = id, .b = last};
    on_page_event(v, env, (const uint8_t *)&h, sizeof h);
}

static void on_peer(struct wv *v, JNIEnv *env, int fd, uint32_t kind)
{
    jobject o = env && v->listener && v->on_peer ? (*env)->NewLocalRef(env, v->listener) : NULL;
    if (!o) {
        close(fd);
        return;
    }
    (*env)->CallVoidMethod(env, o, v->on_peer, (jint)fd, (jint)kind);
    if ((*env)->ExceptionCheck(env)) {
        (*env)->ExceptionDescribe(env);
        (*env)->ExceptionClear(env);
    }
    (*env)->DeleteLocalRef(env, o);
}

static void receive(struct wv *v, JNIEnv *env, int s, uint32_t gen)
{
    uint8_t *buf = malloc(RX_BUF);
    if (!buf) return;
    while (!atomic_load(&v->stop)) {
        struct iovec iov = {buf, RX_BUF};
        union {
            char buf[CMSG_SPACE(sizeof(int) * 4)];
            struct cmsghdr align;
        } c;
        struct msghdr mh = {.msg_iov = &iov, .msg_iovlen = 1, .msg_control = c.buf, .msg_controllen = sizeof c.buf};
        ssize_t n = recvmsg(s, &mh, MSG_CMSG_CLOEXEC);
        if (n <= 0) break;
        int fds[4] = {-1, -1, -1, -1}, nfd = 0;
        for (struct cmsghdr *h = CMSG_FIRSTHDR(&mh); h; h = CMSG_NXTHDR(&mh, h)) {
            if (h->cmsg_level != SOL_SOCKET || h->cmsg_type != SCM_RIGHTS) continue;
            int k = (int)((h->cmsg_len - CMSG_LEN(0)) / sizeof(int));
            for (int i = 0; i < k; i++) {
                int fd;
                memcpy(&fd, CMSG_DATA(h) + (size_t)i * sizeof(int), sizeof fd);
                if (nfd < 4)
                    fds[nfd++] = fd;
                else
                    close(fd);
            }
        }
        uint32_t type = 0;
        if (n >= 4) memcpy(&type, buf, sizeof type);
        struct nepantla_dmabuf_msg d;
        struct nepantla_msg m;
        if (n == sizeof d && type == NEPANTLA_FRAME_DMABUF && (memcpy(&d, buf, sizeof d), d.planes >= 1 && d.planes <= 4)) {
            on_dmabuf(v, env, gen, &d, fds, nfd);
        } else if (n == sizeof m && type == NEPANTLA_FRAME) {
            memcpy(&m, buf, sizeof m);
            on_shm(v, env, gen, &m, nfd ? fds[0] : -1);
            close_fds(fds + 1, nfd > 1 ? nfd - 1 : 0);
        } else if (n == sizeof m && type == NEPANTLA_BUFFER_GONE) {
            memcpy(&m, buf, sizeof m);
            close_fds(fds, nfd);
            on_gone(v, m.buffer_id);
        } else if (n >= (ssize_t)sizeof(struct nepantla_event_head) && type == NEPANTLA_EVENT) {
            close_fds(fds, nfd);
            on_page_event(v, env, buf, (size_t)n);
        } else if (n == sizeof(struct nepantla_event_head) && type == NEPANTLA_PEER && nfd == 1) {
            struct nepantla_event_head h;
            memcpy(&h, buf, sizeof h);
            on_peer(v, env, fds[0], h.kind);
        } else {
            close_fds(fds, nfd);
        }
    }
    free(buf);
}

static void *receiver(void *arg)
{
    struct wv *v = arg;
    JNIEnv *env = NULL;
    JavaVMAttachArgs aa = {.version = JNI_VERSION_1_6, .name = "NepantlaRx", .group = NULL};
    if ((*jvm)->AttachCurrentThreadAsDaemon(jvm, &env, &aa) != JNI_OK) env = NULL;
    while (!atomic_load(&v->stop)) {
        int s = connect_any();
        if (s < 0) {
            nap(v, 200);
            continue;
        }
        pthread_mutex_lock(&v->mu);
        pthread_mutex_lock(&v->send_mu);
        v->sock = s;
        uint32_t gen = ++v->gen;
        pthread_mutex_unlock(&v->send_mu);
        struct script *lost = send_state(v);
        pthread_mutex_unlock(&v->mu);
        while (lost) {
            struct script *s = lost;
            struct nepantla_event_head h;
            memcpy(&h, s->data, sizeof h);
            if (h.type == NEPANTLA_EVAL && h.a) on_lost(v, env, h.a, 0);
            lost = s->next;
            free(s);
        }
        receive(v, env, s, gen);
        LOG("disconnected");
        pthread_mutex_lock(&v->mu);
        pthread_mutex_lock(&v->send_mu);
        close(v->sock);
        v->sock = -1;
        pthread_mutex_unlock(&v->send_mu);
        if (v->pending.valid) {
            if (v->pending.map) munmap(v->pending.map, v->pending.len);
            v->pending.map = NULL;
            v->pending.valid = 0;
        }
        for (int i = 0; i < v->n_new; i++) close_fds(v->q_new[i].fds, v->q_new[i].nfd);
        v->n_new = v->n_gone = 0;
        v->q_reset = 1;
        uint32_t last = v->last_script;
        v->last_script = 0;
        pthread_mutex_unlock(&v->mu);
        on_lost(v, env, 0, last);
        nap(v, 200);
    }
    if (env) (*jvm)->DetachCurrentThread(jvm);
    wv_unref(v);
    return NULL;
}

static void on_vsync(int64_t frame_ns, void *data)
{
    struct wv *v = data;
    if (atomic_load(&v->stop)) return;
    if (v->prev_frame_ns) {
        int64_t d = frame_ns - v->prev_frame_ns;
        if (d > 4000000 && d < v->period_ns + v->period_ns / 2) v->period_ns = (v->period_ns * 15 + d) / 16;
    }
    v->prev_frame_ns = frame_ns;
    struct nepantla_msg m = {.type = NEPANTLA_VSYNC, .commit_ns = (uint64_t)frame_ns, .pool_size = (uint32_t)v->period_ns};
    send_msg(v, &m, MSG_DONTWAIT);
    AChoreographer_postFrameCallback64(AChoreographer_getInstance(), on_vsync, v);
}

static void *vsync_thread(void *arg)
{
    struct wv *v = arg;
    ALooper *looper = ALooper_prepare(0);
    ALooper_acquire(looper);
    AChoreographer_postFrameCallback64(AChoreographer_getInstance(), on_vsync, v);
    while (!atomic_load(&v->stop)) ALooper_pollOnce(100, NULL, NULL, NULL);
    ALooper_release(looper);
    wv_unref(v);
    return NULL;
}

// Any thread may drop a buffer, but only the one that draws can delete what the graphics card holds of it.
static void free_import(struct wv *v, struct import *im)
{
    if (im->img || im->tex) v->trash[v->n_trash++] = (struct trash){im->img, im->tex};
    close_fds(im->fds, im->nfd);
    memset(im, 0, sizeof *im);
}

static void empty_trash(struct wv *v)
{
    while (v->n_trash > 0) {
        struct trash *t = &v->trash[--v->n_trash];
        if (t->img) destroy_image(v->dpy, t->img);
        if (t->tex) glDeleteTextures(1, &t->tex);
    }
}

static struct import *find_import(struct wv *v, uint32_t id)
{
    for (int i = 0; i < MAXB; i++)
        if (v->imports[i].used && v->imports[i].id == id) return &v->imports[i];
    return NULL;
}

static int is_shown(struct wv *v, uint32_t id)
{
    return v->shown.valid && v->shown.dmabuf && v->shown.buffer_id == id;
}

static void process_queues(struct wv *v)
{
    if (v->q_reset)
        for (int i = 0; i < MAXB; i++)
            if (v->imports[i].used) v->imports[i].gone = 1;
    for (int k = 0; k < v->n_gone; k++) {
        struct import *im = find_import(v, v->q_gone[k]);
        if (im) im->gone = 1;
    }
    for (int i = 0; i < MAXB; i++)
        if (v->imports[i].used && v->imports[i].gone && !is_shown(v, v->imports[i].id)) free_import(v, &v->imports[i]);
    for (int k = 0; k < v->n_new; k++) {
        struct newbuf *n = &v->q_new[k];
        struct import *old = find_import(v, n->id);
        if (old) free_import(v, old);
        struct import *slot = NULL;
        for (int i = 0; i < MAXB && !slot; i++)
            if (!v->imports[i].used) slot = &v->imports[i];
        if (!slot) {
            close_fds(n->fds, n->nfd);
            continue;
        }
        *slot = (struct import){.used = 1, .id = n->id, .nfd = n->nfd, .meta = n->meta};
        memcpy(slot->fds, n->fds, sizeof(int) * (size_t)n->nfd);
    }
    v->n_new = v->n_gone = v->q_reset = 0;
}

static int import_now(EGLDisplay dpy, struct import *im)
{
    EGLint a[64];
    int n = 0;
    a[n++] = EGL_WIDTH, a[n++] = im->meta.width;
    a[n++] = EGL_HEIGHT, a[n++] = im->meta.height;
    a[n++] = EGL_LINUX_DRM_FOURCC_EXT, a[n++] = (EGLint)im->meta.fourcc;
    for (int p = 0; p < im->nfd; p++) {
        a[n++] = PLANE_ATTR[p][0], a[n++] = im->fds[p];
        a[n++] = PLANE_ATTR[p][1], a[n++] = (EGLint)im->meta.offset[p];
        a[n++] = PLANE_ATTR[p][2], a[n++] = (EGLint)im->meta.stride[p];
        if (im->meta.modifier != MOD_INVALID) {
            a[n++] = PLANE_ATTR[p][3], a[n++] = (EGLint)(uint32_t)im->meta.modifier;
            a[n++] = PLANE_ATTR[p][4], a[n++] = (EGLint)(uint32_t)(im->meta.modifier >> 32);
        }
    }
    a[n++] = EGL_NONE;
    im->img = create_image(dpy, EGL_NO_CONTEXT, EGL_LINUX_DMA_BUF_EXT, NULL, a);
    if (im->img == EGL_NO_IMAGE_KHR) {
        LOG("dmabuf import of buffer %u failed: egl error 0x%x (%dx%d fourcc 0x%08x modifier 0x%llx stride %u)", im->id,
            eglGetError(), im->meta.width, im->meta.height, im->meta.fourcc, (unsigned long long)im->meta.modifier,
            im->meta.stride[0]);
        im->img = NULL;
        im->failed = 1;
        return -1;
    }
    glGenTextures(1, &im->tex);
    glBindTexture(GL_TEXTURE_EXTERNAL_OES, im->tex);
    glTexParameteri(GL_TEXTURE_EXTERNAL_OES, GL_TEXTURE_MIN_FILTER, GL_LINEAR);
    glTexParameteri(GL_TEXTURE_EXTERNAL_OES, GL_TEXTURE_MAG_FILTER, GL_LINEAR);
    glTexParameteri(GL_TEXTURE_EXTERNAL_OES, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE);
    glTexParameteri(GL_TEXTURE_EXTERNAL_OES, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE);
    for (int i = 0; i < 8; i++)
        if (glGetError() == GL_NO_ERROR) break;
    image_target(GL_TEXTURE_EXTERNAL_OES, (GLeglImageOES)im->img);
    GLenum e = glGetError();
    glBindTexture(GL_TEXTURE_EXTERNAL_OES, 0);
    if (e == GL_NO_ERROR) return 0;
    // A texture without the picture would show black: refusing it lets the compositor send another layout.
    LOG("dmabuf buffer %u texture: gl error 0x%x", im->id, e);
    glDeleteTextures(1, &im->tex);
    destroy_image(dpy, im->img);
    im->tex = 0;
    im->img = NULL;
    im->failed = 1;
    return -1;
}

static GLuint shader(GLenum type, const char *src)
{
    GLuint s = glCreateShader(type);
    glShaderSource(s, 1, &src, NULL);
    glCompileShader(s);
    GLint ok = 0;
    glGetShaderiv(s, GL_COMPILE_STATUS, &ok);
    if (!ok) {
        char log[512];
        glGetShaderInfoLog(s, sizeof log, NULL, log);
        LOG("shader: %s", log);
    }
    return s;
}

static struct program program(const char *fs)
{
    static const char *vs = "uniform mat4 m; attribute vec2 p; attribute vec2 c; varying vec2 v;\n"
                            "void main() { v = c; gl_Position = m * vec4(p, 0.0, 1.0); }\n";
    GLuint pr = glCreateProgram(), a = shader(GL_VERTEX_SHADER, vs), b = shader(GL_FRAGMENT_SHADER, fs);
    glAttachShader(pr, a);
    glAttachShader(pr, b);
    glBindAttribLocation(pr, 0, "p");
    glBindAttribLocation(pr, 1, "c");
    glLinkProgram(pr);
    glDeleteShader(a);
    glDeleteShader(b);
    return (struct program){pr, glGetUniformLocation(pr, "m"), glGetUniformLocation(pr, "least")};
}

static void paint(const struct program *p, GLenum target, GLuint tex, const GLfloat *matrix, const GLfloat *quad, int opaque)
{
    glDisable(GL_DEPTH_TEST);
    glDisable(GL_CULL_FACE);
    glBindVertexArray(0);
    glBindBuffer(GL_ARRAY_BUFFER, 0);
    glUseProgram(p->id);
    glUniformMatrix4fv(p->matrix, 1, GL_FALSE, matrix);
    glUniform1f(p->least, opaque ? 1.0f : 0.0f);
    glActiveTexture(GL_TEXTURE0);
    glBindTexture(target, tex);
    glVertexAttribPointer(0, 2, GL_FLOAT, GL_FALSE, 16, quad);
    glVertexAttribPointer(1, 2, GL_FLOAT, GL_FALSE, 16, quad + 2);
    glEnableVertexAttribArray(0);
    glEnableVertexAttribArray(1);
    glDrawArrays(GL_TRIANGLE_STRIP, 0, 4);
    glDisableVertexAttribArray(0);
    glDisableVertexAttribArray(1);
    glBindTexture(target, 0);
    glUseProgram(0);
}

static void find_procs(void)
{
    create_image = (PFNEGLCREATEIMAGEKHRPROC)eglGetProcAddress("eglCreateImageKHR");
    destroy_image = (PFNEGLDESTROYIMAGEKHRPROC)eglGetProcAddress("eglDestroyImageKHR");
    image_target = (PFNGLEGLIMAGETARGETTEXTURE2DOESPROC)eglGetProcAddress("glEGLImageTargetTexture2DOES");
    create_sync = (PFNEGLCREATESYNCKHRPROC)eglGetProcAddress("eglCreateSyncKHR");
    wait_sync = (PFNEGLCLIENTWAITSYNCKHRPROC)eglGetProcAddress("eglClientWaitSyncKHR");
    destroy_sync = (PFNEGLDESTROYSYNCKHRPROC)eglGetProcAddress("eglDestroySyncKHR");
}

static int procs_ok(void)
{
    static pthread_once_t once = PTHREAD_ONCE_INIT;
    pthread_once(&once, find_procs);
    return create_image && destroy_image && image_target && create_sync && wait_sync && destroy_sync;
}

static int gl_setup(struct wv *v)
{
    if (v->gl_ok) return v->gl_ok > 0;
    v->dpy = eglGetCurrentDisplay();
    if (v->dpy == EGL_NO_DISPLAY || !procs_ok()) {
        LOG("no current EGL display or missing EGL extensions");
        v->gl_ok = -1;
        return 0;
    }
    v->oes = program(CARD);
    v->flat = program(MEMORY);
    glGenTextures(1, &v->shm_tex);
    glBindTexture(GL_TEXTURE_2D, v->shm_tex);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE);
    glBindTexture(GL_TEXTURE_2D, 0);
    v->shm_w = v->shm_h = 0;
    v->gl_ok = 1;
    return 1;
}

static void retire_shown(struct wv *v)
{
    if (v->fence) {
        wait_sync(v->dpy, v->fence, EGL_SYNC_FLUSH_COMMANDS_BIT_KHR, 100000000);
        destroy_sync(v->dpy, v->fence);
        v->fence = NULL;
    }
    forget(v, &v->shown);
}

static int take_new(struct wv *v)
{
    struct frame f = v->synced;
    v->synced = (struct frame){0};
    if (f.dmabuf) {
        struct import *im = find_import(v, f.buffer_id);
        if (!im || im->failed || (!im->img && import_now(v->dpy, im) != 0)) {
            send_frame_msg(v, f.gen, im ? NEPANTLA_REFUSED : NEPANTLA_PRESENTED, f.frame_id, f.buffer_id);
            forget(v, &f);
            return 0;
        }
    }
    retire_shown(v);
    v->shown = f;
    v->uploaded = 0;
    return 1;
}

static void upload(struct wv *v, const struct frame *f)
{
    glBindTexture(GL_TEXTURE_2D, v->shm_tex);
    if (v->shm_w != f->m.width || v->shm_h != f->m.height) {
        glTexImage2D(GL_TEXTURE_2D, 0, GL_BGRA_EXT, f->m.width, f->m.height, 0, GL_BGRA_EXT, GL_UNSIGNED_BYTE, NULL);
        v->shm_w = f->m.width, v->shm_h = f->m.height;
    }
    glPixelStorei(GL_UNPACK_ALIGNMENT, 4);
    glPixelStorei(GL_UNPACK_ROW_LENGTH, f->m.stride / 4);
    glTexSubImage2D(GL_TEXTURE_2D, 0, 0, 0, f->m.width, f->m.height, GL_BGRA_EXT, GL_UNSIGNED_BYTE, f->map + f->m.offset);
    glPixelStorei(GL_UNPACK_ROW_LENGTH, 0);
    glBindTexture(GL_TEXTURE_2D, 0);
    v->uploaded = 1;
}

// What is not transparency in a picture without it can be anything.
static int is_opaque(struct wv *v, const struct frame *f)
{
    return !atomic_load(&v->clear) || (!f->dmabuf && f->m.format != 0);
}

static void device_matrix(const struct AwDrawFn_DrawGLParams *p, float *n)
{
    const float *m = p->transform;
    float sx = 2.0f / (float)p->width, sy = -2.0f / (float)p->height;
    for (int c = 0; c < 4; c++) {
        n[c * 4 + 0] = sx * m[c * 4 + 0] - m[c * 4 + 3];
        n[c * 4 + 1] = sy * m[c * 4 + 1] + m[c * 4 + 3];
        n[c * 4 + 2] = 0.0f;
        n[c * 4 + 3] = m[c * 4 + 3];
    }
}

static void on_sync(int functor, void *data, struct AwDrawFn_OnSyncParams *params)
{
    (void)functor, (void)params;
    struct wv *v = data;
    atomic_store(&v->inval, 0);
    pthread_mutex_lock(&v->mu);
    int32_t top = v->pending.valid ? part_of(v, v->pending.m.height) : -1;
    if (top >= 0) {
        if (v->synced.valid) forget(v, &v->synced);
        v->synced = v->pending;
        v->synced.top = top;
        v->pending.valid = 0;
        v->pending.map = NULL;
    }
    for (int i = 0; i < PARTS && !v->pending.valid && !v->synced.valid && v->shown.valid; i++)
        if (v->parts[i].height == v->shown.m.height && v->parts[i].y >= 0) v->shown.top = v->parts[i].y;
    pthread_mutex_unlock(&v->mu);
}

static void draw_gl(int functor, void *data, struct AwDrawFn_DrawGLParams *p)
{
    (void)functor;
    struct wv *v = data;
    if (p->width <= 0 || p->height <= 0 || !gl_setup(v)) return;
    pthread_mutex_lock(&v->mu);
    process_queues(v);
    empty_trash(v);
    int fresh = v->synced.valid && take_new(v) && !v->shown.told;
    if (fresh) v->shown.told = 1;
    struct frame f = v->shown;
    struct import *im = f.valid && f.dmabuf ? find_import(v, f.buffer_id) : NULL;
    if (f.dmabuf && (!im || im->failed || (!im->img && import_now(v->dpy, im) != 0))) f.valid = 0;
    GLuint tex = im ? im->tex : v->shm_tex;
    pthread_mutex_unlock(&v->mu);
    if (!f.valid) return;
    if (!f.dmabuf && !v->uploaded) upload(v, &f);
    float m[16];
    device_matrix(p, m);
    GLfloat top = (GLfloat)f.top, right = (GLfloat)f.m.width, low = top + (GLfloat)f.m.height;
    const GLfloat quad[16] = {0, top, 0, 0, right, top, 1, 0, 0, low, 0, 1, right, low, 1, 1};
    int opaque = is_opaque(v, &f);
    glViewport(0, 0, p->width, p->height);
    if (opaque) {
        glDisable(GL_BLEND);
    } else {
        glEnable(GL_BLEND);
        glBlendEquation(GL_FUNC_ADD);
        glBlendFunc(GL_ONE, GL_ONE_MINUS_SRC_ALPHA);
    }
    paint(f.dmabuf ? &v->oes : &v->flat, f.dmabuf ? GL_TEXTURE_EXTERNAL_OES : GL_TEXTURE_2D, tex, m, quad, opaque);
    if (f.dmabuf) {
        if (v->fence) destroy_sync(v->dpy, v->fence);
        v->fence = create_sync(v->dpy, EGL_SYNC_FENCE_KHR, NULL);
        if (v->fence == EGL_NO_SYNC_KHR) v->fence = NULL;
    }
    if (fresh) send_frame_msg(v, f.gen, NEPANTLA_PRESENTED, f.frame_id, 0);
}

static void on_context_destroyed(int functor, void *data)
{
    (void)functor;
    struct wv *v = data;
    LOG("hwui context destroyed");
    if (v->gl_ok <= 0) {
        v->gl_ok = 0;
        return;
    }
    if (v->fence) {
        destroy_sync(v->dpy, v->fence);
        v->fence = NULL;
    }
    pthread_mutex_lock(&v->mu);
    empty_trash(v);
    for (int i = 0; i < MAXB; i++) {
        struct import *im = &v->imports[i];
        if (im->img) destroy_image(v->dpy, im->img);
        if (im->tex) glDeleteTextures(1, &im->tex);
        im->img = NULL, im->tex = 0, im->failed = 0;
    }
    pthread_mutex_unlock(&v->mu);
    glDeleteTextures(1, &v->shm_tex);
    glDeleteProgram(v->oes.id);
    glDeleteProgram(v->flat.id);
    v->shm_tex = v->oes.id = v->flat.id = 0;
    v->uploaded = v->gl_ok = 0;
}

static void on_destroyed(int functor, void *data)
{
    (void)functor;
    struct wv *v = data;
    pthread_mutex_lock(&v->mu);
    forget(v, &v->shown);
    forget(v, &v->synced);
    pthread_mutex_unlock(&v->mu);
    wv_unref(v);
}

static void remove_overlays(int functor, void *data, void (*merge)(void *))
{
    (void)functor, (void)data, (void)merge;
}

static struct AwDrawFnFunctorCallbacks callbacks = {
    .on_sync = on_sync,
    .on_context_destroyed = on_context_destroyed,
    .on_destroyed = on_destroyed,
    .draw_gl = draw_gl,
    .remove_overlays = remove_overlays,
};

static struct frame *newest(struct wv *v)
{
    if (v->pending.valid && part_of(v, v->pending.m.height) >= 0 && (!v->pending.dmabuf || find_import(v, v->pending.buffer_id)))
        return &v->pending;
    if (v->synced.valid && (!v->synced.dmabuf || find_import(v, v->synced.buffer_id))) return &v->synced;
    return v->shown.valid && (!v->shown.dmabuf || find_import(v, v->shown.buffer_id)) ? &v->shown : NULL;
}

// From the order of the page's side, B G R A, to the one of an Android bitmap, R G B A.
static void turn(uint8_t *to, const uint8_t *from, size_t n, int opaque)
{
    uint32_t full = opaque ? 0xff000000u : 0;
    for (size_t i = 0; i < n; i++) {
        uint32_t p;
        memcpy(&p, from + 4 * i, sizeof p);
        p = (p & 0xff00ff00u) | (p >> 16 & 0xffu) | (p & 0xffu) << 16 | full;
        memcpy(to + 4 * i, &p, sizeof p);
    }
}

static int read_memory(const struct frame *f, uint8_t *to, int opaque)
{
    size_t width = (size_t)f->m.width;
    for (size_t y = 0; y < (size_t)f->m.height; y++)
        turn(to + y * width * 4, f->map + f->m.offset + y * (size_t)f->m.stride, width, opaque);
    return 1;
}

static int reader_start(void)
{
    static const EGLint want[] = {EGL_SURFACE_TYPE, EGL_PBUFFER_BIT, EGL_RENDERABLE_TYPE, EGL_OPENGL_ES3_BIT, EGL_RED_SIZE, 8,
                                  EGL_GREEN_SIZE, 8, EGL_BLUE_SIZE, 8, EGL_ALPHA_SIZE, 8, EGL_NONE};
    static const EGLint size[] = {EGL_WIDTH, 1, EGL_HEIGHT, 1, EGL_NONE}, version[] = {EGL_CONTEXT_CLIENT_VERSION, 3, EGL_NONE};
    EGLConfig config;
    EGLint n = 0;
    reader.dpy = eglGetDisplay(EGL_DEFAULT_DISPLAY);
    if (!eglInitialize(reader.dpy, NULL, NULL) || !procs_ok() || !eglChooseConfig(reader.dpy, want, &config, 1, &n) || n < 1) return -1;
    reader.surface = eglCreatePbufferSurface(reader.dpy, config, size);
    reader.context = eglCreateContext(reader.dpy, config, EGL_NO_CONTEXT, version);
    return reader.surface != EGL_NO_SURFACE && reader.context != EGL_NO_CONTEXT ? 1 : -1;
}

static int read_texture(GLuint tex, int32_t width, int32_t height, uint8_t *to, int opaque)
{
    static const GLfloat same[16] = {1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1};
    static const GLfloat quad[16] = {-1, -1, 0, 0, 1, -1, 1, 0, -1, 1, 0, 1, 1, 1, 1, 1};
    GLuint frame, store;
    int ok = 0;
    glGenFramebuffers(1, &frame);
    glGenRenderbuffers(1, &store);
    glBindFramebuffer(GL_FRAMEBUFFER, frame);
    glBindRenderbuffer(GL_RENDERBUFFER, store);
    glRenderbufferStorage(GL_RENDERBUFFER, GL_RGBA8, width, height);
    glFramebufferRenderbuffer(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_RENDERBUFFER, store);
    if (glCheckFramebufferStatus(GL_FRAMEBUFFER) == GL_FRAMEBUFFER_COMPLETE) {
        glViewport(0, 0, width, height);
        paint(&reader.oes, GL_TEXTURE_EXTERNAL_OES, tex, same, quad, opaque);
        glReadPixels(0, 0, width, height, GL_RGBA, GL_UNSIGNED_BYTE, to);
        ok = glGetError() == GL_NO_ERROR;
    }
    glBindFramebuffer(GL_FRAMEBUFFER, 0);
    glDeleteFramebuffers(1, &frame);
    glDeleteRenderbuffers(1, &store);
    return ok;
}

// Reads a buffer of the graphics card in the thread that asks, with a context apart from the one of Android's drawing.
// Below zero: a layout Android cannot read.
static int read_card(const struct import *im, uint8_t *to, int opaque)
{
    EGLDisplay dpy = eglGetCurrentDisplay();
    EGLSurface draw = eglGetCurrentSurface(EGL_DRAW), read = eglGetCurrentSurface(EGL_READ);
    EGLContext context = eglGetCurrentContext();
    int ok = 0;
    pthread_mutex_lock(&reader.mu);
    if (!reader.state && (reader.state = reader_start()) < 0) LOG("no graphics context to read pictures with: egl error 0x%x", eglGetError());
    if (reader.state > 0 && eglMakeCurrent(reader.dpy, reader.surface, reader.surface, reader.context)) {
        if (!reader.oes.id) reader.oes = program(CARD);
        struct import own = {.id = im->id, .nfd = im->nfd, .meta = im->meta};
        memcpy(own.fds, im->fds, sizeof own.fds);
        if (import_now(reader.dpy, &own) == 0) {
            ok = read_texture(own.tex, own.meta.width, own.meta.height, to, opaque);
            glDeleteTextures(1, &own.tex);
            destroy_image(reader.dpy, own.img);
        } else {
            ok = -1;
        }
        if (context != EGL_NO_CONTEXT)
            eglMakeCurrent(dpy, draw, read, context);
        else
            eglMakeCurrent(reader.dpy, EGL_NO_SURFACE, EGL_NO_SURFACE, EGL_NO_CONTEXT);
    }
    pthread_mutex_unlock(&reader.mu);
    return ok;
}

// The memory of a bitmap with this size, to be given back with AndroidBitmap_unlockPixels, or NULL.
static uint8_t *open_bitmap(JNIEnv *env, jobject bitmap, int32_t width, int32_t height)
{
    AndroidBitmapInfo info;
    void *p = NULL;
    if (!bitmap || AndroidBitmap_getInfo(env, bitmap, &info) != ANDROID_BITMAP_RESULT_SUCCESS ||
        info.format != ANDROID_BITMAP_FORMAT_RGBA_8888 || info.width != (uint32_t)width || info.height != (uint32_t)height ||
        info.stride != info.width * 4 || AndroidBitmap_lockPixels(env, bitmap, &p) != ANDROID_BITMAP_RESULT_SUCCESS)
        return NULL;
    return p;
}

JNIEXPORT jint JNI_OnLoad(JavaVM *vm, void *reserved)
{
    (void)reserved;
    JNIEnv *env;
    jvm = vm;
    if ((*vm)->GetEnv(vm, (void **)&env, JNI_VERSION_1_6) != JNI_OK) return JNI_ERR;
    jclass c = (*env)->FindClass(env, "android/view/View");
    if (!c) return JNI_ERR;
    invalidate_mid = (*env)->GetMethodID(env, c, "postInvalidateOnAnimation", "()V");
    (*env)->DeleteLocalRef(env, c);
    return invalidate_mid ? JNI_VERSION_1_6 : JNI_ERR;
}

JNIEXPORT jint JNICALL Java_io_github_blacksignum_nepantla_Native_init(JNIEnv *env, jclass cls, jlong t)
{
    (void)env, (void)cls;
    table = (const struct AwDrawFnFunctionTable *)(intptr_t)t;
    if (!table || table->version < AW_DRAW_FN_VERSION || !table->create_functor_v3 || !table->query_render_mode) {
        LOG("draw functor table missing or older than version %d", AW_DRAW_FN_VERSION);
        table = NULL;
        return -1;
    }
    render_mode = table->query_render_mode();
    LOG("draw functor table version %d, render mode %d", table->version, render_mode);
    return render_mode;
}

JNIEXPORT void JNICALL Java_io_github_blacksignum_nepantla_Native_profile(JNIEnv *env, jclass cls, jbyteArray bytes)
{
    (void)cls;
    if ((*env)->GetArrayLength(env, bytes) == sizeof hello) (*env)->GetByteArrayRegion(env, bytes, 0, sizeof hello, (jbyte *)&hello);
}

JNIEXPORT jlong JNICALL Java_io_github_blacksignum_nepantla_Native_create(JNIEnv *env, jclass cls, jobject view,
                                                                               jobject listener)
{
    (void)cls;
    if (!table || render_mode != AW_DRAW_FN_RENDER_MODE_OPENGL_ES) return 0;
    struct wv *v = calloc(1, sizeof *v);
    if (!v) return 0;
    pthread_mutex_init(&v->mu, NULL);
    pthread_mutex_init(&v->send_mu, NULL);
    v->sock = -1;
    v->period_ns = 16666667;
    v->density = 1000;
    v->view = (*env)->NewWeakGlobalRef(env, view);
    if (listener) {
        jclass lc = (*env)->GetObjectClass(env, listener);
        v->on_event = lc ? (*env)->GetMethodID(env, lc, "onEvent", "(III[B)V") : NULL;
        if ((*env)->ExceptionCheck(env)) (*env)->ExceptionClear(env);
        v->on_peer = lc ? (*env)->GetMethodID(env, lc, "onPeer", "(II)V") : NULL;
        if ((*env)->ExceptionCheck(env)) (*env)->ExceptionClear(env);
        if (lc) (*env)->DeleteLocalRef(env, lc);
        if (v->on_event) v->listener = (*env)->NewWeakGlobalRef(env, listener);
    }
    if (!v->listener) LOG("no page events: onEvent missing");
    atomic_store(&v->refs, 1);
    v->functor = table->create_functor_v3(v, AW_DRAW_FN_VERSION, &callbacks);
    if (v->functor <= 0) {
        LOG("create_functor_v3 failed: %d", v->functor);
        v->functor = 0;
        wv_unref(v);
        return 0;
    }
    atomic_store(&v->refs, 4);
    pthread_t t;
    if (pthread_create(&t, NULL, receiver, v) == 0)
        pthread_detach(t);
    else
        wv_unref(v);
    if (pthread_create(&t, NULL, vsync_thread, v) == 0)
        pthread_detach(t);
    else
        wv_unref(v);
    LOG("view created, functor %d", v->functor);
    return (jlong)(intptr_t)v;
}

JNIEXPORT jint JNICALL Java_io_github_blacksignum_nepantla_Native_functor(JNIEnv *env, jclass cls, jlong h)
{
    (void)env, (void)cls;
    return h ? ((struct wv *)(intptr_t)h)->functor : 0;
}

JNIEXPORT void JNICALL Java_io_github_blacksignum_nepantla_Native_target(JNIEnv *env, jclass cls, jlong h, jobject view)
{
    (void)cls;
    struct wv *v = (struct wv *)(intptr_t)h;
    jweak now = v ? (*env)->NewWeakGlobalRef(env, view) : NULL;
    if (!now) return;
    pthread_mutex_lock(&v->mu);
    jweak old = v->view;
    v->view = now;
    pthread_mutex_unlock(&v->mu);
    atomic_store(&v->inval, 0);
    (*env)->DeleteWeakGlobalRef(env, old);
}

static void keep_page(struct wv *v, uint8_t *page, size_t len)
{
    pthread_mutex_lock(&v->mu);
    free(v->page);
    v->page = page;
    v->page_len = len;
    if (v->sock >= 0) send_page(v);
    pthread_mutex_unlock(&v->mu);
}

static void forget_others(struct wv *v)
{
    struct nepantla_event_head h = {0};
    pthread_mutex_lock(&v->mu);
    if (v->page) memcpy(&h, v->page, sizeof h);
    if (h.type == NEPANTLA_COMMAND) {
        h.a = 1;
        memcpy(v->page, &h, sizeof h);
    }
    pthread_mutex_unlock(&v->mu);
}

JNIEXPORT void JNICALL Java_io_github_blacksignum_nepantla_Native_load(JNIEnv *env, jclass cls, jlong h,
                                                                             jbyteArray url, jbyteArray html, jbyteArray extra)
{
    (void)cls;
    struct wv *v = (struct wv *)(intptr_t)h;
    if (!v || !url) return;
    jbyteArray parts[3] = {url, html, extra};
    jsize sizes[3];
    size_t len = sizeof(struct nepantla_load_head);
    for (int i = 0; i < 3; i++) len += (size_t)(sizes[i] = parts[i] ? (*env)->GetArrayLength(env, parts[i]) : 0);
    if (len > NEPANTLA_MAX_BIG) {
        LOG("page of %zu bytes is over the %d byte limit", len, NEPANTLA_MAX_BIG);
        return;
    }
    uint8_t *page = malloc(len);
    if (!page) return;
    struct nepantla_load_head head = {.type = NEPANTLA_LOAD, .url_len = (uint32_t)sizes[0], .html_len = (uint32_t)sizes[1],
                                      .extra_len = (uint32_t)sizes[2]};
    memcpy(page, &head, sizeof head);
    uint8_t *at = page + sizeof head;
    for (int i = 0; i < 3; at += sizes[i++])
        if (sizes[i]) (*env)->GetByteArrayRegion(env, parts[i], 0, sizes[i], (jbyte *)at);
    keep_page(v, page, len);
}

JNIEXPORT void JNICALL Java_io_github_blacksignum_nepantla_Native_settings(JNIEnv *env, jclass cls, jlong h,
                                                                                 jint flags, jint fonts, jbyteArray ua,
                                                                                 jbyteArray more)
{
    (void)cls;
    struct wv *v = (struct wv *)(intptr_t)h;
    if (!v) return;
    jsize ul = ua ? (*env)->GetArrayLength(env, ua) : 0, ml = more ? (*env)->GetArrayLength(env, more) : 0;
    if (ul > MAX_UA) ul = 0;
    if (ml > MAX_UA) ml = 0;
    size_t len = sizeof(struct nepantla_settings_head) + (size_t)ul + (size_t)ml;
    uint8_t *msg = malloc(len);
    if (!msg) return;
    struct nepantla_settings_head head = {.type = NEPANTLA_SETTINGS, .flags = (uint32_t)flags, .fonts = (uint32_t)fonts,
                                          .ua_len = (uint32_t)ul};
    memcpy(msg, &head, sizeof head);
    if (ul) (*env)->GetByteArrayRegion(env, ua, 0, ul, (jbyte *)(msg + sizeof head));
    if (ml) (*env)->GetByteArrayRegion(env, more, 0, ml, (jbyte *)(msg + sizeof head + ul));
    pthread_mutex_lock(&v->mu);
    free(v->settings);
    v->settings = msg;
    v->settings_len = len;
    if (v->sock >= 0 && send_bytes(v, msg, len, 0) < 0) LOG("settings not sent");
    pthread_mutex_unlock(&v->mu);
}

JNIEXPORT void JNICALL Java_io_github_blacksignum_nepantla_Native_decide(JNIEnv *env, jclass cls, jlong h, jint id,
                                                                               jboolean allow)
{
    (void)env, (void)cls;
    struct wv *v = (struct wv *)(intptr_t)h;
    if (!v) return;
    struct nepantla_msg m = {.type = NEPANTLA_DECIDE, .buffer_id = (uint32_t)id, .pstate = allow ? 1u : 0u};
    send_msg(v, &m, 0);
}

JNIEXPORT void JNICALL Java_io_github_blacksignum_nepantla_Native_nav(JNIEnv *env, jclass cls, jlong h, jint cmd)
{
    (void)env, (void)cls;
    struct wv *v = (struct wv *)(intptr_t)h;
    if (!v) return;
    struct nepantla_msg m = {.type = NEPANTLA_NAV, .pstate = (uint32_t)cmd};
    send_msg(v, &m, 0);
}

JNIEXPORT void JNICALL Java_io_github_blacksignum_nepantla_Native_resize(JNIEnv *env, jclass cls, jlong h, jint w,
                                                                               jint hh, jint density)
{
    (void)env, (void)cls;
    struct wv *v = (struct wv *)(intptr_t)h;
    if (!v || w <= 0 || hh <= 0) return;
    pthread_mutex_lock(&v->mu);
    v->width = w, v->height = hh, v->density = (uint32_t)density;
    struct nepantla_msg m = {.type = NEPANTLA_RESIZE, .width = w, .height = hh, .pool_size = (uint32_t)density};
    send_msg(v, &m, 0);
    pthread_mutex_unlock(&v->mu);
}

JNIEXPORT void JNICALL Java_io_github_blacksignum_nepantla_Native_part(JNIEnv *env, jclass cls, jlong h, jint height,
                                                                             jint y)
{
    (void)cls;
    struct wv *v = (struct wv *)(intptr_t)h;
    if (!v) return;
    pthread_mutex_lock(&v->mu);
    if (height == 0) memset(v->parts, 0, sizeof v->parts);
    int i = 0;
    while (i < PARTS && v->parts[i].height != height) i++;
    if (i == PARTS) i = v->next_part++ % PARTS;
    v->parts[i].height = height;
    v->parts[i].y = y;
    struct frame *f = &v->pending;
    if (y < 0 && f->valid && f->m.height == height) tell(v, f);
    pthread_mutex_unlock(&v->mu);
    if (y >= 0) invalidate(v, env);
}

JNIEXPORT void JNICALL Java_io_github_blacksignum_nepantla_Native_seeThrough(JNIEnv *env, jclass cls, jlong h)
{
    (void)env, (void)cls;
    struct wv *v = (struct wv *)(intptr_t)h;
    if (v) atomic_store(&v->clear, 1);
}

JNIEXPORT jboolean JNICALL Java_io_github_blacksignum_nepantla_Native_ready(JNIEnv *env, jclass cls, jlong h)
{
    (void)env, (void)cls;
    struct wv *v = (struct wv *)(intptr_t)h;
    if (!v) return JNI_FALSE;
    pthread_mutex_lock(&v->mu);
    process_queues(v);
    int ready = newest(v) != NULL;
    pthread_mutex_unlock(&v->mu);
    return ready ? JNI_TRUE : JNI_FALSE;
}

// size: width, height and place from the top of the newest picture, zeros without one. It is copied to a bitmap of its size.
JNIEXPORT jboolean JNICALL Java_io_github_blacksignum_nepantla_Native_picture(JNIEnv *env, jclass cls, jlong h,
                                                                                    jobject bitmap, jintArray size)
{
    (void)cls;
    struct wv *v = (struct wv *)(intptr_t)h;
    jint is[3] = {0};
    int done = 0;
    if (!v) return JNI_FALSE;
    atomic_store(&v->inval, 0);
    pthread_mutex_lock(&v->mu);
    process_queues(v);
    struct frame *f = newest(v);
    uint8_t *to = f ? open_bitmap(env, bitmap, f->m.width, f->m.height) : NULL;
    if (to) {
        int opaque = is_opaque(v, f);
        done = f->dmabuf ? read_card(find_import(v, f->buffer_id), to, opaque) : read_memory(f, to, opaque);
        AndroidBitmap_unlockPixels(env, bitmap);
    }
    if (done > 0) tell(v, f);
    if (f && (done > 0 || !to)) {
        is[0] = f->m.width, is[1] = f->m.height;
        is[2] = f == &v->pending ? part_of(v, f->m.height) : f->top;
    }
    if (done < 0 && !f->told) { // draw_gl, which refuses it too, may never be called.
        send_frame_msg(v, f->gen, NEPANTLA_REFUSED, f->frame_id, f->buffer_id);
        forget(v, f);
    }
    pthread_mutex_unlock(&v->mu);
    (*env)->SetIntArrayRegion(env, size, 0, 3, is);
    return done > 0 ? JNI_TRUE : JNI_FALSE;
}

static int read_all(int fd, void *to, size_t n)
{
    for (size_t at = 0; at < n;) {
        struct pollfd p = {.fd = fd, .events = POLLIN};
        int ready = poll(&p, 1, STALL_MS);
        ssize_t k = ready > 0 ? read(fd, (uint8_t *)to + at, n - at) : ready;
        if (k < 0 && (errno == EINTR || errno == EAGAIN)) continue;
        if (k <= 0) return 0;
        at += (size_t)k;
    }
    return 1;
}

JNIEXPORT jboolean JNICALL Java_io_github_blacksignum_nepantla_Native_pictureHead(JNIEnv *env, jclass cls, jint fd,
                                                                                        jintArray head)
{
    (void)cls;
    jint is[4];
    if (!read_all(fd, is, sizeof is)) return JNI_FALSE;
    (*env)->SetIntArrayRegion(env, head, 0, 4, is);
    return JNI_TRUE;
}

JNIEXPORT jboolean JNICALL Java_io_github_blacksignum_nepantla_Native_pictureRows(JNIEnv *env, jclass cls, jint fd,
                                                                                        jobject bitmap, jint width, jint height)
{
    (void)cls;
    uint8_t *to = open_bitmap(env, bitmap, width, height);
    if (!to) return JNI_FALSE;
    size_t n = (size_t)width * (size_t)height;
    int done = read_all(fd, to, n * 4);
    if (done) turn(to, to, n, 0);
    AndroidBitmap_unlockPixels(env, bitmap);
    return done ? JNI_TRUE : JNI_FALSE;
}

JNIEXPORT void JNICALL Java_io_github_blacksignum_nepantla_Native_pointer(JNIEnv *env, jclass cls, jlong h, jint x,
                                                                                jint y, jint state)
{
    (void)env, (void)cls;
    struct wv *v = (struct wv *)(intptr_t)h;
    if (!v) return;
    struct nepantla_msg m = {.type = NEPANTLA_POINTER, .px = x, .py = y, .pstate = (uint32_t)state};
    send_msg(v, &m, 0);
}

JNIEXPORT void JNICALL Java_io_github_blacksignum_nepantla_Native_touch(JNIEnv *env, jclass cls, jlong h, jint action,
                                                                              jint finger, jint time, jintArray fingers)
{
    (void)cls;
    struct wv *v = (struct wv *)(intptr_t)h;
    jsize n = fingers ? (*env)->GetArrayLength(env, fingers) : 0;
    if (!v || n % 3 || n > MAX_FINGERS * 3) return;
    struct {
        struct nepantla_touch head;
        jint fingers[MAX_FINGERS * 3];
    } m = {.head = {.type = NEPANTLA_TOUCH, .action = (uint32_t)action, .finger = finger, .time = (uint32_t)time}};
    if (n) (*env)->GetIntArrayRegion(env, fingers, 0, n, m.fingers);
    send_bytes(v, &m, sizeof m.head + (size_t)n * sizeof *m.fingers, 0);
}

JNIEXPORT void JNICALL Java_io_github_blacksignum_nepantla_Native_keymap(JNIEnv *env, jclass cls, jlong h,
                                                                               jbyteArray text)
{
    (void)cls;
    struct wv *v = (struct wv *)(intptr_t)h;
    if (!v || !text) return;
    jsize n = (*env)->GetArrayLength(env, text);
    if (n <= 0 || n > MAX_KEYMAP) {
        LOG("keymap of %d bytes refused", (int)n);
        return;
    }
    size_t len = sizeof(struct nepantla_event_head) + (size_t)n;
    uint8_t *msg = malloc(len);
    if (!msg) return;
    struct nepantla_event_head head = {.type = NEPANTLA_KEYMAP, .kind = 1};
    memcpy(msg, &head, sizeof head);
    (*env)->GetByteArrayRegion(env, text, 0, n, (jbyte *)(msg + sizeof head));
    pthread_mutex_lock(&v->mu);
    free(v->keymap);
    v->keymap = msg;
    v->keymap_len = len;
    if (v->sock >= 0 && send_bytes(v, msg, len, 0) < 0) LOG("keymap not sent");
    pthread_mutex_unlock(&v->mu);
}

JNIEXPORT void JNICALL Java_io_github_blacksignum_nepantla_Native_key(JNIEnv *env, jclass cls, jlong h, jint code,
                                                                            jboolean pressed, jint depressed, jint locked)
{
    (void)env, (void)cls;
    struct wv *v = (struct wv *)(intptr_t)h;
    if (!v) return;
    struct nepantla_msg m = {.type = NEPANTLA_KEY, .buffer_id = (uint32_t)code, .pstate = pressed ? 1u : 0u,
                             .width = depressed, .height = locked};
    send_msg(v, &m, 0);
}

JNIEXPORT void JNICALL Java_io_github_blacksignum_nepantla_Native_focus(JNIEnv *env, jclass cls, jlong h,
                                                                              jboolean focused)
{
    (void)env, (void)cls;
    struct wv *v = (struct wv *)(intptr_t)h;
    if (!v) return;
    pthread_mutex_lock(&v->mu);
    v->focused = focused ? 1 : 0;
    struct nepantla_msg m = {.type = NEPANTLA_FOCUS, .pstate = focused ? 1u : 0u};
    send_msg(v, &m, 0);
    pthread_mutex_unlock(&v->mu);
}

JNIEXPORT void JNICALL Java_io_github_blacksignum_nepantla_Native_clip(JNIEnv *env, jclass cls, jlong h, jint kinds)
{
    (void)env, (void)cls;
    struct wv *v = (struct wv *)(intptr_t)h;
    atomic_store(&clip_kinds, kinds);
    if (v) send_clip(v, kinds);
}

JNIEXPORT void JNICALL Java_io_github_blacksignum_nepantla_Native_scroll(JNIEnv *env, jclass cls, jlong h, jint x,
                                                                               jint y, jint vertical, jint horizontal)
{
    (void)env, (void)cls;
    struct wv *v = (struct wv *)(intptr_t)h;
    if (!v) return;
    struct nepantla_msg m = {.type = NEPANTLA_SCROLL, .px = x, .py = y, .dx = vertical, .dy = horizontal};
    send_msg(v, &m, 0);
}

JNIEXPORT void JNICALL Java_io_github_blacksignum_nepantla_Native_ime(JNIEnv *env, jclass cls, jlong h, jint op,
                                                                            jint a, jint b, jbyteArray text)
{
    (void)cls;
    struct wv *v = (struct wv *)(intptr_t)h;
    if (!v) return;
    jsize n = text ? (*env)->GetArrayLength(env, text) : 0;
    if (n > MAX_TEXT) {
        LOG("input method text of %d bytes refused", (int)n);
        return;
    }
    uint8_t msg[sizeof(struct nepantla_event_head) + MAX_TEXT];
    struct nepantla_event_head head = {.type = NEPANTLA_IME, .kind = (uint32_t)op, .a = (uint32_t)a, .b = (uint32_t)b};
    memcpy(msg, &head, sizeof head);
    if (n) (*env)->GetByteArrayRegion(env, text, 0, n, (jbyte *)(msg + sizeof head));
    send_bytes(v, msg, sizeof head + (size_t)n, 0);
}

JNIEXPORT void JNICALL Java_io_github_blacksignum_nepantla_Native_interfaces(JNIEnv *env, jclass cls, jlong h,
                                                                                   jbyteArray list)
{
    (void)cls;
    struct wv *v = (struct wv *)(intptr_t)h;
    if (!v || !list) return;
    jsize n = (*env)->GetArrayLength(env, list);
    size_t len = sizeof(struct nepantla_event_head) + (size_t)n;
    uint8_t *msg = len <= NEPANTLA_MAX_BIG ? malloc(len) : NULL;
    if (!msg) return;
    struct nepantla_event_head head = {.type = NEPANTLA_JS};
    memcpy(msg, &head, sizeof head);
    (*env)->GetByteArrayRegion(env, list, 0, n, (jbyte *)(msg + sizeof head));
    pthread_mutex_lock(&v->mu);
    free(v->js);
    v->js = msg;
    v->js_len = len;
    if (v->sock >= 0 && send_big(v, msg, len) < 0) LOG("interfaces not sent");
    pthread_mutex_unlock(&v->mu);
}

static struct script *message(JNIEnv *env, struct nepantla_event_head head, jbyteArray bytes)
{
    jsize n = bytes ? (*env)->GetArrayLength(env, bytes) : 0;
    size_t len = sizeof head + (size_t)n;
    struct script *s = len <= NEPANTLA_MAX_BIG ? malloc(sizeof *s + len) : NULL;
    if (!s) return NULL;
    memcpy(s->data, &head, sizeof head);
    if (n) (*env)->GetByteArrayRegion(env, bytes, 0, n, (jbyte *)(s->data + sizeof head));
    s->len = len;
    s->next = NULL;
    return s;
}

static jboolean send_or_wait(struct wv *v, struct script *s, int id, int waits)
{
    int sent = 0;
    pthread_mutex_lock(&v->mu);
    if (v->sock >= 0) {
        sent = send_big(v, s->data, s->len) >= 0;
        if (sent && id) v->last_script = (uint32_t)id;
    } else if (waits && v->n_scripts < MAX_WAITING) {
        struct script **last = &v->scripts;
        while (*last) last = &(*last)->next;
        *last = s;
        v->n_scripts++;
        s = NULL;
        sent = 1;
    }
    pthread_mutex_unlock(&v->mu);
    free(s);
    return sent ? JNI_TRUE : JNI_FALSE;
}

JNIEXPORT jboolean JNICALL Java_io_github_blacksignum_nepantla_Native_evaluate(JNIEnv *env, jclass cls, jlong h,
                                                                                     jint id, jboolean replace,
                                                                                     jbyteArray script)
{
    (void)cls;
    struct wv *v = (struct wv *)(intptr_t)h;
    struct nepantla_event_head head = {.type = NEPANTLA_EVAL, .a = (uint32_t)id, .b = replace ? 1u : 0u};
    struct script *s = v && script ? message(env, head, script) : NULL;
    return s ? send_or_wait(v, s, id, 1) : JNI_FALSE;
}

JNIEXPORT jboolean JNICALL Java_io_github_blacksignum_nepantla_Native_command(JNIEnv *env, jclass cls, jlong h,
                                                                                    jint kind, jint a, jint b,
                                                                                    jbyteArray bytes)
{
    (void)cls;
    struct wv *v = (struct wv *)(intptr_t)h;
    struct nepantla_event_head head = {.type = NEPANTLA_COMMAND, .kind = (uint32_t)kind, .a = (uint32_t)a, .b = (uint32_t)b};
    struct script *s = v ? message(env, head, bytes) : NULL;
    if (!s) return JNI_FALSE;
    if (kind == NEPANTLA_CMD_COMPAT) {
        uint8_t *kept = malloc(s->len);
        size_t len = s->len;
        if (kept) memcpy(kept, s->data, len);
        free(s);
        if (!kept) return JNI_FALSE;
        pthread_mutex_lock(&v->mu);
        free(v->compat);
        v->compat = kept;
        v->compat_len = len;
        int sent = v->sock < 0 || send_big(v, kept, len) >= 0;
        pthread_mutex_unlock(&v->mu);
        return sent ? JNI_TRUE : JNI_FALSE;
    }
    if (kind == NEPANTLA_CMD_PART) {
        pthread_mutex_lock(&v->mu);
        v->part = head;
        v->asks_part = 1;
        pthread_mutex_unlock(&v->mu);
    }
    if (kind == NEPANTLA_CMD_CLEAR_HISTORY) forget_others(v);
    if (kind != NEPANTLA_CMD_RESTORE) return send_or_wait(v, s, 0, kind == NEPANTLA_CMD_ADOPT || kind == NEPANTLA_CMD_DRAWN);
    uint8_t *page = malloc(s->len);
    if (page) {
        memcpy(page, s->data, s->len);
        keep_page(v, page, s->len);
    }
    free(s);
    return page ? JNI_TRUE : JNI_FALSE;
}

JNIEXPORT void JNICALL Java_io_github_blacksignum_nepantla_Native_destroy(JNIEnv *env, jclass cls, jlong h)
{
    (void)env, (void)cls;
    struct wv *v = (struct wv *)(intptr_t)h;
    if (!v) return;
    atomic_store(&v->stop, 1);
    pthread_mutex_lock(&v->send_mu);
    if (v->sock >= 0) shutdown(v->sock, SHUT_RDWR);
    pthread_mutex_unlock(&v->send_mu);
    int functor = v->functor;
    v->functor = 0;
    if (functor > 0) table->release_functor(functor);
    wv_unref(v);
}
