// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

#ifndef NEPANTLA_RTC_H
#define NEPANTLA_RTC_H

#include <errno.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/types.h>
#include <time.h>
#include <unistd.h>

typedef struct _GVariant GVariant;
typedef struct _GUnixFDList GUnixFDList;
typedef struct _JSCContext JSCContext;
typedef struct _JSCException JSCException;
typedef struct _JSCValue JSCValue;
typedef struct _JSCWeakValue JSCWeakValue;
typedef struct _WebKitFrame WebKitFrame;
typedef struct _WebKitScriptWorld WebKitScriptWorld;
typedef struct _WebKitUserMessage WebKitUserMessage;
typedef struct _WebKitWebPage WebKitWebPage;
typedef void (*GCallback)(void);
typedef void (*GDestroyNotify)(void *);
typedef uintptr_t GType;

extern void g_free(void *);
extern void g_object_add_weak_pointer(void *, void **);
extern void *g_object_get_data(void *, const char *);
extern void *g_object_ref(void *);
extern void g_object_remove_weak_pointer(void *, void **);
extern void g_object_set_data_full(void *, const char *, void *, void (*)(void *));
extern void g_object_unref(void *);
extern unsigned long g_signal_connect_data(void *, const char *, GCallback, void *, void *, int);
extern int g_source_remove(unsigned int);
extern unsigned int g_timeout_add(unsigned int, int (*)(void *), void *);
extern unsigned int g_unix_fd_add_full(int, int, int, int (*)(int, int, void *), void *, GDestroyNotify);
extern int g_unix_fd_list_get(GUnixFDList *, int, void *);
extern GVariant *g_variant_new(const char *, ...);
extern void jsc_context_clear_exception(JSCContext *);
extern JSCValue *jsc_context_evaluate(JSCContext *, const char *, ssize_t);
extern JSCException *jsc_context_get_exception(JSCContext *);
extern unsigned int jsc_exception_get_line_number(JSCException *);
extern void *jsc_value_array_buffer_get_data(JSCValue *, size_t *);
extern JSCValue *jsc_value_function_callv(JSCValue *, unsigned int, JSCValue **);
extern JSCContext *jsc_value_get_context(JSCValue *);
extern GType jsc_value_get_type(void);
extern int jsc_value_is_array_buffer(JSCValue *);
extern int jsc_value_is_function(JSCValue *);
extern JSCValue *jsc_value_new_boolean(JSCContext *, int);
extern JSCValue *jsc_value_new_function(JSCContext *, const char *, GCallback, void *, GDestroyNotify, GType,
                                        unsigned int, ...);
extern JSCValue *jsc_value_new_null(JSCContext *);
extern JSCValue *jsc_value_new_typed_array(JSCContext *, int, size_t);
extern void jsc_value_object_define_property_data(JSCValue *, const char *, int, JSCValue *);
extern void *jsc_value_typed_array_get_data(JSCValue *, size_t *);
extern JSCValue *jsc_weak_value_get_value(JSCWeakValue *);
extern JSCWeakValue *jsc_weak_value_new(JSCValue *);
extern JSCContext *webkit_frame_get_js_context_for_script_world(WebKitFrame *, WebKitScriptWorld *);
extern WebKitScriptWorld *webkit_script_world_get_default(void);
extern GUnixFDList *webkit_user_message_get_fd_list(WebKitUserMessage *);
extern const char *webkit_user_message_get_name(WebKitUserMessage *);
extern WebKitUserMessage *webkit_user_message_new(const char *, GVariant *);
extern void webkit_web_page_send_message_to_view(WebKitWebPage *, WebKitUserMessage *, void *, void *, void *);
extern WebKitUserMessage *webkit_web_page_send_message_to_view_finish(WebKitWebPage *, void *, void *);

enum { NEPANTLA_RTC_OPEN = 1, NEPANTLA_RTC_SEND = 2, NEPANTLA_RTC_END = 3, NEPANTLA_RTC_BODY = 5, NEPANTLA_RTC_MEDIA = 6 };
enum { NEPANTLA_RTC_IDLE, NEPANTLA_RTC_ASKING, NEPANTLA_RTC_LIVE, NEPANTLA_RTC_OVER };
enum {
    NEPANTLA_RTC_PACKET = 8 + 61440,
    NEPANTLA_RTC_QUEUE = 64 * 1024 * 1024, // Enforce a hard limit even if the page ignores its 16 MiB threshold.
    NEPANTLA_RTC_TURN_NS = 4 * 1000 * 1000,
    NEPANTLA_RTC_RETRY_MS = 250,
    NEPANTLA_RTC_TRIES = 40,
    NEPANTLA_RTC_PRIORITY = 100, // Match WebKit's run loop priority so page tasks can run during heavy traffic.
    NEPANTLA_RTC_IN = 1 | 8 | 16,
    NEPANTLA_RTC_OUT = 4,
    NEPANTLA_RTC_UINT8 = 5
};
#define NEPANTLA_RTC_INT ((GType)(6 << 2))

#ifdef NEPANTLA_RTC_TEST
static const char *nepantla_rtc_source, *nepantla_rtc_media_source;
#else
static const char nepantla_rtc_source[] = {
#embed "rtc.js" suffix(, 0)
};
static const char nepantla_rtc_media_source[] = {
#embed "rtc-media.js" suffix(, 0)
};
#endif

// Only the code outside the two markers runs in every document. Replace the deferred body with null and let
// native(5) evaluate it on first use.
static const char nepantla_rtc_mark[] = "//<body>", nepantla_rtc_end_mark[] = "//</body>";
static const char *nepantla_rtc_outside;
static char *nepantla_rtc_body;

struct nepantla_rtc_packet {
    struct nepantla_rtc_packet *next;
    size_t size;
    unsigned char bytes[];
};

// The native function, its frame and any pending worker request hold references.
struct nepantla_rtc_document {
    int references, state, tries, fd;
    unsigned int reads, writes, retry;
    WebKitWebPage *page;
    JSCWeakValue *native, *give;
    struct nepantla_rtc_packet *first, **last;
    size_t queued;
    int within; // the last packet taken has more of its message to come
};

static void nepantla_rtc_ask(struct nepantla_rtc_document *);

static void nepantla_rtc_close(struct nepantla_rtc_document *d, int state)
{
    if (d->state != NEPANTLA_RTC_OVER) d->state = state;
    unsigned int *const sources[] = {&d->reads, &d->writes, &d->retry};
    for (size_t i = 0; i < sizeof sources / sizeof *sources; i++) {
        unsigned int source = *sources[i];
        *sources[i] = 0;
        if (source) g_source_remove(source);
    }
    if (d->fd >= 0) close(d->fd);
    d->fd = -1;
    if (d->give) g_object_unref(d->give);
    d->give = NULL;
    for (struct nepantla_rtc_packet *p; (p = d->first); free(p)) d->first = p->next;
    d->last = &d->first;
    d->queued = 0;
    d->within = 0;
}

static void nepantla_rtc_unref(struct nepantla_rtc_document *d)
{
    if (--d->references) return;
    nepantla_rtc_close(d, NEPANTLA_RTC_OVER);
    if (d->native) g_object_unref(d->native);
    if (d->page) g_object_remove_weak_pointer(d->page, (void **)&d->page);
    free(d);
}

// Release the document when the frame navigates, the frame is destroyed or the native function is collected.
static void nepantla_rtc_gone(void *data)
{
    nepantla_rtc_close(data, NEPANTLA_RTC_OVER);
    nepantla_rtc_unref(data);
}

static void nepantla_rtc_report(JSCContext *context)
{
    JSCException *e = jsc_context_get_exception(context);
    if (!e) return;
    printf("nepantla-extension: rtc: error at line %u\n", jsc_exception_get_line_number(e));
    fflush(stdout);
    jsc_context_clear_exception(context);
}

static void nepantla_rtc_give(JSCValue *give, const unsigned char *bytes, size_t n)
{
    JSCContext *context = g_object_ref(jsc_value_get_context(give));
    JSCValue *value = bytes ? jsc_value_new_typed_array(context, NEPANTLA_RTC_UINT8, n) : jsc_value_new_null(context);
    size_t size = 0;
    void *room = bytes && value ? jsc_value_typed_array_get_data(value, &size) : NULL;
    if (room && size == n) memcpy(room, bytes, n);
    if (value && (!bytes || room)) {
        JSCValue *r = jsc_value_function_callv(give, 1, &value);
        if (r) g_object_unref(r);
    }
    nepantla_rtc_report(context);
    if (value) g_object_unref(value);
    g_object_unref(context);
}

// If the channel closes while the document is active, the page can request another channel.
static void nepantla_rtc_lost(struct nepantla_rtc_document *d)
{
    JSCValue *give = d->give ? jsc_weak_value_get_value(d->give) : NULL;
    nepantla_rtc_close(d, NEPANTLA_RTC_IDLE);
    if (!give) return;
    nepantla_rtc_give(give, NULL, 0);
    g_object_unref(give);
}

static uint64_t nepantla_rtc_now(void)
{
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return (uint64_t)t.tv_sec * 1000000000 + (uint64_t)t.tv_nsec;
}

static int nepantla_rtc_readable(int fd, int condition, void *data)
{
    (void)condition;
    static unsigned char bytes[NEPANTLA_RTC_PACKET];
    struct nepantla_rtc_document *d = data;
    JSCValue *give = d->give ? jsc_weak_value_get_value(d->give) : NULL;
    int over = !give;
    d->references++;
    for (uint64_t began = nepantla_rtc_now(); !over && d->fd == fd && nepantla_rtc_now() - began < NEPANTLA_RTC_TURN_NS;) {
        ssize_t n = recv(fd, bytes, sizeof bytes, MSG_DONTWAIT);
        if (n < 0 && (errno == EINTR || errno == ECONNRESET)) continue; // A reset can precede the last buffered data.
        if (n < 0 && errno == EAGAIN) break;
        if (n <= 0) over = 1;
        else nepantla_rtc_give(give, bytes, (size_t)n);
    }
    int going = d->fd == fd && !over;
    if (d->fd == fd && over) {
        d->reads = 0;
        nepantla_rtc_lost(d);
    }
    if (give) g_object_unref(give);
    nepantla_rtc_unref(d);
    return going;
}

static int nepantla_rtc_send(int fd, const void *bytes, size_t n)
{
    ssize_t k;
    do k = send(fd, bytes, n, MSG_NOSIGNAL | MSG_DONTWAIT);
    while (k < 0 && errno == EINTR);
    return k >= 0 ? 1 : errno == EAGAIN || errno == ENOBUFS ? 0 : -1;
}

static int nepantla_rtc_writable(int fd, int condition, void *data)
{
    (void)condition;
    struct nepantla_rtc_document *d = data;
    for (struct nepantla_rtc_packet *p; (p = d->first); free(p)) {
        int sent = nepantla_rtc_send(fd, p->bytes, p->size);
        if (sent == 0) return 1;
        if (sent < 0) break; // Let the reader drain queued bytes before EOF.
        d->first = p->next;
        d->queued -= p->size;
    }
    if (!d->first) d->last = &d->first;
    d->writes = 0;
    return 0;
}

static int nepantla_rtc_put(struct nepantla_rtc_document *d, JSCValue *buffer, int length)
{
    size_t size = 0;
    void *bytes = buffer && jsc_value_is_array_buffer(buffer) ? jsc_value_array_buffer_get_data(buffer, &size) : NULL;
    if (!bytes || length < 8 || (size_t)length > size || length > NEPANTLA_RTC_PACKET) return 0;
    if (d->state != NEPANTLA_RTC_ASKING && d->state != NEPANTLA_RTC_LIVE) return 0;
    size_t n = (size_t)length;
    if (d->fd >= 0 && !d->first) {
        int sent = nepantla_rtc_send(d->fd, bytes, n);
        if (sent > 0) d->within = ((unsigned char *)bytes)[1] & 1;
        if (sent) return sent > 0;
    }
    // Reject whole messages when the queue fills. Dropping a fragment would merge the remaining data with the next
    // message.
    struct nepantla_rtc_packet *p = d->within || d->queued + n <= NEPANTLA_RTC_QUEUE ? malloc(sizeof *p + n) : NULL;
    if (!p) return 0;
    d->within = ((unsigned char *)bytes)[1] & 1;
    p->next = NULL;
    p->size = n;
    memcpy(p->bytes, bytes, n);
    *d->last = p;
    d->last = &p->next;
    d->queued += n;
    if (d->fd >= 0 && !d->writes) d->writes = g_unix_fd_add_full(NEPANTLA_RTC_PRIORITY, d->fd, NEPANTLA_RTC_OUT, nepantla_rtc_writable, d, NULL);
    return 1;
}

static int nepantla_rtc_again(void *data)
{
    struct nepantla_rtc_document *d = data;
    d->retry = 0;
    nepantla_rtc_ask(d);
    return 0;
}

static void nepantla_rtc_answered(WebKitWebPage *page, void *result, void *data)
{
    struct nepantla_rtc_document *d = data;
    WebKitUserMessage *m = webkit_web_page_send_message_to_view_finish(page, result, NULL);
    const char *name = m ? webkit_user_message_get_name(m) : NULL;
    GUnixFDList *list = m ? webkit_user_message_get_fd_list(m) : NULL;
    int ours = name && strcmp(name, "nepantla-rtc") == 0, fd = ours && list ? g_unix_fd_list_get(list, 0, NULL) : -1;
    if (m) g_object_unref(m);
    if (d->state != NEPANTLA_RTC_ASKING) {
        if (fd >= 0) close(fd);
    } else if (fd >= 0) {
        d->state = NEPANTLA_RTC_LIVE;
        d->fd = fd;
        d->reads = g_unix_fd_add_full(NEPANTLA_RTC_PRIORITY, fd, NEPANTLA_RTC_IN, nepantla_rtc_readable, d, NULL);
        if (d->first) d->writes = g_unix_fd_add_full(NEPANTLA_RTC_PRIORITY, fd, NEPANTLA_RTC_OUT, nepantla_rtc_writable, d, NULL);
    } else if (!ours && ++d->tries < NEPANTLA_RTC_TRIES) {
        d->retry = g_timeout_add(NEPANTLA_RTC_RETRY_MS, nepantla_rtc_again, d);
    } else {
        nepantla_rtc_lost(d);
    }
    nepantla_rtc_unref(d);
}

// Retry until the app adopts the new window and assigns it a view.
static void nepantla_rtc_ask(struct nepantla_rtc_document *d)
{
    if (!d->page) {
        nepantla_rtc_lost(d);
        return;
    }
    d->references++;
    webkit_web_page_send_message_to_view(d->page, webkit_user_message_new("nepantla-rtc", g_variant_new("(u)", 1)), NULL,
                                         (void *)nepantla_rtc_answered, d);
}

static JSCValue *nepantla_rtc_rest(JSCContext *context, const char *text)
{
    JSCValue *body = text ? jsc_context_evaluate(context, text, -1) : NULL;
    if (!jsc_context_get_exception(context)) return body;
    nepantla_rtc_report(context);
    if (body) g_object_unref(body);
    return NULL;
}

static JSCValue *nepantla_rtc_native(int op, JSCValue *value, int length, void *data)
{
    struct nepantla_rtc_document *d = data;
    JSCContext *context = jsc_value_get_context(value);
    int good = 0;
    if (op == NEPANTLA_RTC_BODY) return nepantla_rtc_rest(context, nepantla_rtc_body);
    if (op == NEPANTLA_RTC_MEDIA) return nepantla_rtc_rest(context, nepantla_rtc_media_source);
    if (op == NEPANTLA_RTC_OPEN && d->state == NEPANTLA_RTC_IDLE && jsc_value_is_function(value)) {
        JSCValue *native = jsc_weak_value_get_value(d->native);
        if (native) {
            jsc_value_object_define_property_data(native, "give", 1 | 4, value); // as long-lived as the document
            g_object_unref(native);
            d->give = jsc_weak_value_new(value);
            d->state = NEPANTLA_RTC_ASKING;
            d->tries = 0;
            nepantla_rtc_ask(d);
            good = 1;
        }
    } else if (op == NEPANTLA_RTC_SEND) {
        good = nepantla_rtc_put(d, value, length);
    } else if (op == NEPANTLA_RTC_END) {
        nepantla_rtc_close(d, NEPANTLA_RTC_IDLE); // a frame's first, empty document ends so and leaves its window to the next
        good = 1;
    }
    return jsc_value_new_boolean(context, good);
}

static void nepantla_rtc_cleared(WebKitScriptWorld *world, WebKitWebPage *page, WebKitFrame *frame, void *data)
{
    (void)data;
    static const char key[] = "nepantla-rtc";
    JSCContext *context = webkit_frame_get_js_context_for_script_world(frame, world);
    if (!context) return;
    struct nepantla_rtc_document *d = g_object_get_data(frame, key);
    JSCValue *native = d ? jsc_weak_value_get_value(d->native) : NULL;
    int same = native && jsc_value_get_context(native) == context; // the first document of a frame leaves its window
    if (native) g_object_unref(native);
    d = same ? NULL : calloc(1, sizeof *d);
    if (!d) {
        g_object_unref(context);
        return;
    }
    d->references = 2;
    d->fd = -1;
    d->last = &d->first;
    d->page = page;
    g_object_add_weak_pointer(page, (void **)&d->page);
    native = jsc_value_new_function(context, NULL, (GCallback)nepantla_rtc_native, d, nepantla_rtc_gone, jsc_value_get_type(), 3,
                                    NEPANTLA_RTC_INT, jsc_value_get_type(), NEPANTLA_RTC_INT);
    d->native = jsc_weak_value_new(native);
    g_object_set_data_full(frame, key, d, nepantla_rtc_gone);
    JSCValue *function = jsc_context_evaluate(context, nepantla_rtc_outside, -1);
    if (function && jsc_value_is_function(function)) {
        JSCValue *r = jsc_value_function_callv(function, 1, &native);
        if (r) g_object_unref(r);
    }
    nepantla_rtc_report(context);
    if (function) g_object_unref(function);
    g_object_unref(native);
    g_object_unref(context);
}

static void nepantla_rtc_split(void)
{
    const char *all = nepantla_rtc_outside = nepantla_rtc_source;
    const char *from = strstr(all, nepantla_rtc_mark), *to = from ? strstr(from, nepantla_rtc_end_mark) : NULL;
    if (!to) return;
    from += sizeof nepantla_rtc_mark - 1;
    size_t before = (size_t)(from - all), inside = (size_t)(to - from), n = before + sizeof "\nnull\n" + strlen(to);
    char *outside = malloc(n), *body = malloc(inside + 1);
    if (!outside || !body) {
        free(outside);
        free(body);
        return;
    }
    snprintf(outside, n, "%.*s\nnull\n%s", (int)before, all, to);
    memcpy(body, from, inside);
    body[inside] = 0;
    nepantla_rtc_outside = outside;
    nepantla_rtc_body = body;
}

static void nepantla_rtc_start(void)
{
    nepantla_rtc_split();
    g_signal_connect_data(webkit_script_world_get_default(), "window-object-cleared", (GCallback)nepantla_rtc_cleared, NULL, NULL, 0);
}

#endif
