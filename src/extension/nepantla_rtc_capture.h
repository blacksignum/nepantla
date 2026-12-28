// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

#ifndef NEPANTLA_RTC_CAPTURE_H
#define NEPANTLA_RTC_CAPTURE_H

#include <arpa/inet.h>
#include <errno.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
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
extern int g_unix_fd_list_append(GUnixFDList *, int, void *);
extern GUnixFDList *g_unix_fd_list_new(void);
extern GVariant *g_variant_new(const char *, ...);
extern void jsc_context_clear_exception(JSCContext *);
extern JSCValue *jsc_context_evaluate(JSCContext *, const char *, ssize_t);
extern JSCException *jsc_context_get_exception(JSCContext *);
extern unsigned int jsc_exception_get_line_number(JSCException *);
extern JSCValue *jsc_value_function_callv(JSCValue *, unsigned int, JSCValue **);
extern JSCContext *jsc_value_get_context(JSCValue *);
extern GType jsc_value_get_type(void);
extern int jsc_value_is_function(JSCValue *);
extern int jsc_value_is_string(JSCValue *);
extern JSCValue *jsc_value_new_boolean(JSCContext *, int);
extern JSCValue *jsc_value_new_function(JSCContext *, const char *, GCallback, void *, GDestroyNotify, GType,
                                        unsigned int, ...);
extern JSCValue *jsc_value_new_null(JSCContext *);
extern JSCValue *jsc_value_new_number(JSCContext *, double);
extern JSCValue *jsc_value_new_string(JSCContext *, const char *);
extern void jsc_value_object_define_property_data(JSCValue *, const char *, int, JSCValue *);
extern char *jsc_value_to_string(JSCValue *);
extern JSCValue *jsc_weak_value_get_value(JSCWeakValue *);
extern JSCWeakValue *jsc_weak_value_new(JSCValue *);
extern JSCContext *webkit_frame_get_js_context_for_script_world(WebKitFrame *, WebKitScriptWorld *);
extern const char *webkit_frame_get_uri(WebKitFrame *);
extern WebKitScriptWorld *webkit_script_world_get_default(void);
extern const char *webkit_user_message_get_name(WebKitUserMessage *);
extern WebKitUserMessage *webkit_user_message_new_with_fd_list(const char *, GVariant *, GUnixFDList *);
extern void webkit_web_page_send_message_to_view(WebKitWebPage *, WebKitUserMessage *, void *, void *, void *);
extern WebKitUserMessage *webkit_web_page_send_message_to_view_finish(WebKitWebPage *, void *, void *);

enum { NEPANTLA_CAPTURE_NONE, NEPANTLA_CAPTURE_NAMES, NEPANTLA_CAPTURE_ALL };
enum { NEPANTLA_CAPTURE_PACKET = 16 * 1024, NEPANTLA_CAPTURE_RETRY_MS = 250, NEPANTLA_CAPTURE_TRIES = 40, NEPANTLA_CAPTURE_PRIORITY = 100 };

static const char nepantla_rtc_capture_source[] = {
#embed "rtc-capture.js" suffix(, 0)
};
static const char nepantla_rtc_capture_pause[] = {
#embed "rtc-pause.js" suffix(, 0)
};
static const char nepantla_rtc_capture_nothing[] =
    "for(const k of['mediaDevices','getUserMedia','webkitGetUserMedia'])delete Navigator.prototype[k];"
    "for(const k of['MediaDevices','MediaDeviceInfo','InputDeviceInfo'])delete globalThis[k];null";

// The native function, its frame and any pending worker request hold references.
static struct nepantla_rtc_capture {
    struct nepantla_rtc_capture *next;
    int references, fd, theirs, tries, level;
    unsigned int reads, retry;
    WebKitWebPage *page;
    JSCWeakValue *native, *give, *quiet;
    JSCValue *held; // the same as quiet: the page may put another play() in place of the one that has it
    char origin[272];
} *nepantla_rtc_captures;

static void nepantla_rtc_capture_ask(struct nepantla_rtc_capture *);

static void nepantla_rtc_capture_close(struct nepantla_rtc_capture *d)
{
    if (d->reads) g_source_remove(d->reads);
    if (d->retry) g_source_remove(d->retry);
    if (d->fd >= 0) close(d->fd);
    if (d->theirs >= 0) close(d->theirs);
    if (d->give) g_object_unref(d->give);
    d->reads = d->retry = 0;
    d->fd = d->theirs = -1;
    d->give = NULL;
}

static void nepantla_rtc_capture_unref(struct nepantla_rtc_capture *d)
{
    if (--d->references) return;
    nepantla_rtc_capture_close(d);
    for (struct nepantla_rtc_capture **p = &nepantla_rtc_captures; *p; p = &(*p)->next) {
        if (*p != d) continue;
        *p = d->next;
        break;
    }
    if (d->quiet) g_object_unref(d->quiet);
    if (d->native) g_object_unref(d->native);
    if (d->page) g_object_remove_weak_pointer(d->page, (void **)&d->page);
    free(d);
}

// Release the document when the frame navigates, the frame is destroyed or the native function is collected.
static void nepantla_rtc_capture_gone(void *data)
{
    struct nepantla_rtc_capture *d = data;
    nepantla_rtc_capture_close(d);
    d->level = NEPANTLA_CAPTURE_NONE;
    nepantla_rtc_capture_unref(d);
}

static void nepantla_rtc_capture_left(void *data) // Release the frame's reference.
{
    struct nepantla_rtc_capture *d = data;
    if (d->held) g_object_unref(d->held);
    d->held = NULL;
    nepantla_rtc_capture_gone(d);
}

static void nepantla_rtc_capture_report(JSCContext *context)
{
    JSCException *e = jsc_context_get_exception(context);
    if (!e) return;
    printf("nepantla-extension: rtc-capture: error at line %u\n", jsc_exception_get_line_number(e));
    fflush(stdout);
    jsc_context_clear_exception(context);
}

static void nepantla_rtc_capture_give(JSCValue *give, const char *text)
{
    JSCContext *context = g_object_ref(jsc_value_get_context(give));
    JSCValue *value = text ? jsc_value_new_string(context, text) : jsc_value_new_null(context);
    JSCValue *r = jsc_value_function_callv(give, 1, &value);
    nepantla_rtc_capture_report(context);
    if (r) g_object_unref(r);
    g_object_unref(value);
    g_object_unref(context);
}

static void nepantla_rtc_capture_lost(struct nepantla_rtc_capture *d)
{
    JSCValue *give = d->give ? jsc_weak_value_get_value(d->give) : NULL;
    nepantla_rtc_capture_close(d);
    if (!give) return;
    nepantla_rtc_capture_give(give, NULL);
    g_object_unref(give);
}

static int nepantla_rtc_capture_readable(int fd, int condition, void *data)
{
    (void)condition;
    static char text[NEPANTLA_CAPTURE_PACKET];
    struct nepantla_rtc_capture *d = data;
    d->references++;
    ssize_t n;
    do n = recv(fd, text, sizeof text - 1, MSG_DONTWAIT);
    while (n < 0 && errno == EINTR);
    int over = n == 0 || (n < 0 && errno != EAGAIN);
    if (n > 0) {
        text[n] = 0;
        JSCValue *give = d->give ? jsc_weak_value_get_value(d->give) : NULL;
        if (give) {
            nepantla_rtc_capture_give(give, text);
            g_object_unref(give);
        }
    }
    int going = d->fd == fd && !over;
    if (d->fd == fd && over) {
        d->reads = 0;
        nepantla_rtc_capture_lost(d);
    }
    nepantla_rtc_capture_unref(d);
    return going;
}

static int nepantla_rtc_capture_again(void *data)
{
    struct nepantla_rtc_capture *d = data;
    d->retry = 0;
    nepantla_rtc_capture_ask(d);
    return 0;
}

static void nepantla_rtc_capture_answered(WebKitWebPage *page, void *result, void *data)
{
    struct nepantla_rtc_capture *d = data;
    WebKitUserMessage *m = webkit_web_page_send_message_to_view_finish(page, result, NULL);
    const char *name = m ? webkit_user_message_get_name(m) : NULL;
    int taken = name && strcmp(name, "nepantla-rtc-ask") == 0, refused = name && strcmp(name, "refused") == 0;
    if (m) g_object_unref(m);
    if (d->theirs >= 0 && taken) {
        close(d->theirs);
        d->theirs = -1;
    } else if (d->theirs >= 0 && !refused && ++d->tries < NEPANTLA_CAPTURE_TRIES) {
        d->retry = g_timeout_add(NEPANTLA_CAPTURE_RETRY_MS, nepantla_rtc_capture_again, d);
    } else if (d->theirs >= 0) {
        nepantla_rtc_capture_lost(d);
    }
    nepantla_rtc_capture_unref(d);
}

// Retry until the app adopts the new window and assigns it a view.
static void nepantla_rtc_capture_ask(struct nepantla_rtc_capture *d)
{
    GUnixFDList *list = g_unix_fd_list_new();
    if (!d->page || g_unix_fd_list_append(list, d->theirs, NULL) < 0) {
        g_object_unref(list);
        nepantla_rtc_capture_lost(d);
        return;
    }
    d->references++;
    WebKitUserMessage *m = webkit_user_message_new_with_fd_list("nepantla-rtc-ask", g_variant_new("(s)", d->origin), list);
    webkit_web_page_send_message_to_view(d->page, m, NULL, (void *)nepantla_rtc_capture_answered, d);
    g_object_unref(list);
}

static int nepantla_rtc_capture_open(struct nepantla_rtc_capture *d, JSCValue *give)
{
    int pair[2];
    JSCValue *native = jsc_weak_value_get_value(d->native);
    if (!native) return 0;
    int made = d->page && d->fd < 0 && socketpair(AF_UNIX, SOCK_SEQPACKET | SOCK_CLOEXEC, 0, pair) == 0;
    if (made) {
        d->fd = pair[0];
        d->theirs = pair[1];
        d->tries = 0;
        jsc_value_object_define_property_data(native, "give", 1 | 4, give); // as long-lived as the document
        d->give = jsc_weak_value_new(give);
        d->reads = g_unix_fd_add_full(NEPANTLA_CAPTURE_PRIORITY, d->fd, 1 | 8 | 16, nepantla_rtc_capture_readable, d, NULL);
        nepantla_rtc_capture_ask(d);
        made = d->fd >= 0;
    }
    g_object_unref(native);
    return made;
}

static JSCValue *nepantla_rtc_capture_native(JSCValue *value, void *data)
{
    struct nepantla_rtc_capture *d = data;
    int good = 0;
    if (d->level == NEPANTLA_CAPTURE_ALL && jsc_value_is_function(value)) {
        good = nepantla_rtc_capture_open(d, value);
    } else if (d->fd >= 0 && jsc_value_is_string(value)) {
        char *text = jsc_value_to_string(value);
        size_t n = strlen(text);
        good = n < 1024 && send(d->fd, text, n, MSG_NOSIGNAL | MSG_DONTWAIT) == (ssize_t)n;
        g_free(text);
    } else if (!jsc_value_is_string(value)) {
        nepantla_rtc_capture_close(d);
        good = 1;
    }
    return jsc_value_new_boolean(jsc_value_get_context(value), good);
}

// Check the URL directly. With mixed content enabled, WebKit can report a plain HTTP page as a secure context.
static int nepantla_rtc_capture_trusts(const char *origin)
{
    if (strncmp(origin, "https://", 8) == 0 || strncmp(origin, "file:", 5) == 0) return 1;
    if (strncmp(origin, "http://", 7) != 0) return 0;
    char host[256];
    snprintf(host, sizeof host, "%s", origin + 7);
    if (host[0] == '[') return strncmp(host, "[::1]", 5) == 0 && (!host[5] || host[5] == ':');
    host[strcspn(host, ":/")] = 0;
    struct in_addr a;
    if (inet_pton(AF_INET, host, &a) == 1) return ntohl(a.s_addr) >> 24 == 127;
    size_t n = strlen(host);
    return strcmp(host, "localhost") == 0 || (n > 10 && strcmp(host + n - 10, ".localhost") == 0);
}

// Collect the document origin and each ancestor origin, one per line, before page scripts run.
static int nepantla_rtc_capture_level(struct nepantla_rtc_capture *d, JSCContext *context, WebKitFrame *frame)
{
    JSCValue *v = jsc_context_evaluate(context, "isSecureContext?[self.origin,...location.ancestorOrigins].join('\\n'):''", -1);
    char *all = v && jsc_value_is_string(v) ? jsc_value_to_string(v) : NULL, *rest = all;
    nepantla_rtc_capture_report(context);
    int level = all && *all ? NEPANTLA_CAPTURE_ALL : NEPANTLA_CAPTURE_NONE, first = 1;
    const char *uri = webkit_frame_get_uri(frame);
    int file = uri && strncmp(uri, "file:", 5) == 0;
    for (const char *o; level && (o = strsep(&rest, "\n")); first = 0) {
        int opaque = strcmp(o, "null") == 0;
        if (first && opaque && file) o = "file://";
        else if (opaque && first) level = NEPANTLA_CAPTURE_NAMES;
        if (first) snprintf(d->origin, sizeof d->origin, "%s/", o);
        if (first && strlen(o) + 2 > sizeof d->origin) level = NEPANTLA_CAPTURE_NAMES;
        if (!opaque && !nepantla_rtc_capture_trusts(o)) level = NEPANTLA_CAPTURE_NONE;
    }
    g_free(all);
    if (v) g_object_unref(v);
    return level;
}

// The app permanently lost audio focus.
static int nepantla_rtc_capture_quiet(WebKitWebPage *page)
{
    for (struct nepantla_rtc_capture *d = nepantla_rtc_captures, *next; d; d = next) {
        d->references++;
        JSCValue *quiet = d->page == page && d->quiet ? jsc_weak_value_get_value(d->quiet) : NULL;
        if (quiet) {
            JSCContext *context = g_object_ref(jsc_value_get_context(quiet));
            JSCValue *r = jsc_value_function_callv(quiet, 0, NULL);
            nepantla_rtc_capture_report(context);
            if (r) g_object_unref(r);
            g_object_unref(quiet);
            g_object_unref(context);
        }
        next = d->next;
        nepantla_rtc_capture_unref(d);
    }
    return 1;
}

static void nepantla_rtc_capture_cleared(WebKitScriptWorld *world, WebKitWebPage *page, WebKitFrame *frame, void *data)
{
    (void)data;
    static const char key[] = "nepantla-rtc-capture";
    JSCContext *context = webkit_frame_get_js_context_for_script_world(frame, world);
    if (!context) return;
    struct nepantla_rtc_capture *d = g_object_get_data(frame, key);
    JSCValue *native = d ? jsc_weak_value_get_value(d->native) : NULL;
    int same = native && jsc_value_get_context(native) == context; // the first document of a frame leaves its window
    if (native) g_object_unref(native);
    d = same ? NULL : calloc(1, sizeof *d);
    if (!d) {
        g_object_unref(context);
        return;
    }
    d->references = 2;
    d->fd = d->theirs = -1;
    d->level = nepantla_rtc_capture_level(d, context, frame);
    d->page = page;
    g_object_add_weak_pointer(page, (void **)&d->page);
    native = jsc_value_new_function(context, NULL, (GCallback)nepantla_rtc_capture_native, d, nepantla_rtc_capture_gone,
                                    jsc_value_get_type(), 1, jsc_value_get_type());
    d->native = jsc_weak_value_new(native);
    d->next = nepantla_rtc_captures;
    nepantla_rtc_captures = d;
    g_object_set_data_full(frame, key, d, nepantla_rtc_capture_left);
    JSCValue *quiet = jsc_context_evaluate(context, nepantla_rtc_capture_pause, -1);
    if (quiet && jsc_value_is_function(quiet)) {
        d->quiet = jsc_weak_value_new(quiet);
        d->held = g_object_ref(quiet);
    }
    nepantla_rtc_capture_report(context);
    if (quiet) g_object_unref(quiet);
    JSCValue *function = jsc_context_evaluate(context, d->level ? nepantla_rtc_capture_source : nepantla_rtc_capture_nothing, -1);
    JSCValue *level = jsc_value_new_number(context, d->level);
    if (function && jsc_value_is_function(function)) {
        JSCValue *r = jsc_value_function_callv(function, 2, (JSCValue *[]){native, level});
        if (r) g_object_unref(r);
    }
    nepantla_rtc_capture_report(context);
    if (function) g_object_unref(function);
    g_object_unref(level);
    g_object_unref(native);
    g_object_unref(context);
}

static void nepantla_rtc_capture_start(void)
{
    g_signal_connect_data(webkit_script_world_get_default(), "window-object-cleared", (GCallback)nepantla_rtc_capture_cleared, NULL, NULL, 0);
}

#endif
