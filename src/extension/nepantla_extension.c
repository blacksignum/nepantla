// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

#define _GNU_SOURCE
#include <ctype.h>
#include <errno.h>
#include <execinfo.h>
#include <fcntl.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <strings.h>
#include <sys/mman.h>
#include <sys/prctl.h>
#include <sys/random.h>
#include <sys/socket.h>
#include <sys/uio.h>
#include <sys/un.h>
#include <time.h>
#include <unistd.h>

#include "nepantla_rtc.h"
#include "nepantla_rtc_capture.h"

typedef struct _GBytes GBytes;
typedef struct _GError GError;
typedef struct _GVariant GVariant;
typedef struct _JSCContext JSCContext;
typedef struct _JSCException JSCException;
typedef struct _JSCValue JSCValue;
typedef struct _JSCWeakValue JSCWeakValue;
typedef struct _SoupMessageHeaders SoupMessageHeaders;
typedef struct {
    void *own[3];
} SoupMessageHeadersIter;
typedef struct {
    void **items;
    unsigned int count;
} GPtrArray;
typedef struct _WebKitConsoleMessage WebKitConsoleMessage;
typedef struct _WebKitFrame WebKitFrame;
typedef struct _WebKitScriptWorld WebKitScriptWorld;
typedef struct _WebKitURIRequest WebKitURIRequest;
typedef struct _WebKitUserMessage WebKitUserMessage;
typedef struct _WebKitWebPage WebKitWebPage;
typedef struct _WebKitWebProcessExtension WebKitWebProcessExtension;
typedef void (*GCallback)(void);
typedef void (*GDestroyNotify)(void *);
typedef uintptr_t GType;

extern unsigned char *g_base64_decode(const char *, size_t *);
extern const void *g_bytes_get_data(GBytes *, size_t *);
extern void g_bytes_unref(GBytes *);
extern char *g_compute_checksum_for_data(int, const unsigned char *, size_t);
extern void g_free(void *);
extern void g_object_add_weak_pointer(void *, void **);
extern void g_object_remove_weak_pointer(void *, void **);
extern void *g_object_ref(void *);
extern void g_object_unref(void *);
extern unsigned long g_signal_connect_data(void *, const char *, GCallback, void *, void *, int);
extern void g_variant_get(GVariant *, const char *, ...);
extern const void *g_variant_get_fixed_array(GVariant *, size_t *, size_t);
extern void g_variant_unref(GVariant *);
extern void *g_object_get_data(void *, const char *);
extern int64_t g_get_monotonic_time(void);
extern int g_source_remove(unsigned int);
extern unsigned int g_timeout_add(unsigned int, int (*)(void *), void *);
extern void g_object_set_data_full(void *, const char *, void *, void (*)(void *));
extern int g_variant_is_of_type(GVariant *, const char *);
extern GVariant *g_variant_new(const char *, ...);
extern void jsc_context_clear_exception(JSCContext *);
extern JSCValue *jsc_context_evaluate(JSCContext *, const char *, ssize_t);
extern JSCContext *jsc_context_get_current(void);
extern JSCException *jsc_context_get_exception(JSCContext *);
extern void jsc_context_set_value(JSCContext *, const char *, JSCValue *);
extern unsigned int jsc_exception_get_line_number(JSCException *);
extern void *jsc_value_array_buffer_get_data(JSCValue *, size_t *);
extern JSCValue *jsc_value_function_callv(JSCValue *, unsigned int, JSCValue **);
extern GType jsc_value_get_type(void);
extern int jsc_value_is_array_buffer(JSCValue *);
extern int jsc_value_is_function(JSCValue *);
extern int jsc_value_is_object(JSCValue *);
extern char *jsc_value_to_string(JSCValue *);
extern JSCContext *jsc_value_get_context(JSCValue *);
extern JSCValue *jsc_value_object_get_property(JSCValue *, const char *);
extern JSCValue *jsc_context_get_value(JSCContext *, const char *);
extern int jsc_value_is_string(JSCValue *);
extern JSCValue *jsc_value_new_functionv(JSCContext *, const char *, GCallback, void *, GDestroyNotify, GType, unsigned int, const GType *);
extern JSCValue *jsc_value_new_function(JSCContext *, const char *, GCallback, void *, GDestroyNotify, GType,
                                        unsigned int, ...);
extern JSCValue *jsc_value_new_string(JSCContext *, const char *);
extern JSCValue *jsc_value_new_typed_array(JSCContext *, int, size_t);
extern int jsc_value_to_int32(JSCValue *);
extern JSCValue *jsc_value_new_boolean(JSCContext *, int);
extern JSCValue *jsc_value_new_number(JSCContext *, double);
extern JSCValue *jsc_value_new_function_variadic(JSCContext *, const char *, GCallback, void *, void (*)(void *), size_t);
extern void jsc_value_object_define_property_data(JSCValue *, const char *, int, JSCValue *);
extern void jsc_value_object_set_property(JSCValue *, const char *, JSCValue *);
extern JSCValue *jsc_weak_value_get_value(JSCWeakValue *);
extern JSCWeakValue *jsc_weak_value_new(JSCValue *);
extern GBytes *jsc_value_to_string_as_bytes(JSCValue *);
extern void *jsc_value_typed_array_get_data(JSCValue *, size_t *);
extern const char *soup_message_headers_get_one(SoupMessageHeaders *, const char *);
extern void soup_message_headers_remove(SoupMessageHeaders *, const char *);
extern void soup_message_headers_iter_init(SoupMessageHeadersIter *, SoupMessageHeaders *);
extern int soup_message_headers_iter_next(SoupMessageHeadersIter *, const char **, const char **);
extern void soup_message_headers_replace(SoupMessageHeaders *, const char *, const char *);
extern const char *soup_tld_get_base_domain(const char *, GError **);
extern int webkit_console_message_get_source(WebKitConsoleMessage *);
extern int webkit_console_message_get_level(WebKitConsoleMessage *);
extern unsigned int webkit_console_message_get_line(WebKitConsoleMessage *);
extern const char *webkit_console_message_get_source_id(WebKitConsoleMessage *);
extern const char *webkit_console_message_get_text(WebKitConsoleMessage *);
extern JSCValue *jsc_context_evaluate_with_source_uri(JSCContext *, const char *, ssize_t, const char *, unsigned int);
extern char *jsc_exception_to_string(JSCException *);
extern JSCContext *webkit_frame_get_js_context_for_script_world(WebKitFrame *, WebKitScriptWorld *);
extern WebKitScriptWorld *webkit_script_world_get_default(void);
extern int webkit_frame_is_main_frame(WebKitFrame *);
extern const char *webkit_frame_get_uri(WebKitFrame *);
extern int jsc_value_to_boolean(JSCValue *);
extern WebKitScriptWorld *webkit_script_world_new_with_name(const char *);
extern SoupMessageHeaders *webkit_uri_request_get_http_headers(WebKitURIRequest *);
extern const char *webkit_uri_request_get_http_method(WebKitURIRequest *);
extern const char *webkit_uri_request_get_uri(WebKitURIRequest *);
extern void webkit_uri_request_set_uri(WebKitURIRequest *, const char *);
extern const char *webkit_user_message_get_name(WebKitUserMessage *);
extern GVariant *webkit_user_message_get_parameters(WebKitUserMessage *);
extern WebKitUserMessage *webkit_user_message_new(const char *, GVariant *);
extern void webkit_user_message_send_reply(WebKitUserMessage *, WebKitUserMessage *);
extern WebKitFrame *webkit_web_page_get_main_frame(WebKitWebPage *);
extern const char *webkit_web_page_get_uri(WebKitWebPage *);
extern uint64_t webkit_web_page_get_id(WebKitWebPage *);
extern void webkit_web_page_send_message_to_view(WebKitWebPage *, WebKitUserMessage *, void *, void *, void *);
extern void webkit_web_process_extension_send_message_to_context(WebKitWebProcessExtension *, WebKitUserMessage *, void *, void *, void *);
extern WebKitUserMessage *webkit_user_message_new_with_fd_list(const char *, GVariant *, GUnixFDList *);

enum { TOKEN = 32, MAX_FRAME = 64 * 1024 * 1024, JSC_UINT8 = 5 };
enum { OP_CALL = 1, OP_GONE = 3, OP_RESULT = 4, OP_NAV = 5, OP_PORT = 128, OP_LISTEN = 129 };
enum { ALONE, FRAMES, IN_FRAME, ORPHAN, ORPHAN_FRAMES, SAVED };
enum { NAVF_CLICKED = 16 };
enum { CACHE_ELSE_NETWORK = 1, NO_CACHE = 2, CACHE_ONLY = 3, CACHE_MODES = 255, NO_LOADS = 256, OWN_PAGE = 512, TAGGED = 1024, ASKS = 2048, SIGNED = 1 << 20, NO_THIRD = 1 << 21, NO_STORE = 1 << 22 };
enum { STRICT_MEDIA = 4096, NAMED_MEDIA = 8192, ANY_MEDIA = STRICT_MEDIA | NAMED_MEDIA, ABOUT_MEDIA = 16384, MEDIA = ANY_MEDIA | ABOUT_MEDIA, NOT_TOLD = 8 };
enum { MARK_MAIN = 1, MARK_REDIRECTED = 2, MARK_NO_NETWORK = 8, ASK_MIXED = 16, ASK_FIRST = 32, MARK_THIRD_PARTY = 64, ASK_PLAY = 128 };
enum { CONSOLE_SCRIPT = 0, CONSOLE_NETWORK = 1, CONSOLE_SECURITY = 3, CONSOLE_OTHER = 4, CONSOLE_WARNING = 2, CONSOLE_ERROR = 3, MAX_CONSOLE = 32 * 1024, MAX_SOURCE = 2048 };
enum { CALLS, RESULTS };
#define TYPE_NONE ((GType)(1 << 2))
#define TYPE_BOOLEAN ((GType)(5 << 2))
#define TYPE_UINT ((GType)(7 << 2))
#define TYPE_STRING ((GType)(16 << 2))
#define TYPE_DOUBLE ((GType)(15 << 2))

static const char bridge_source[] = {
#embed "bridge.js" suffix(, 0)
};
static const char replace_source[] = "(s => { document.open(); document.write(s); document.close(); })";
static const char place_source[] =
    "((uri, clicked) => { const inside = d => [...d.querySelectorAll('iframe,frame')].some(f => { if ((f.src || 'about:blank') === uri)"
    " return true; try { return inside(f.contentDocument); } catch (e) { return false; } });"
    " const [last, saves] = globalThis.nepantlaLink || []; globalThis.nepantlaLink = null;"
    " const link = last === uri; if (link ? saves : clicked && /^(blob|data):/.test(uri)) return 5;"
    " const found = !window.length || link ? 0 : inside(document) ? 2 : 1;"
    " return found === 2 || window.opener ? found : found + 3; })";
static const char moved_source[] =
    "(moved => { if (window !== top) return; const hides = then => e => { if (globalThis.nepantlaHides) e.stopImmediatePropagation();"
    " else then(e); }; if (window.navigation) { navigation.addEventListener('navigate', hides(() => {}), true);"
    " navigation.addEventListener('currententrychange', hides(e => { if (e.navigationType === 'replace') moved(); }), true); }"
    " addEventListener('click', e => { const a = e.composedPath().find(n => n.localName === 'a' || n.localName === 'area');"
    " globalThis.nepantlaLink = a && (a.hasAttribute('download') || /^(_self|_top|_parent)?$/i.test(a.target))"
    " ? [String(a.href), a.hasAttribute('download')] : null; }, true); })";
static const char away_source[] =
    "(leaves => { const to = uri => { globalThis.nepantlaHides = true; try { history.replaceState(history.state, '', uri); }"
    " finally { globalThis.nepantlaHides = false; } }; const was = globalThis.nepantlaWas;"
    " if (leaves && !was) { const uri = location.href, page = uri.split('#')[0], off = page + (page.includes('?') ? '&' : '?') + 'nepantla';"
    " to(off); globalThis.nepantlaWas = [uri, off]; }"
    " if (!leaves && was) { globalThis.nepantlaWas = null; if (location.href === was[1]) to(was[0]); } })";
static const char within_source[] =
    "(() => { history.pushState(null, '', location.href); globalThis.nepantlaHides = true;"
    " try { location.assign(location.href); } finally { globalThis.nepantlaHides = false; } return true; })()";
static const char touch_source[] =
    "(() => { let out = ''; for (const l of document.querySelectorAll('link[rel][href]')) {"
    " const r = l.getAttribute('rel').toLowerCase().split(/\\s+/); const made = r.includes('apple-touch-icon-precomposed');"
    " if ((made || r.includes('apple-touch-icon')) && l.href) out += (made ? '1' : '0') + l.href + '\\n'; } return out; })()";
static const char said_name[] = "nepantla:console";
static const char said_source[] =
    "((E, S) => function (...given) { let text = ''; for (let i = 0; i < given.length; i++) { if (i) text += ' ';"
    " try { text += typeof given[i] === 'symbol' ? S(given[i]) : `${given[i]}`; } catch (e) { text += '[object Object]'; } }"
    " return `${new E().stack}\\0${text}`; })(Error, String)";
static const char json_source[] = {
#embed "json.js" suffix(, 0)
};
static const char ports_source[] = {
#embed "ports.js" suffix(, 0)
};
static const char ports_key[] = "nepantla-ports";

struct ports {
    JSCValue *deliver;
    uint32_t tag;
    char token[TOKEN + 1];
};

struct ports_document {
    WebKitWebPage *page;
    uint32_t tag;
};

static const char hit_source[] = {
#embed "hit.js" suffix(, 0)
};
enum { HIT_POINT = 1, HIT_FOCUS = 2, HIT_WATCH = 3, HIT_NOTE = 4, HIT_ENDED = 5, HIT_HELD = 6, HIT_MENU = 7, HIT_ASKED = 9, HIT_UNSURE = 2, HIT_BLIND = 4 };
enum { VIEW_FINGER = 2, VIEW_ABOVE = 8, NOTE_CAUGHT = 0, NOTE_ASK_ABOVE = 3 };

static const char view_source[] = {
#embed "view.js" suffix(, 0)
};
static const char listen_source[] = {
#embed "listeners.js" suffix(, 0)
};
static const char listen_key[] = "nepantla-listen";

struct binding {
    struct binding *next;
    WebKitFrame *frame;
    JSCWeakValue *deliver;
    uint32_t tag, id, flags;
    char token[TOKEN + 1];
    char origin[];
};

struct listening {
    char token[TOKEN + 1];
    size_t size;
    unsigned char config[];
};

static const char pick_source[] = {
#embed "pick.js" suffix(, 0)
};
static const char third_key[] = "nepantla-third"; // Pages of one app may share this process, each with its own rule.
static char accepts[] = "accepts";
static const char cookies_source[] = {
#embed "cookies.js" suffix(, 0)
};

static const char news_key[] = "nepantla-news", record_key[] = "nepantla-record";
static const char news_source[] = "(seen => { try { indexedDB.databases().then(seen, seen); } catch (e) { seen(); } })";
enum { NEWS_MS = 1000 };

struct news {
    WebKitWebPage *page;
    WebKitUserMessage *asked;
    unsigned int turn, limit;
};

struct heard {
    WebKitWebPage *page;
    unsigned int turn;
};

struct said {
    WebKitWebPage *page;
    JSCWeakValue *text;
    unsigned int level;
};

struct peer {
    struct peer *next;
    int fd;
    char hello[TOKEN + 1];
};

struct document {
    struct document *next;
    uint32_t id;
    int used;
    char token[TOKEN + 1];
};

struct slot {
    void *frame;
    WebKitWebPage *page;
};

struct own {
    char token[TOKEN + 1];
    char list[];
};

struct question {
    WebKitWebPage *page;
    char *uri;
    uint32_t flags;
    char token[TOKEN + 1];
};

static struct sockaddr_un address = {.sun_family = AF_UNIX};
static struct peer *peers;
static struct document *dead;
static struct binding *bindings;
static int calling, evaluating, looking;
static struct question question;
static WebKitScriptWorld *isolated;
static uint32_t last_document, traffic, refused_after;
static int own_page = 1;
static int files = -1;
static const char purpose[] = "Sec-Fetch-Dest", other_scheme[] = "nepantla-app:";
static char secret[64], signing[64];
static const char post_mark[] = "data:nepantla-post", post_tried[] = "nepantla-post", nowhere[] = "nepantla-none:";

static int write_all(int fd, struct iovec *v, int n)
{
    while (n > 0) {
        struct msghdr m = {.msg_iov = v, .msg_iovlen = (size_t)n};
        ssize_t k = sendmsg(fd, &m, MSG_NOSIGNAL);
        if (k < 0 && errno == EINTR) continue;
        if (k <= 0) return -1;
        while (n > 0 && (size_t)k >= v->iov_len) {
            k -= (ssize_t)v->iov_len;
            v++, n--;
        }
        if (n > 0) {
            v->iov_base = (char *)v->iov_base + k;
            v->iov_len -= (size_t)k;
        }
    }
    return 0;
}

static int read_all(int fd, void *p, size_t n)
{
    while (n > 0) {
        ssize_t k = recv(fd, p, n, 0);
        if (k < 0 && errno == EINTR) continue;
        if (k <= 0) return -1;
        p = (char *)p + k;
        n -= (size_t)k;
    }
    return 0;
}

static struct peer *find_peer(const char *token, int kind)
{
    struct peer *p = peers;
    while (p && (p->hello[TOKEN] != kind || memcmp(p->hello, token, TOKEN) != 0)) p = p->next;
    return p;
}

static void drop_peer(struct peer *gone)
{
    for (struct peer **p = &peers; *p; p = &(*p)->next) {
        if (*p != gone) continue;
        *p = gone->next;
        close(gone->fd);
        free(gone);
        return;
    }
}

static struct peer *open_peer(const char *token, int kind)
{
    struct peer *p = calloc(1, sizeof *p);
    if (!p) return NULL;
    memcpy(p->hello, token, TOKEN);
    p->hello[TOKEN] = (char)kind;
    p->fd = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
    struct iovec hello = {p->hello, sizeof p->hello};
    if (p->fd < 0 || connect(p->fd, (struct sockaddr *)&address, sizeof address) != 0 ||
        write_all(p->fd, &hello, 1) != 0) {
        fprintf(stderr, "nepantla-extension: no bridge: %s\n", strerror(errno));
        if (p->fd >= 0) close(p->fd);
        free(p);
        return NULL;
    }
    p->next = peers;
    peers = p;
    return p;
}

static struct peer *post(const char *token, uint32_t op, uint32_t document, const void *a, size_t an, const void *b,
                         size_t bn)
{
    if (an + bn > MAX_FRAME) return NULL;
    uint32_t head[3] = {(uint32_t)(an + bn), op, document};
    int kind = op == OP_RESULT || op == OP_PORT || op == OP_LISTEN ? RESULTS : CALLS;
    for (int attempt = 0; attempt < 2; attempt++) {
        struct peer *p = find_peer(token, kind);
        int fresh = !p;
        if (fresh) p = open_peer(token, kind);
        if (!p) return NULL;
        struct iovec v[3] = {{head, sizeof head}, {(void *)a, an}, {(void *)b, bn}};
        if (write_all(p->fd, v, 3) == 0) return p;
        drop_peer(p);
        if (fresh) return NULL;
    }
    return NULL;
}

static void tell_gone(struct document *d)
{
    if (d->used && find_peer(d->token, CALLS)) post(d->token, OP_GONE, d->id, NULL, 0, NULL, 0);
    free(d);
}

static void document_gone(void *data)
{
    struct document *d = data;
    if (calling) {
        d->next = dead;
        dead = d;
    } else {
        tell_gone(d);
    }
}

static JSCValue *transfer(struct document *d, unsigned int op, JSCValue *buffer, unsigned int length)
{
    size_t size = 0;
    void *bytes = jsc_value_is_array_buffer(buffer) ? jsc_value_array_buffer_get_data(buffer, &size) : NULL;
    if (!bytes || length > size) return NULL;
    struct peer *p = post(d->token, op, d->id, bytes, length, NULL, 0);
    if (!p) return NULL;
    d->used = 1;
    if (op != OP_CALL) return NULL;
    uint32_t n = 0;
    JSCValue *value = NULL;
    if (read_all(p->fd, &n, sizeof n) == 0 && n > 0 && n <= MAX_FRAME) {
        value = jsc_value_new_typed_array(jsc_context_get_current(), JSC_UINT8, n);
        bytes = value ? jsc_value_typed_array_get_data(value, &size) : NULL;
        if (bytes && size == n && read_all(p->fd, bytes, n) == 0) return value;
        if (value) g_object_unref(value);
    }
    drop_peer(p);
    return NULL;
}

static JSCValue *native_call(unsigned int op, JSCValue *buffer, unsigned int length, void *data)
{
    calling++;
    JSCValue *value = transfer(data, op, buffer, length);
    if (--calling) return value;
    while (dead) {
        struct document *d = dead;
        dead = d->next;
        tell_gone(d);
    }
    return value;
}

static void report(JSCContext *context, const char *what)
{
    JSCException *e = jsc_context_get_exception(context);
    if (!e) return;
    printf("nepantla-extension: %s: error at line %u\n", what, jsc_exception_get_line_number(e));
    fflush(stdout);
    jsc_context_clear_exception(context);
}

static void attach_now(struct slot *s, const char *token, const char *list)
{
    if (!s->frame || !token || !list || !*list || strlen(token) != TOKEN) return;
    JSCContext *context = webkit_frame_get_js_context_for_script_world(s->frame, webkit_script_world_get_default());
    struct document *d = calloc(1, sizeof *d);
    size_t n = 0;
    char *decoded = (char *)g_base64_decode(list, &n);
    char *text = decoded ? malloc(n + 1) : NULL;
    if (context && d && text) {
        memcpy(text, decoded, n);
        text[n] = 0;
        d->id = ++last_document;
        memcpy(d->token, token, TOKEN);
        JSCValue *function = jsc_context_evaluate(context, bridge_source, -1);
        JSCValue *call = jsc_value_new_function(context, NULL, (GCallback)native_call, d, document_gone,
                                                jsc_value_get_type(), 3, TYPE_UINT, jsc_value_get_type(), TYPE_UINT);
        d = NULL;
        JSCValue *arguments[2] = {call, jsc_value_new_string(context, text)};
        if (function && jsc_value_is_function(function)) {
            JSCValue *r = jsc_value_function_callv(function, 2, arguments);
            if (r) g_object_unref(r);
        }
        report(context, "bridge");
        g_object_unref(arguments[1]);
        g_object_unref(call);
        if (function) g_object_unref(function);
    }
    free(d);
    free(text);
    g_free(decoded);
    if (context) g_object_unref(context);
}

static void attach(const char *token, const char *list, void *data)
{
    struct slot *s = data;
    if (s->frame && s->page && !g_object_get_data(s->page, "nepantla-own")) attach_now(s, token, list);
}

static void moved(void *data)
{
    WebKitWebPage **page = data;
    if (*page) webkit_web_page_send_message_to_view(*page, webkit_user_message_new("nepantla-moved", NULL), NULL, NULL, NULL);
}

static void near_gone(void *data)
{
    void **page = data;
    if (*page) g_object_remove_weak_pointer(*page, page);
    free(page);
}

static void picking(const char *accept, unsigned int flags, void *data)
{
    void **page = data;
    if (*page) webkit_web_page_send_message_to_view(*page, webkit_user_message_new("nepantla-pick", g_variant_new("(su)", accept, flags)),
                                                    NULL, NULL, NULL);
}

static void take_picks(WebKitWebPage *page, JSCContext *context, int own)
{
    JSCValue *function = context ? jsc_context_evaluate(context, pick_source, -1) : NULL;
    void **near = function && jsc_value_is_function(function) ? calloc(1, sizeof *near) : NULL;
    if (near) {
        *near = page;
        g_object_add_weak_pointer(page, near);
        JSCValue *tell = jsc_value_new_function(context, NULL, (GCallback)picking, near, near_gone, TYPE_NONE, 2, TYPE_STRING,
                                                TYPE_UINT);
        JSCValue *arguments[2] = {tell, jsc_value_new_boolean(context, own)};
        JSCValue *r = jsc_value_function_callv(function, 2, arguments);
        if (r) g_object_unref(r);
        g_object_unref(arguments[1]);
        g_object_unref(tell);
    }
    if (function) g_object_unref(function);
    if (context) report(context, "picks");
}

static void hitting(unsigned int mode, const char *link, const char *image, unsigned int flags, void *data)
{
    void **page = data;
    if (*page)
        webkit_web_page_send_message_to_view(*page, webkit_user_message_new("nepantla-hit", g_variant_new("(ussu)", mode, link, image, flags)),
                                             NULL, NULL, NULL);
}

enum { ENDS = 8, NEAR_MS = 8 }; // The tolerance covers the clock skew between the two processes.

struct ends {
    double at[ENDS]; // when the last cancelled presses began, in ms
    unsigned int next;
};

static uint32_t moment(double age)
{
    return (uint32_t)(uint64_t)(g_get_monotonic_time() / 1000.0 - age);
}

static double since(double moment)
{
    return (int32_t)(uint32_t)((uint32_t)(uint64_t)(g_get_monotonic_time() / 1000.0) - (uint32_t)moment);
}

// On press, report its start time to the app. On release, check whether that press was canceled and its click should
// be suppressed.
static int ended(double age, unsigned int mode, void *data)
{
    void **page = data;
    if (!*page) return 0;
    double when = g_get_monotonic_time() / 1000.0 - age;
    if (mode) {
        hitting(mode, "", "", moment(age), page);
        return 0;
    }
    struct ends *e = g_object_get_data(*page, "nepantla-ended");
    for (int i = 0; e && i < ENDS; i++)
        if (e->at[i] && when >= e->at[i] - NEAR_MS && when <= e->at[i] + NEAR_MS) return 1;
    return 0;
}

static int take_hits(WebKitWebPage *page, JSCContext *context, unsigned int mode, double x, double y)
{
    int done = 0;
    JSCValue *function = context ? jsc_context_evaluate(context, hit_source, -1) : NULL;
    void **near = function && jsc_value_is_function(function) ? calloc(1, sizeof *near) : NULL;
    if (near) {
        void **also = calloc(1, sizeof *also);
        if (!also) abort();
        *near = *also = page;
        g_object_add_weak_pointer(page, near);
        g_object_add_weak_pointer(page, also);
        JSCValue *arguments[5] = {jsc_value_new_function(context, NULL, (GCallback)hitting, near, near_gone, TYPE_NONE, 4, TYPE_UINT,
                                                         TYPE_STRING, TYPE_STRING, TYPE_UINT),
                                  jsc_value_new_number(context, mode), jsc_value_new_number(context, x), jsc_value_new_number(context, y),
                                  jsc_value_new_function(context, NULL, (GCallback)ended, also, near_gone, TYPE_BOOLEAN, 2,
                                                         TYPE_DOUBLE, TYPE_UINT)};
        looking++; // a frame of another site makes WebKit log an error
        JSCValue *r = jsc_value_function_callv(function, 5, arguments);
        looking--;
        done = jsc_context_get_exception(context) == NULL;
        if (r) g_object_unref(r);
        for (int i = 0; i < 5; i++) g_object_unref(arguments[i]);
    }
    if (function) g_object_unref(function);
    if (context) report(context, "hit");
    return done;
}

static int hit(WebKitWebPage *page, GVariant *v)
{
    unsigned int mode = 0;
    double x = 0, y = 0;
    if (!v || !g_variant_is_of_type(v, "(udd)")) return 0;
    g_variant_get(v, "(udd)", &mode, &x, &y);
    if (mode == HIT_ENDED) { // x: when the press began, 32 bits of the monotonic clock in ms
        struct ends *e = g_object_get_data(page, "nepantla-ended");
        if (!e && (e = calloc(1, sizeof *e))) g_object_set_data_full(page, "nepantla-ended", e, free);
        if (e) e->at[e->next++ % ENDS] = g_get_monotonic_time() / 1000.0 - since(x);
        return 1;
    }
    if (mode == HIT_ASKED) {
        void *near = page;
        hitting(mode, "", "", (uint32_t)x, &near);
        return 1;
    }
    if (mode != HIT_POINT && mode != HIT_FOCUS && mode != HIT_NOTE && mode != HIT_MENU) return 0;
    WebKitFrame *frame = webkit_web_page_get_main_frame(page);
    JSCContext *context = frame ? webkit_frame_get_js_context_for_script_world(frame, isolated) : NULL;
    void *near = page;
    if (!take_hits(page, context, mode, x, y) && mode == HIT_POINT) hitting(mode, "", "", HIT_UNSURE | HIT_BLIND, &near);
    if (context) g_object_unref(context);
    return 1;
}

static void to_view(void **page, const char *name, GVariant *v)
{
    if (*page) webkit_web_page_send_message_to_view(*page, webkit_user_message_new(name, v), NULL, NULL, NULL);
}

static void viewed(double x, double y, double scale, double width, double height, unsigned int serial, unsigned int turn,
                   unsigned int placed, void *data)
{
    to_view(data, "nepantla-view", g_variant_new("(ddddduuu)", x, y, scale, width, height, serial, turn, placed));
}

static void described(const char *viewport, int first, int again, void *data)
{
    to_view(data, "nepantla-viewport", g_variant_new("(sbb)", viewport, first, again));
}

static int view_does(WebKitWebPage *page, unsigned int mode, double x, double y, unsigned int serial);

static void noted(unsigned int what, double x, double y, void *data)
{
    void **page = data;
    if (*page && what == NOTE_ASK_ABOVE)
        view_does(*page, VIEW_ABOVE, x, y, 0);
    else
        to_view(page, "nepantla-finger", g_variant_new("(udd)", what, what == NOTE_CAUGHT ? moment(x) : x, y));
}

static JSCValue *speaker(WebKitWebPage *page, JSCContext *context, GCallback f, unsigned int count, const GType *types)
{
    void **near = calloc(1, sizeof *near);
    if (!near) abort();
    *near = page;
    g_object_add_weak_pointer(page, near);
    return jsc_value_new_functionv(context, NULL, f, near, near_gone, TYPE_NONE, count, types);
}

static void take_view(WebKitWebPage *page, JSCContext *context)
{
    JSCValue *function = jsc_context_evaluate(context, view_source, -1);
    if (function && jsc_value_is_function(function)) {
        static const GType place[] = {TYPE_DOUBLE, TYPE_DOUBLE, TYPE_DOUBLE, TYPE_DOUBLE, TYPE_DOUBLE, TYPE_UINT, TYPE_UINT, TYPE_UINT};
        static const GType viewport[] = {TYPE_STRING, TYPE_BOOLEAN, TYPE_BOOLEAN}, finger[] = {TYPE_UINT, TYPE_DOUBLE, TYPE_DOUBLE};
        JSCValue *arguments[3] = {speaker(page, context, (GCallback)viewed, 8, place),
                                  speaker(page, context, (GCallback)described, 3, viewport),
                                  speaker(page, context, (GCallback)noted, 3, finger)};
        JSCValue *r = jsc_value_function_callv(function, 3, arguments);
        if (r) g_object_unref(r);
        for (int i = 0; i < 3; i++) g_object_unref(arguments[i]);
    }
    if (function) g_object_unref(function);
    report(context, "view");
}

static JSCValue *view_of(WebKitWebPage *page, JSCContext *context)
{
    const char *uri = webkit_frame_get_uri(webkit_web_page_get_main_frame(page));
    if (!uri || !*uri) return NULL;
    JSCValue *view = NULL;
    for (int i = 0; i < 2; i++) {
        view = jsc_context_get_value(context, "nepantlaView");
        if (view && jsc_value_is_function(view)) return view;
        if (view) g_object_unref(view);
        if (!i) take_view(page, context);
    }
    return NULL;
}

static int view_does(WebKitWebPage *page, unsigned int mode, double x, double y, unsigned int serial)
{
    WebKitFrame *frame = webkit_web_page_get_main_frame(page);
    JSCContext *context = frame ? webkit_frame_get_js_context_for_script_world(frame, isolated) : NULL;
    if (!context) return 1;
    JSCValue *function = view_of(page, context);
    if (function) {
        JSCValue *arguments[4] = {jsc_value_new_number(context, mode), jsc_value_new_number(context, x), jsc_value_new_number(context, y),
                                  jsc_value_new_number(context, serial)};
        JSCValue *r = jsc_value_function_callv(function, 4, arguments);
        if (r) g_object_unref(r);
        for (int i = 0; i < 4; i++) g_object_unref(arguments[i]);
        g_object_unref(function);
    }
    report(context, "view");
    g_object_unref(context);
    return 1;
}

static int view(WebKitWebPage *page, GVariant *v)
{
    unsigned int mode = 0, serial = 0;
    double x = 0, y = 0;
    if (!v || !g_variant_is_of_type(v, "(uddu)")) return 0;
    g_variant_get(v, "(uddu)", &mode, &x, &y, &serial);
    return view_does(page, mode, x, mode == VIEW_FINGER && x ? since(y) : y, serial);
}

static void slot_gone(void *data)
{
    struct slot *s = data;
    if (s->frame) g_object_remove_weak_pointer(s->frame, &s->frame);
    if (s->page) g_object_remove_weak_pointer(s->page, (void **)&s->page);
    free(s);
}

static void tell_console(WebKitWebPage *page, unsigned int level, unsigned int line, const char *source, const char *before,
                         const char *text)
{
    size_t n = strlen(before), length = strnlen(text, MAX_CONSOLE);
    char *whole = malloc(n + length + 1);
    if (!whole) return;
    memcpy(whole, before, n);
    memcpy(whole + n, text, length);
    whole[n + length] = 0;
    GVariant *v = g_variant_new("(uu^ay^ay)", level, line ? line : 1, source ? source : "", whole);
    webkit_web_page_send_message_to_view(page, webkit_user_message_new("nepantla-console", v), NULL, NULL, NULL);
    free(whole);
}

static unsigned int caller(const char *stack, char source[static MAX_SOURCE])
{
    for (const char *end; *stack; stack = *end ? end + 1 : end) {
        end = strchrnul(stack, '\n');
        const char *from = memchr(stack, '@', (size_t)(end - stack)), *stop = end;
        from = from ? from + 1 : stack;
        if (strncmp(from, said_name, sizeof said_name - 1) == 0 || strncmp(from, "[native code]", 13) == 0) continue;
        unsigned int line = 0;
        for (int i = 0; i < 2; i++) {
            const char *p = stop;
            while (p > from && p[-1] >= '0' && p[-1] <= '9') p--;
            if (p == stop || p == from || p[-1] != ':') break;
            line = (unsigned int)strtoul(p, NULL, 10);
            stop = p - 1;
        }
        size_t n = (size_t)(stop - from) < MAX_SOURCE ? (size_t)(stop - from) : MAX_SOURCE - 1;
        memcpy(source, from, n);
        source[n] = 0;
        if (strcmp(source, "undefined") == 0) *source = 0;
        return line;
    }
    return 0;
}

static void say(GPtrArray *given, void *data)
{
    struct said *d = data;
    JSCValue *text = d->page ? jsc_weak_value_get_value(d->text) : NULL;
    if (!text) return;
    JSCContext *context = jsc_value_get_context(text);
    JSCValue *r = jsc_value_function_callv(text, given->count, (JSCValue **)given->items);
    GBytes *bytes = r && jsc_value_is_string(r) ? jsc_value_to_string_as_bytes(r) : NULL;
    size_t n = 0;
    const char *all = bytes ? g_bytes_get_data(bytes, &n) : NULL;
    char *copy = all ? malloc(n + 1) : NULL, source[MAX_SOURCE] = "";
    if (copy) {
        memcpy(copy, all, n);
        copy[n] = 0;
        size_t stack = strlen(copy);
        unsigned int line = caller(copy, source);
        const char *from = *source || line || evaluating || !d->page ? source : webkit_web_page_get_uri(d->page);
        if (d->page && stack < n && copy[stack + 1]) tell_console(d->page, d->level, line, from, "", copy + stack + 1);
    }
    free(copy);
    if (bytes) g_bytes_unref(bytes);
    if (r) g_object_unref(r);
    jsc_context_clear_exception(context);
    g_object_unref(text);
}

static void said_gone(void *data)
{
    struct said *d = data;
    if (d->page) g_object_remove_weak_pointer(d->page, (void **)&d->page);
    g_object_unref(d->text);
    free(d);
}

static void take_console(WebKitWebPage *page, WebKitFrame *frame)
{
    static const char *const names[] = {"info", "log", "warn", "error", "debug"};
    JSCContext *context = webkit_frame_get_js_context_for_script_world(frame, webkit_script_world_get_default());
    JSCValue *all = context ? jsc_context_get_value(context, "console") : NULL;
    JSCValue *text = context ? jsc_context_evaluate_with_source_uri(context, said_source, -1, said_name, 1) : NULL;
    int ready = all && jsc_value_is_object(all) && text && jsc_value_is_function(text);
    for (unsigned int i = 0; ready && i < sizeof names / sizeof *names; i++) {
        struct said *d = calloc(1, sizeof *d);
        if (!d) break;
        d->page = page;
        g_object_add_weak_pointer(page, (void **)&d->page);
        d->level = i;
        d->text = jsc_weak_value_new(text);
        JSCValue *own = jsc_value_new_function_variadic(context, names[i], (GCallback)say, d, said_gone, TYPE_NONE);
        jsc_value_object_define_property_data(own, "text", 0, text);
        jsc_value_object_set_property(all, names[i], own);
        g_object_unref(own);
    }
    if (text) g_object_unref(text);
    if (all) g_object_unref(all);
    if (context) report(context, "console");
    take_picks(page, context, 1);
    if (context) g_object_unref(context);
}

enum { PORTS_CLOSE = 3, PORTS_DROPPED = 2, PORTS_NONE = 3 };

static int ports_native(JSCValue *buffer, unsigned int length, void *data)
{
    struct ports_document *d = data;
    struct ports *p = d->page ? g_object_get_data(d->page, ports_key) : NULL;
    size_t size = 0;
    void *bytes = jsc_value_is_array_buffer(buffer) ? jsc_value_array_buffer_get_data(buffer, &size) : NULL;
    return p && p->token[0] && bytes && length <= size && post(p->token, OP_PORT, d->tag, bytes, length, NULL, 0);
}

static void ports_document_gone(void *data)
{
    struct ports_document *d = data;
    if (d->page) g_object_remove_weak_pointer(d->page, (void **)&d->page);
    free(d);
}

static void ports_free(void *data)
{
    struct ports *p = data;
    if (p->deliver) g_object_unref(p->deliver);
    free(p);
}

static struct ports *ports_of(WebKitWebPage *page)
{
    struct ports *p = g_object_get_data(page, ports_key);
    if (p || !(p = calloc(1, sizeof *p))) return p;
    g_object_set_data_full(page, ports_key, p, ports_free);
    return p;
}

static void attach_ports(WebKitWebPage *page, JSCContext *context)
{
    struct ports *p = ports_of(page);
    struct ports_document *d = p ? calloc(1, sizeof *d) : NULL;
    if (!d) return;
    if (p->deliver) g_object_unref(p->deliver);
    p->deliver = NULL;
    while (!d->tag)
        if (getrandom(&d->tag, sizeof d->tag, 0) != sizeof d->tag) d->tag = (uint32_t)clock() ^ (uint32_t)getpid();
    d->page = page;
    g_object_add_weak_pointer(page, (void **)&d->page);
    uint32_t tag = d->tag;
    JSCValue *function = jsc_context_evaluate(context, ports_source, -1);
    JSCValue *native = jsc_value_new_function(context, NULL, (GCallback)ports_native, d, ports_document_gone, TYPE_BOOLEAN, 2,
                                              jsc_value_get_type(), TYPE_UINT);
    JSCValue *deliver = function && jsc_value_is_function(function) ? jsc_value_function_callv(function, 1, &native) : NULL;
    report(context, "ports");
    if (deliver && jsc_value_is_function(deliver)) {
        p->deliver = deliver;
        p->tag = tag;
    } else if (deliver) {
        g_object_unref(deliver);
    }
    g_object_unref(native);
    if (function) g_object_unref(function);
}

static JSCValue *ports_bytes(JSCContext *context, const void *data, size_t n)
{
    JSCValue *value = jsc_value_new_typed_array(context, JSC_UINT8, n);
    size_t size = 0;
    void *bytes = value && n ? jsc_value_typed_array_get_data(value, &size) : NULL;
    if (bytes && size == n) memcpy(bytes, data, n);
    return value;
}

static int ports_message(WebKitWebPage *page, GVariant *v)
{
    if (!v || !g_variant_is_of_type(v, "(suuuusayay)")) return 0;
    const char *token = NULL, *target = NULL;
    unsigned int op = 0, id = 0, kind = 0, tag = 0;
    GVariant *data = NULL, *list = NULL;
    g_variant_get(v, "(&suuuu&s@ay@ay)", &token, &op, &id, &kind, &tag, &target, &data, &list);
    size_t dn = 0, ln = 0;
    const void *dp = g_variant_get_fixed_array(data, &dn, 1), *lp = g_variant_get_fixed_array(list, &ln, 1);
    struct ports *p = strlen(token) == TOKEN ? ports_of(page) : NULL;
    if (p) memcpy(p->token, token, TOKEN + 1);
    JSCContext *shown = p ? webkit_frame_get_js_context_for_script_world(webkit_web_page_get_main_frame(page), isolated) : NULL;
    if (p && p->deliver && jsc_value_get_context(p->deliver) == shown && (tag == 0 || tag == p->tag)) {
        JSCContext *context = jsc_value_get_context(p->deliver);
        JSCValue *deliver = g_object_ref(p->deliver);
        JSCValue *arguments[6] = {jsc_value_new_number(context, op), jsc_value_new_number(context, id),
                                  jsc_value_new_number(context, kind), jsc_value_new_string(context, target),
                                  ports_bytes(context, dp, dn), ports_bytes(context, lp, ln)};
        JSCValue *r = jsc_value_function_callv(deliver, 6, arguments);
        report(context, "ports");
        char *refused = r && jsc_value_is_string(r) ? jsc_value_to_string(r) : NULL;
        if (refused) tell_console(page, CONSOLE_WARNING, 1, webkit_web_page_get_uri(page), "", refused);
        g_free(refused);
        if (r) g_object_unref(r);
        for (int i = 0; i < 6; i++)
            if (arguments[i]) g_object_unref(arguments[i]);
        g_object_unref(deliver);
    } else if (p && op != PORTS_CLOSE) {
        uint32_t head[5] = {PORTS_DROPPED, id, PORTS_NONE, 0, (uint32_t)(ln / 4)};
        post(p->token, OP_PORT, tag, head, sizeof head, lp, ln / 4 * 4);
    }
    if (shown) g_object_unref(shown);
    g_variant_unref(data);
    g_variant_unref(list);
    return 1;
}

enum { LISTEN_MAIN = 1 };

static int config_word(const unsigned char *p, size_t n, size_t *at, uint32_t *v)
{
    if (*at > n || n - *at < sizeof *v) return 0;
    memcpy(v, p + *at, sizeof *v);
    *at += sizeof *v;
    return 1;
}

static int config_part(const unsigned char *p, size_t n, size_t *at, const char **v, size_t *vn)
{
    uint32_t k = 0;
    if (!config_word(p, n, at, &k) || k > n - *at) return 0;
    *v = (const char *)p + *at;
    *vn = k;
    *at += k;
    return 1;
}

static int rule_matches(const char *rule, size_t n, const char *origin)
{
    if (n == 1 && *rule == '*') return 1;
    const char *mark = memmem(rule, n, "://", 3);
    if (!mark || strncmp(origin, rule, (size_t)(mark - rule) + 3) != 0) return 0;
    size_t scheme = (size_t)(mark - rule), rest = n - scheme - 3;
    if (!rest) return 1;
    const char *host = mark + 3, *colon = memrchr(host, ':', rest);
    if (!colon || colon + 1 == rule + n) return 0;
    long port = 0;
    for (const char *c = colon + 1; c < rule + n; c++) {
        if (*c < '0' || *c > '9') return 0;
        port = port * 10 + (*c - '0');
    }
    size_t host_n = (size_t)(colon - host);
    const char *at = origin + scheme + 3, *end = *at == '[' ? strchr(at, ']') : at + strcspn(at, ":");
    if (!end) return 0;
    if (*at == '[') end++;
    size_t at_n = (size_t)(end - at);
    long there = *end == ':' ? strtol(end + 1, NULL, 10) : scheme == 4 ? 80 : scheme == 5 ? 443 : -1;
    if (there != port) return 0;
    if (host_n > 2 && host[0] == '*' && host[1] == '.')
        return at_n > host_n - 1 && memcmp(at + at_n - (host_n - 1), host + 1, host_n - 1) == 0;
    return at_n == host_n && memcmp(at, host, host_n) == 0;
}

static int config_rules(const unsigned char *p, size_t n, size_t *at, const char *origin)
{
    uint32_t count = 0;
    int found = 0;
    if (!config_word(p, n, at, &count)) return -1;
    for (uint32_t i = 0; i < count; i++) {
        const char *rule = NULL;
        size_t rn = 0;
        if (!config_part(p, n, at, &rule, &rn)) return -1;
        if (rule_matches(rule, rn, origin)) found = 1;
    }
    return found;
}

static void binding_gone(void *data)
{
    struct binding *b = data;
    for (struct binding **p = &bindings; *p; p = &(*p)->next) {
        if (*p != b) continue;
        *p = b->next;
        break;
    }
    if (b->frame) g_object_remove_weak_pointer(b->frame, (void **)&b->frame);
    if (b->deliver) g_object_unref(b->deliver);
    free(b);
}

static int listen_native(JSCValue *buffer, unsigned int kind, unsigned int length, void *data)
{
    struct binding *b = data;
    size_t size = 0, on = strlen(b->origin);
    void *bytes = jsc_value_is_array_buffer(buffer) ? jsc_value_array_buffer_get_data(buffer, &size) : NULL;
    char *front = b->frame && length <= size && (bytes || !length) ? malloc(4 * sizeof(uint32_t) + on) : NULL;
    if (!front) return 0;
    uint32_t head[4] = {b->id, b->flags, kind, (uint32_t)on};
    memcpy(front, head, sizeof head);
    memcpy(front + sizeof head, b->origin, on);
    int sent = post(b->token, OP_LISTEN, b->tag, front, sizeof head + on, bytes, length) != NULL;
    free(front);
    return sent;
}

static void listen_bind(JSCContext *context, JSCValue **factory, WebKitFrame *frame, const char *token, uint32_t tag,
                        uint32_t id, uint32_t flags, const char *origin, const char *name, size_t name_n)
{
    size_t on = strlen(origin);
    struct binding *b = calloc(1, sizeof *b + on + 1);
    char *text = b ? strndup(name, name_n) : NULL;
    if (text && !*factory) *factory = jsc_context_evaluate(context, listen_source, -1);
    if (!text || !*factory || !jsc_value_is_function(*factory)) {
        report(context, "listen");
        free(text);
        free(b);
        return;
    }
    b->frame = frame;
    g_object_add_weak_pointer(frame, (void **)&b->frame);
    b->tag = tag, b->id = id, b->flags = flags;
    memcpy(b->token, token, TOKEN);
    memcpy(b->origin, origin, on + 1);
    JSCValue *native = jsc_value_new_function(context, NULL, (GCallback)listen_native, b, binding_gone, TYPE_BOOLEAN, 3,
                                              jsc_value_get_type(), TYPE_UINT, TYPE_UINT);
    JSCValue *arguments[2] = {native, jsc_value_new_string(context, text)};
    JSCValue *deliver = jsc_value_function_callv(*factory, 2, arguments);
    report(context, "listen");
    if (deliver && jsc_value_is_function(deliver)) {
        b->deliver = jsc_weak_value_new(deliver);
        b->next = bindings;
        bindings = b;
    }
    if (deliver) g_object_unref(deliver);
    g_object_unref(arguments[1]);
    g_object_unref(native);
    free(text);
}

static void listen_start(WebKitWebPage *page, JSCContext *context, const char *source, size_t n)
{
    JSCValue *r = jsc_context_evaluate_with_source_uri(context, source, (ssize_t)n, NULL, 1);
    JSCException *thrown = jsc_context_get_exception(context);
    char *why = thrown ? jsc_exception_to_string(thrown) : NULL;
    if (why) tell_console(page, CONSOLE_ERROR, 1, webkit_web_page_get_uri(page), "Uncaught ", why);
    g_free(why);
    report(context, "script");
    if (r) g_object_unref(r);
}

static int initial_document(WebKitWebPage *page, WebKitFrame *frame, JSCContext *inner)
{
    const char *uri = webkit_frame_get_uri(frame), *loaded = webkit_web_page_get_uri(page);
    if (uri && *uri && strcmp(uri, "about:blank") != 0) return 0;
    if (!webkit_frame_is_main_frame(frame) || !loaded || !*loaded) return 1;
    JSCValue *opener = jsc_context_evaluate(inner, "window.opener !== null", -1);
    int opened = !opener || jsc_value_to_boolean(opener);
    jsc_context_clear_exception(inner);
    if (opener) g_object_unref(opener);
    return opened;
}

static void listen_now(WebKitWebPage *page, WebKitFrame *frame, const char *token, const unsigned char *config, size_t n)
{
    if (!frame || !token || strlen(token) != TOKEN) return;
    JSCContext *inner = webkit_frame_get_js_context_for_script_world(frame, isolated);
    JSCValue *seen = inner && !initial_document(page, frame, inner) ? jsc_context_evaluate(inner, "self.origin", -1) : NULL;
    char *origin = seen && jsc_value_is_string(seen) ? jsc_value_to_string(seen) : NULL;
    if (inner) jsc_context_clear_exception(inner);
    JSCContext *context = origin ? webkit_frame_get_js_context_for_script_world(frame, webkit_script_world_get_default()) : NULL;
    JSCValue *factory = NULL;
    uint32_t tag = 0, count = 0, flags = webkit_frame_is_main_frame(frame) ? LISTEN_MAIN : 0;
    while (!tag)
        if (getrandom(&tag, sizeof tag, 0) != sizeof tag) tag = (uint32_t)clock() ^ (uint32_t)getpid();
    size_t at = 0;
    int ok = context && config_word(config, n, &at, &count);
    for (uint32_t i = 0; ok && i < count; i++) {
        uint32_t id = 0;
        const char *name = NULL;
        size_t name_n = 0;
        int found = config_word(config, n, &at, &id) && config_part(config, n, &at, &name, &name_n)
                        ? config_rules(config, n, &at, origin)
                        : -1;
        ok = found >= 0;
        if (found > 0) listen_bind(context, &factory, frame, token, tag, id, flags, origin, name, name_n);
    }
    ok = ok && config_word(config, n, &at, &count);
    for (uint32_t i = 0; ok && i < count; i++) {
        uint32_t id = 0;
        const char *source = NULL;
        size_t source_n = 0;
        int found = config_word(config, n, &at, &id) && config_part(config, n, &at, &source, &source_n)
                        ? config_rules(config, n, &at, origin)
                        : -1;
        ok = found >= 0;
        if (found > 0) listen_start(page, context, source, source_n);
    }
    if (factory) g_object_unref(factory);
    if (context) g_object_unref(context);
    g_free(origin);
    if (seen) g_object_unref(seen);
    if (inner) g_object_unref(inner);
}

static void listen_script(const char *token, const char *config, void *data)
{
    struct slot *s = data;
    if (!s->frame || !s->page || !config) return;
    struct listening *l = g_object_get_data(s->page, listen_key);
    if (l && l->size) listen_now(s->page, s->frame, l->token, l->config, l->size);
    if (l || !*config) return;
    size_t n = 0;
    unsigned char *decoded = g_base64_decode(config, &n);
    if (decoded) listen_now(s->page, s->frame, token, decoded, n);
    g_free(decoded);
}

static int keep_listen(WebKitWebPage *page, GVariant *v)
{
    const char *token = NULL, *config = NULL;
    if (!v || !g_variant_is_of_type(v, "(ss)")) return 0;
    g_variant_get(v, "(&s&s)", &token, &config);
    size_t n = 0;
    unsigned char *decoded = *config ? g_base64_decode(config, &n) : NULL;
    struct listening *l = strlen(token) == TOKEN && (decoded || !n) ? calloc(1, sizeof *l + n) : NULL;
    if (l) {
        memcpy(l->token, token, TOKEN);
        if (n) memcpy(l->config, decoded, n);
        l->size = n;
        g_object_set_data_full(page, listen_key, l, free);
    }
    g_free(decoded);
    return l != NULL;
}

static int listen_reply(GVariant *v)
{
    if (!v || !g_variant_is_of_type(v, "(suuuay)")) return 0;
    const char *token = NULL;
    unsigned int tag = 0, id = 0, kind = 0;
    GVariant *data = NULL;
    g_variant_get(v, "(&suuu@ay)", &token, &tag, &id, &kind, &data);
    size_t n = 0;
    const void *p = g_variant_get_fixed_array(data, &n, 1);
    struct binding *b = bindings;
    while (b && (b->tag != tag || b->id != id || strcmp(b->token, token) != 0)) b = b->next;
    JSCValue *deliver = b && b->frame && b->deliver ? jsc_weak_value_get_value(b->deliver) : NULL;
    JSCContext *context = deliver ? jsc_value_get_context(deliver) : NULL;
    JSCContext *shown = deliver ? webkit_frame_get_js_context_for_script_world(b->frame, webkit_script_world_get_default()) : NULL;
    if (deliver && context == shown) {
        JSCValue *arguments[2] = {jsc_value_new_number(context, kind), ports_bytes(context, p, n)};
        JSCValue *r = jsc_value_function_callv(deliver, 2, arguments);
        report(context, "listen");
        if (r) g_object_unref(r);
        for (int i = 0; i < 2; i++)
            if (arguments[i]) g_object_unref(arguments[i]);
    }
    if (shown) g_object_unref(shown);
    if (deliver) g_object_unref(deliver);
    g_variant_unref(data);
    return 1;
}

static void news_done(struct news *n, const char *answer)
{
    if (n->limit) g_source_remove(n->limit);
    n->limit = 0;
    n->turn++;
    if (!n->asked) return;
    webkit_user_message_send_reply(n->asked, webkit_user_message_new(answer, NULL));
    g_object_unref(n->asked);
    n->asked = NULL;
}

static void news_free(void *data)
{
    struct news *n = data;
    if (n->limit) g_source_remove(n->limit);
    if (n->asked) g_object_unref(n->asked);
    free(n);
}

static int news_late(void *data)
{
    struct news *n = data;
    n->limit = 0;
    news_done(n, "late");
    return 0;
}

static void news_seen(void *data)
{
    struct heard *h = data;
    struct news *n = h->page ? g_object_get_data(h->page, news_key) : NULL;
    if (n && n->turn == h->turn) news_done(n, "seen");
}

static void heard_gone(void *data)
{
    struct heard *h = data;
    if (h->page) g_object_remove_weak_pointer(h->page, (void **)&h->page);
    free(h);
}

static void news_ask(struct news *n)
{
    unsigned int turn = ++n->turn;
    JSCContext *context = webkit_frame_get_js_context_for_script_world(webkit_web_page_get_main_frame(n->page), isolated);
    JSCValue *function = context ? jsc_context_evaluate(context, news_source, -1) : NULL;
    struct heard *h = function && jsc_value_is_function(function) ? calloc(1, sizeof *h) : NULL;
    int sent = h != NULL;
    if (h) {
        *h = (struct heard){n->page, turn};
        g_object_add_weak_pointer(n->page, (void **)&h->page);
        JSCValue *seen = jsc_value_new_function(context, NULL, (GCallback)news_seen, h, heard_gone, TYPE_NONE, 0);
        JSCValue *r = jsc_value_function_callv(function, 1, &seen);
        sent = !jsc_context_get_exception(context);
        if (r) g_object_unref(r);
        g_object_unref(seen);
    }
    if (context) report(context, "news");
    if (function) g_object_unref(function);
    if (context) g_object_unref(context);
    if (!sent && n->turn == turn) news_done(n, "unknown");
}

static int news(WebKitWebPage *page, WebKitUserMessage *m)
{
    struct news *n = g_object_get_data(page, news_key);
    if (!n) {
        if (!(n = calloc(1, sizeof *n))) return 0;
        n->page = page;
        g_object_set_data_full(page, news_key, n, news_free);
    }
    news_done(n, "replaced");
    n->asked = g_object_ref(m);
    n->limit = g_timeout_add(NEWS_MS, news_late, n);
    news_ask(n);
    return 1;
}

static struct slot *new_slot(WebKitWebPage *page, WebKitFrame *frame)
{
    struct slot *s = calloc(1, sizeof *s);
    if (!s) return NULL;
    s->frame = frame;
    s->page = page;
    g_object_add_weak_pointer(frame, &s->frame);
    g_object_add_weak_pointer(page, (void **)&s->page);
    return s;
}

static void cleared(WebKitScriptWorld *world, WebKitWebPage *page, WebKitFrame *frame, void *data)
{
    (void)data;
    JSCContext *context = webkit_frame_get_js_context_for_script_world(frame, world);
    struct slot *s = calloc(1, sizeof *s);
    void **near = calloc(1, sizeof *near);
    if (!context || !s || !near) {
        free(s);
        free(near);
        if (context) g_object_unref(context);
        return;
    }
    s->frame = frame;
    s->page = page;
    g_object_add_weak_pointer(frame, &s->frame);
    g_object_add_weak_pointer(page, (void **)&s->page);
    *near = page;
    g_object_add_weak_pointer(page, near);
    JSCValue *function = jsc_value_new_function(context, "nepantlaAttach", (GCallback)attach, s, slot_gone, TYPE_NONE, 2,
                                                TYPE_STRING, TYPE_STRING);
    jsc_context_set_value(context, "nepantlaAttach", function);
    g_object_unref(function);
    struct slot *heard = new_slot(page, frame);
    if (heard) {
        function = jsc_value_new_function(context, "nepantlaListen", (GCallback)listen_script, heard, slot_gone, TYPE_NONE, 2,
                                          TYPE_STRING, TYPE_STRING);
        jsc_context_set_value(context, "nepantlaListen", function);
        g_object_unref(function);
    }
    JSCValue *tell = jsc_value_new_function(context, NULL, (GCallback)moved, near, near_gone, TYPE_NONE, 0);
    function = jsc_context_evaluate(context, moved_source, -1);
    JSCValue *r = function && jsc_value_is_function(function) ? jsc_value_function_callv(function, 1, &tell) : NULL;
    report(context, "history");
    if (r) g_object_unref(r);
    if (function) g_object_unref(function);
    g_object_unref(tell);
    if (webkit_frame_is_main_frame(frame)) {
        attach_ports(page, context);
        JSCValue *seen = view_of(page, context);
        if (seen) g_object_unref(seen);
        struct news *n = g_object_get_data(page, news_key);
        if (n && n->asked) news_ask(n);
    } else {
        take_view(page, context);
    }
    take_picks(page, context, 0);
    take_hits(page, context, HIT_WATCH, 0, 0);
    g_object_unref(context);
    take_console(page, frame);
    struct own *own = g_object_get_data(page, "nepantla-own");
    if (own) attach_now(s, own->token, own->list);
}

static JSCValue *apart(WebKitFrame *frame, const char *source, JSCValue *value, const char *what)
{
    JSCContext *context = webkit_frame_get_js_context_for_script_world(frame, isolated);
    if (!context) return NULL;
    JSCValue *function = jsc_context_evaluate(context, source, -1);
    JSCValue *r = function && jsc_value_is_function(function) ? jsc_value_function_callv(function, 1, &value) : NULL;
    if (jsc_context_get_exception(context) && r) {
        g_object_unref(r);
        r = NULL;
    }
    report(context, what);
    if (function) g_object_unref(function);
    g_object_unref(context);
    return r;
}

static struct record {
    uint32_t *answered;
    int open;
    struct record *next;
} *records;

static void record_ends(void *data)
{
    struct record *r = data, **at = &records;
    while (*at != r) at = &(*at)->next;
    *at = r->next;
    munmap(r->answered, sizeof *r->answered);
    close(r->open);
    free(r);
}

/// Shares with the worker the number of the last script this page answered; the pipe closes when the page or its process ends.
static void record_starts(WebKitWebProcessExtension *extension, WebKitWebPage *page)
{
    int ends[2], file = memfd_create(record_key, MFD_CLOEXEC);
    struct record *r = calloc(1, sizeof *r);
    void *shared = r && file >= 0 && ftruncate(file, sizeof *r->answered) == 0
                       ? mmap(NULL, sizeof *r->answered, PROT_READ | PROT_WRITE, MAP_SHARED, file, 0)
                       : MAP_FAILED;
    if (shared == MAP_FAILED || pipe2(ends, O_CLOEXEC) != 0) {
        if (shared != MAP_FAILED) munmap(shared, sizeof *r->answered);
        if (file >= 0) close(file);
        free(r);
        return;
    }
    *r = (struct record){shared, ends[1], records};
    records = r;
    g_object_set_data_full(page, record_key, r, record_ends);
    GUnixFDList *list = g_unix_fd_list_new();
    if (g_unix_fd_list_append(list, file, NULL) == 0 && g_unix_fd_list_append(list, ends[0], NULL) == 1)
        webkit_web_process_extension_send_message_to_context(
            extension, webkit_user_message_new_with_fd_list(record_key, g_variant_new("t", webkit_web_page_get_id(page)), list), NULL, NULL, NULL);
    g_object_unref(list);
    close(file);
    close(ends[0]);
}

static int evaluate(WebKitWebPage *page, const char *token, uint32_t id, int replace, const char *script)
{
    WebKitFrame *frame = webkit_web_page_get_main_frame(page);
    JSCContext *context =
        frame ? webkit_frame_get_js_context_for_script_world(frame, webkit_script_world_get_default()) : NULL;
    if (!context) return 0;
    evaluating++;
    JSCValue *value = jsc_context_evaluate_with_source_uri(context, script, -1, NULL, 1);
    evaluating--;
    JSCException *thrown = jsc_context_get_exception(context);
    int failed = thrown != NULL;
    char *why = thrown ? jsc_exception_to_string(thrown) : NULL;
    if (why) tell_console(page, CONSOLE_ERROR, 1, webkit_web_page_get_uri(page), "Uncaught ", why);
    g_free(why);
    report(context, "evaluate");
    if (replace && value && !failed && jsc_value_is_string(value)) {
        JSCValue *r = apart(frame, replace_source, value, "replace");
        if (r) g_object_unref(r);
    }
    GBytes *bytes = NULL;
    if (value && !failed && id) {
        JSCValue *text = apart(frame, json_source, value, "result");
        if (text && jsc_value_is_string(text)) bytes = jsc_value_to_string_as_bytes(text);
        if (text) g_object_unref(text);
    }
    int sent = 1;
    if (id) {
        size_t n = 0;
        const void *p = bytes ? g_bytes_get_data(bytes, &n) : NULL;
        uint32_t head[2] = {id, bytes != NULL};
        if (n > MAX_FRAME - sizeof head) p = NULL, n = 0, head[1] = 0;
        sent = post(token, OP_RESULT, 0, head, sizeof head, p, n) != NULL;
        struct record *r = sent ? g_object_get_data(page, record_key) : NULL;
        if (r) __atomic_store_n(r->answered, id, __ATOMIC_RELEASE);
    }
    if (bytes) g_bytes_unref(bytes);
    if (value) g_object_unref(value);
    g_object_unref(context);
    return sent;
}

static int place(WebKitWebPage *page, const char *uri, uint32_t flags)
{
    WebKitFrame *frame = webkit_web_page_get_main_frame(page);
    JSCContext *context = frame ? webkit_frame_get_js_context_for_script_world(frame, isolated) : NULL;
    JSCValue *function = context ? jsc_context_evaluate(context, place_source, -1) : NULL;
    int found = ALONE;
    if (function && jsc_value_is_function(function)) {
        JSCValue *arguments[2] = {jsc_value_new_string(context, uri), jsc_value_new_boolean(context, (flags & NAVF_CLICKED) != 0)};
        JSCValue *r = jsc_value_function_callv(function, 2, arguments);
        found = r ? jsc_value_to_int32(r) : FRAMES;
        report(context, "place");
        if (r) g_object_unref(r);
        g_object_unref(arguments[0]);
        g_object_unref(arguments[1]);
    }
    if (function) g_object_unref(function);
    if (context) g_object_unref(context);
    return found >= ALONE && found <= SAVED ? found : FRAMES;
}

static void forget_question(void)
{
    free(question.uri);
    question = (struct question){0};
}

static int where(WebKitWebPage *page, WebKitUserMessage *m, GVariant *v)
{
    unsigned int flags = 0, wait = 0;
    const char *token = NULL, *uri = NULL;
    if (!v || !g_variant_is_of_type(v, "(uuss)")) return 0;
    g_variant_get(v, "(uu&s&s)", &flags, &wait, &token, &uri);
    static const char *const answers[] = {"alone", "frames", "in-frame", "orphan", "orphan-frames", "saved"};
    int found = place(page, uri, flags);
    forget_question();
    if (wait && found != ALONE && found != ORPHAN && found != SAVED && strlen(token) == TOKEN && (question.uri = strdup(uri))) {
        question.page = page;
        question.flags = flags & ~(uint32_t)NAVF_CLICKED;
        memcpy(question.token, token, TOKEN);
    }
    webkit_user_message_send_reply(m, webkit_user_message_new(answers[found], NULL));
    return 1;
}

static int is_main(WebKitWebPage *page, const char *uri)
{
    const char *current = webkit_web_page_get_uri(page);
    return current && strcmp(uri, current) == 0;
}

static uint8_t ask_worker(WebKitWebPage *page, const char *uri, uint32_t flags, uint8_t otherwise)
{
    struct {
        uint32_t size, flags;
        uint64_t page;
    } head = {(uint32_t)strlen(uri), flags, webkit_web_page_get_id(page)};
    for (int attempt = 0; attempt < 2; attempt++) {
        if (files < 0) {
            struct sockaddr_un a = address;
            strcpy(strrchr(a.sun_path, '/') + 1, "file.sock"); // next to page.sock
            files = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
            if (files < 0) break;
            if (connect(files, (struct sockaddr *)&a, sizeof a) != 0) attempt = 2;
        }
        struct iovec v[2] = {{&head, sizeof head}, {(void *)uri, head.size}};
        uint8_t answer = 0;
        if (attempt < 2 && write_all(files, v, 2) == 0 && read_all(files, &answer, 1) == 0) return answer;
        close(files);
        files = -1;
    }
    return otherwise;
}

static int file_refused(WebKitWebPage *page, const char *uri)
{
    return ask_worker(page, uri, is_main(page, uri) ? MARK_MAIN : 0, 1);
}

static int is_unknown(const char *uri)
{
    static const char *const own[] = {"http:", "https:", "ws:", "wss:", "file:", "data:", "blob:", "about:", "content:", "javascript:"};
    if (strncmp(uri, "nepantla-", 9) == 0 || strncmp(uri, "webkit", 6) == 0) return 0;
    for (size_t i = 0; i < sizeof own / sizeof *own; i++)
        if (strncasecmp(uri, own[i], strcspn(uri, ":") + 1) == 0) return 0;
    return 1;
}

static int is_other(WebKitWebPage *page, const char *uri)
{
    const char *current = webkit_web_page_get_uri(page);
    return is_unknown(uri) && !is_main(page, uri) && !(current && strncasecmp(uri, current, strcspn(uri, ":") + 1) == 0);
}

// Before loading a sound or a video, WebKit shows its address alone: every other request has headers. They can only be
// read while the address is an http one.
static int is_played(WebKitURIRequest *request, const char *uri)
{
    webkit_uri_request_set_uri(request, "http://localhost/");
    SoupMessageHeaders *h = webkit_uri_request_get_http_headers(request);
    int alone = h && !soup_message_headers_get_one(h, "Accept");
    webkit_uri_request_set_uri(request, uri);
    return alone;
}

enum { HELD = 1, QUIET = 2 };

static const char agent_mark[] = " Nepantla";
enum { DIGITS = 16, MARK = sizeof agent_mark - 1, SIGN = MARK + 1 + DIGITS, SHA256 = 2, PAGE_DIGITS = 21, SHARED = 2 };

static int is_sign(const char *text, size_t n)
{
    if (n == SIGN - 1 ? strncmp(text, agent_mark + 1, MARK - 1) != 0 : n < SIGN || strncmp(text += n - SIGN, agent_mark, MARK) != 0) return 0;
    text += n < SIGN ? MARK - 1 : MARK;
    return *text && strchr("fpq", *text) && strspn(text + 1, "0123456789abcdef") >= DIGITS;
}

static size_t bare(const char *agent)
{
    size_t n = strlen(agent);
    while (is_sign(agent, n)) n -= n < SIGN ? n : SIGN;
    return n;
}

static void sign(char out[SIGN + 1], char kind, const char *uri, uint64_t page)
{
    const char *place = strstr(uri, "://"), *user;
    place = place ? place + 3 : uri;
    size_t host = strcspn(place, "/?#"), key = strlen(signing), n = key + 2;
    if ((user = memrchr(place, '@', host))) host -= (size_t)(user + 1 - place), place = user + 1;
    char *text = malloc(2 * key + strlen(place) + PAGE_DIGITS + 5), *sum = NULL;
    if (text) {
        snprintf(text, n + 1, "%s\n%c", signing, kind);
        for (size_t i = 0; place[i] && place[i] != '#'; i++) {
            unsigned int coded = 0;
            int is = place[i] == '%' && isxdigit((unsigned char)place[i + 1]) && isxdigit((unsigned char)place[i + 2]);
            if (is) sscanf(place + i + 1, "%2x", &coded);
            text[n++] = is ? (char)coded : i < host ? (char)tolower((unsigned char)place[i]) : place[i];
            if (is) i += 2;
        }
        if (kind == 'q') n += (size_t)sprintf(text + n, "\n%llu", (unsigned long long)page);
        text[n++] = '\n';
        memcpy(text + n, signing, key);
        sum = g_compute_checksum_for_data(SHA256, (unsigned char *)text, n + key);
    }
    snprintf(out, SIGN + 1, "%s%c%.*s", agent_mark, kind, DIGITS, sum ? sum : "0000000000000000");
    g_free(sum);
    free(text);
}

static int unsafe_value(const char *name, const char *value)
{
    static const char words[] = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz *,-.;=";
    if (strlen(value) > 128) return 1;
    if (strcasecmp(name, "Accept") != 0) return value[strspn(value, words)] != 0;
    for (; *value; value++)
        if (((unsigned char)*value < 32 && *value != '\t') || strchr("\"():<>?@[\\]{}\177", *value)) return 1;
    return 0;
}

static char *read_global(WebKitWebPage *page, const char *object, const char *field)
{
    JSCContext *context = webkit_frame_get_js_context_for_script_world(webkit_web_page_get_main_frame(page), isolated);
    JSCValue *place = context ? jsc_context_get_value(context, object) : NULL;
    JSCValue *address = place && jsc_value_is_object(place) ? jsc_value_object_get_property(place, field) : NULL;
    char *text = address && jsc_value_is_string(address) ? jsc_value_to_string(address) : NULL;
    if (address) g_object_unref(address);
    if (place) g_object_unref(place);
    if (context) g_object_unref(context);
    return text;
}

static char *site(const char *uri)
{
    const char *host = uri ? strstr(uri, "://") : NULL;
    if (!host) return NULL;
    host += 3;
    const char *user = memrchr(host, '@', strcspn(host, "/?#"));
    if (user) host = user + 1;
    char *name = strndup(host, *host == '[' ? strcspn(host, "]") : strcspn(host, ":/?#"));
    size_t n = name ? strlen(name) : 0;
    while (n && name[n - 1] == '.') name[--n] = 0;
    for (size_t i = 0; i < n; i++) name[i] = (char)tolower((unsigned char)name[i]);
    const char *base = n && *name != '[' ? soup_tld_get_base_domain(name, NULL) : NULL;
    if (base) memmove(name, base, strlen(base) + 1);
    if (n) return name;
    free(name);
    return NULL;
}

static int crosses(WebKitWebPage *page, const char *uri)
{
    char *read = read_global(page, "location", "href");
    char *top = site(read ? read : webkit_web_page_get_uri(page)), *to = site(uri);
    int other = !top || !to || strcmp(top, to) != 0;
    g_free(read);
    free(top);
    free(to);
    return other;
}

static void keep_third(WebKitWebPage *page, uint32_t now)
{
    g_object_set_data_full(page, third_key, now & NO_THIRD ? NULL : accepts, NULL);
}

static int refuses_third(WebKitWebPage *page)
{
    return !g_object_get_data(page, third_key);
}

static int cookies_refused(void *data)
{
    void **page = data;
    return !*page || refuses_third(*page);
}

static void hide_cookies(WebKitScriptWorld *world, WebKitWebPage *page, WebKitFrame *frame, void *data)
{
    (void)data;
    if (webkit_frame_is_main_frame(frame)) return;
    JSCContext *context = webkit_frame_get_js_context_for_script_world(frame, world);
    JSCValue *line = context ? jsc_context_evaluate(context, "[self.origin].concat(Array.from(location.ancestorOrigins)).join('\\n')", -1) : NULL;
    char *all = line && jsc_value_is_string(line) ? jsc_value_to_string(line) : NULL, *rest = all;
    char *own = site(strsep(&rest, "\n"));
    int third = 0;
    for (const char *above; own && !third && (above = strsep(&rest, "\n"));) {
        char *other = site(above);
        third = !other || strcmp(own, other) != 0;
        free(other);
    }
    JSCValue *function = third ? jsc_context_evaluate(context, cookies_source, -1) : NULL;
    void **near = function && jsc_value_is_function(function) ? calloc(1, sizeof *near) : NULL;
    if (near) {
        *near = page;
        g_object_add_weak_pointer(page, near);
        JSCValue *refuses = jsc_value_new_function(context, NULL, (GCallback)cookies_refused, near, near_gone, TYPE_BOOLEAN, 0);
        JSCValue *r = jsc_value_function_callv(function, 1, &refuses);
        if (r) g_object_unref(r);
        g_object_unref(refuses);
    }
    if (context) report(context, "cookies");
    if (function) g_object_unref(function);
    free(own);
    g_free(all);
    if (line) g_object_unref(line);
    if (context) g_object_unref(context);
}

static int asks_first(WebKitWebPage *page, WebKitURIRequest *request, SoupMessageHeaders *h)
{
    static const char *const usual[] = {"Referer", "Origin", "User-Agent", "Cache-Control", "Pragma", "If-None-Match", "If-Modified-Since",
                                        "Accept-Encoding", "Upgrade-Insecure-Requests"};
    static const char *const checked[] = {"Accept", "Accept-Language", "Content-Language"};
    const char *method = webkit_uri_request_get_http_method(request), *name, *value;
    if (method && strcmp(method, "GET") != 0 && strcmp(method, "HEAD") != 0) return 1;
    char *known = read_global(page, "navigator", "userAgent");
    int other = !known || strcmp(soup_message_headers_get_one(h, "User-Agent"), known) != 0;
    g_free(known);
    if (other) return 1;
    SoupMessageHeadersIter all;
    soup_message_headers_iter_init(&all, h);
    while (soup_message_headers_iter_next(&all, &name, &value)) {
        size_t i = 0, u = 0;
        while (i < sizeof checked / sizeof *checked && strcasecmp(name, checked[i]) != 0) i++;
        while (u < sizeof usual / sizeof *usual && strcasecmp(name, usual[u]) != 0) u++;
        if (i < sizeof checked / sizeof *checked ? unsafe_value(name, value) : u == sizeof usual / sizeof *usual && strncasecmp(name, "Sec-", 4) != 0) return 1;
    }
    return 0;
}

static int leaves(const char *uri, const char *origin)
{
    size_t n = strlen(origin);
    return strncasecmp(uri, origin, n) != 0 || (uri[n] && !strchr("/?#", uri[n]));
}

static void announce(WebKitWebPage *page, WebKitURIRequest *request, SoupMessageHeaders *h, const char *what, size_t length, int barred)
{
    static const char *const kinds[] = {"script", "style", "image", "font", "empty", "report"};
    const size_t files = 4, all = sizeof kinds / sizeof *kinds;
    size_t i = 0;
    while (i < all && (strlen(kinds[i]) != length || strncmp(what, kinds[i], length) != 0)) i++;
    const char *origin = soup_message_headers_get_one(h, "Origin"), *agent = soup_message_headers_get_one(h, "User-Agent");
    const char *uri = webkit_uri_request_get_uri(request);
    if (!agent || !*signing || (i == all && (length || !origin))) return;
    int away = i >= files && origin && leaves(uri, origin);
    int shared = away && ask_worker(page, uri, ASK_FIRST | (barred ? MARK_NO_NETWORK : 0), 0) == SHARED;
    if (!shared && !(traffic & SIGNED) && !(away && asks_first(page, request, h))) return;
    char with[SIGN + 1];
    sign(with, i < files ? 'f' : shared ? 'q' : 'p', uri, webkit_web_page_get_id(page));
    char *whole = NULL;
    if (asprintf(&whole, "%.*s%s", (int)bare(agent), agent, with) < 0) return;
    soup_message_headers_replace(h, "User-Agent", whole);
    free(whole);
}

static int is_local(const char *host)
{
    const char *user = memrchr(host, '@', strcspn(host, "/?#"));
    if (user) host = user + 1;
    size_t n = strcspn(host, ":/?#");
    int a = 0, b = 0, c = 0, end = 0;
    if (strncmp(host, "[::1]", 5) == 0) return strchr(":/?#", host[5]) != NULL;
    if (n == 9 && strncasecmp(host, "localhost", 9) == 0) return 1;
    if (n > 10 && strncasecmp(host + n - 10, ".localhost", 10) == 0) return 1;
    return sscanf(host, "127.%3d.%3d.%3d%n", &a, &b, &c, &end) == 3 && (size_t)end == n;
}

static int plain(const char *uri, SoupMessageHeaders *h)
{
    static const char *const only_secure[] = {"Sec-Fetch-Dest", "Sec-Fetch-Mode", "Sec-Fetch-Site", "Sec-Fetch-User"};
    if (strncasecmp(uri, "http://", 7) != 0 || is_local(uri + 7)) return 0;
    const char *as = soup_message_headers_get_one(h, only_secure[0]);
    if (as && strncmp(as, "serviceworker", 13) == 0) return 1;
    for (size_t i = 0; i < sizeof only_secure / sizeof *only_secure; i++) soup_message_headers_remove(h, only_secure[i]);
    return 0;
}

static char *refusal(const char *top, int top_length, const char *url, int length)
{
    int socket = strncmp(url, "ws:", 3) == 0;
    char *text = NULL;
    int n = asprintf(&text, "Mixed Content: The page at '%.*s' was loaded over HTTPS, but %s '%.*s'. This request has been blocked; %s",
                     top_length, top, socket ? "attempted to connect to the insecure WebSocket endpoint" : "requested an insecure resource",
                     length, url, socket ? "this endpoint must be available over WSS." : "the content must be served over HTTPS.");
    return n < 0 ? NULL : text;
}

static int passive_barred(WebKitWebPage *page, const char *top, const char *uri, const char *as, size_t n)
{
    const char *host = uri + 7;
    int track = strncmp(as, "track", n) == 0, about = strncmp(top, "about:", 6) == 0;
    if (!about && strncmp(top, "https:", 6) != 0 && strncmp(top, "blob:https:", 11) != 0) return 0;
    if (about && !(traffic & ABOUT_MEDIA)) return 0;
    if (!(traffic & ANY_MEDIA)) {
        uint8_t told = ask_worker(page, "", ASK_MIXED, NOT_TOLD);
        uint32_t now = (uint32_t)told * STRICT_MEDIA & MEDIA;
        if (told == NOT_TOLD) return 1;
        if (!(now & ANY_MEDIA)) return 0;
        traffic = (traffic & ~(uint32_t)MEDIA) | now;
        if (about && !(traffic & ABOUT_MEDIA)) return 0;
    }
    uint32_t mode = traffic & ANY_MEDIA;
    if (mode == ANY_MEDIA) return 0;
    const char *user = memrchr(host, '@', strcspn(host, "/?#"));
    if (user) host = user + 1;
    return mode != NAMED_MEDIA || track || *host == '[' || strspn(host, "0123456789.") == strcspn(host, ":/?#");
}

static int passive_refused(WebKitWebPage *page, const char *uri, SoupMessageHeaders *h, int redirected)
{
    const char *as = soup_message_headers_get_one(h, "Sec-Fetch-Dest");
    size_t n = as ? strcspn(as, ";") : 0;
    if ((traffic & ANY_MEDIA) == ANY_MEDIA || n != 5 || strncasecmp(uri, "http://", 7) != 0 || is_local(uri + 7)) return 0;
    if (strncmp(as, "track", n) != 0 && strncmp(as, "audio", n) != 0 && strncmp(as, "video", n) != 0 && strncmp(as, "image", n) != 0) return 0;
    char *read = read_global(page, "location", "href");
    const char *top = read ? read : webkit_web_page_get_uri(page);
    if (!top || !passive_barred(page, top, uri, as, n)) {
        g_free(read);
        return 0;
    }
    char *text = refusal(top, (int)strlen(top), uri, (int)strlen(uri));
    if (text) tell_console(page, CONSOLE_ERROR, 1, top, "", text);
    free(text);
    g_free(read);
    refused_after = redirected;
    return 1;
}

static int adapt(WebKitWebPage *page, WebKitURIRequest *request, int redirected)
{
    const char *uri = webkit_uri_request_get_uri(request);
    SoupMessageHeaders *h = webkit_uri_request_get_http_headers(request);
    if (uri && strncasecmp(uri, "file:", 5) == 0) {
        static char *last;
        static uint64_t from;
        static struct timespec when;
        struct timespec now;
        clock_gettime(CLOCK_MONOTONIC, &now);
        uint64_t id = webkit_web_page_get_id(page);
        if (is_main(page, uri)) free(last), last = NULL;
        double passed = (double)(now.tv_sec - when.tv_sec) + (double)(now.tv_nsec - when.tv_nsec) / 1e9;
        if (last && from == id && passed < 0.3 && strcmp(last, uri) == 0) return QUIET;
        if (!file_refused(page, uri)) return 0;
        free(last);
        last = strdup(uri);
        from = id;
        when = now;
        return HELD;
    }
    int content = uri && strncasecmp(uri, "content:", 8) == 0;
    if (content || (uri && (traffic & ASKS) && is_unknown(uri))) {
        int played = is_played(request, uri), through = played ? !content : is_other(page, uri);
        size_t n = strlen(uri) + sizeof other_scheme;
        char *address = malloc(n);
        if (address) snprintf(address, n, "%s%s", through ? other_scheme : "", uri);
        int refused = !address || (played && ask_worker(page, address, ASK_PLAY, 1));
        if (through && !refused) webkit_uri_request_set_uri(request, address);
        free(address);
        return refused ? QUIET : 0;
    }
    if (!uri || !h || strncasecmp(uri, "http", 4) != 0) return 0;
    const char *kind = soup_message_headers_get_one(h, purpose);
    int whole = kind && strcspn(kind, ";") == 8 && strncmp(kind, "document", 8) == 0;
    if (passive_refused(page, uri, h, redirected) || plain(uri, h)) {
        webkit_uri_request_set_uri(request, nowhere);
        return 0;
    }
    const char *referrer = soup_message_headers_get_one(h, "Referer");
    if (referrer && strcmp(referrer, post_mark) == 0) {
        int first = !g_object_get_data(page, post_tried);
        g_object_set_data_full(page, post_tried, first ? page : NULL, NULL);
        soup_message_headers_remove(h, "Referer");
        if (first) {
            webkit_uri_request_set_uri(request, nowhere);
            return 0;
        }
    }
    uint32_t mode = traffic & CACHE_MODES;
    if (mode & CACHE_ELSE_NETWORK) {
        soup_message_headers_remove(h, "If-None-Match");
        soup_message_headers_remove(h, "If-Modified-Since");
    }
    if (traffic & NO_STORE) soup_message_headers_replace(h, "Cache-Control", "no-cache, no-store");
    else if (mode) soup_message_headers_replace(h, "Cache-Control", mode == NO_CACHE ? "no-cache" : "max-stale");
    int first = is_main(page, uri), own = own_page && first;
    if (own) own_page = 0;
    if (traffic & TAGGED) {
        const char *given = soup_message_headers_get_one(h, purpose);
        size_t kept = given ? strcspn(given, ";") : 0;
        char value[sizeof secret + 72];
        int barred = traffic & NO_LOADS || mode == CACHE_ONLY;
        if (!first) announce(page, request, h, given, kept, barred);
        int third = refuses_third(page) && !first && !whole && crosses(page, uri);
        int flags = (first ? MARK_MAIN : 0) | (redirected ? MARK_REDIRECTED : 0) | (barred ? MARK_NO_NETWORK : 0) | (third ? MARK_THIRD_PARTY : 0);
        snprintf(value, sizeof value, "%.*s;%s %llu %d", kept > 24 ? 24 : (int)kept, given ? given : "", secret,
                 (unsigned long long)webkit_web_page_get_id(page), flags);
        soup_message_headers_replace(h, purpose, value);
        return 0;
    }
    return !own && (traffic & NO_LOADS);
}

static void blocked(WebKitWebPage *page, const char *what, const char *uri)
{
    webkit_web_page_send_message_to_view(page, webkit_user_message_new(what, g_variant_new("s", uri)), NULL, NULL, NULL);
}

static int send_request(WebKitWebPage *page, WebKitURIRequest *request, void *redirected, void *data)
{
    (void)data;
    int held = adapt(page, request, redirected != NULL);
    const char *uri = webkit_uri_request_get_uri(request), *current = webkit_web_page_get_uri(page);
    int asked = question.uri && question.page == page && uri && current && strcmp(uri, question.uri) == 0 && strcmp(current, uri) == 0;
    int main_file = held && !asked && is_main(page, uri) && strncasecmp(uri, "file:", 5) == 0;
    if (held == HELD && !asked && !main_file) blocked(page, "nepantla-blocked", uri);
    if (main_file) {
        blocked(page, "nepantla-blocked-page", uri);
        webkit_uri_request_set_uri(request, nowhere);
        return 0;
    }
    if (!asked) return held != 0;
    struct peer *p = post(question.token, OP_NAV, 0, &question.flags, sizeof question.flags, uri, strlen(uri));
    forget_question();
    uint32_t n = 0;
    uint8_t stop = 0;
    if (p && (read_all(p->fd, &n, sizeof n) != 0 || n != 1 || read_all(p->fd, &stop, 1) != 0)) drop_peer(p), stop = 0;
    if (held && !stop) blocked(page, "nepantla-blocked-page", uri);
    if (stop || held) webkit_uri_request_set_uri(request, nowhere);
    return 0;
}

static char *mixed(int from, const char *text)
{
    const char *head = from == CONSOLE_SECURITY ? "[blocked] The page at " : "Content blocker prevented frame displaying ";
    const char *middle = from == CONSOLE_SECURITY ? " requested insecure content from " : " from loading a resource from ";
    if ((from != CONSOLE_SECURITY && from != CONSOLE_OTHER) || strncmp(text, head, strlen(head)) != 0) return NULL;
    const char *top = text + strlen(head), *between = strstr(top, middle);
    if (!between || strncmp(top, "https:", 6) != 0) return NULL;
    const char *url = between + strlen(middle);
    const char *end = from == CONSOLE_SECURITY ? strstr(url, ". This content was blocked") : url + strlen(url);
    if (!end || (strncmp(url, "ws:", 3) != 0 && strncmp(url, "http:", 5) != 0)) return NULL;
    return refusal(top, (int)(between - top), url, (int)(end - url));
}

static void console(WebKitWebPage *page, WebKitConsoleMessage *c, void *data)
{
    (void)data;
    static const char rejected[] = "Unhandled Promise Rejection: ", not_http[] = "Redirection to URL with a scheme that is not HTTP";
    const char *text = webkit_console_message_get_text(c), *source = webkit_console_message_get_source_id(c), *before = "";
    int from = webkit_console_message_get_source(c), level = webkit_console_message_get_level(c);
    if (looking || from == CONSOLE_NETWORK || !text || !*text) return;
    if (refused_after && strncmp(text, not_http, sizeof not_http - 1) == 0) {
        refused_after = 0;
        return;
    }
    if (from == CONSOLE_SCRIPT && level == CONSOLE_ERROR) {
        int promise = strncmp(text, rejected, sizeof rejected - 1) == 0;
        text += promise ? sizeof rejected - 1 : 0;
        before = promise ? "Uncaught (in promise) " : "Uncaught ";
    }
    if (!source || strcmp(source, "undefined") == 0) source = "";
    if (*before && !*source) source = webkit_web_page_get_uri(page);
    char *as = mixed(from, text);
    tell_console(page, as ? CONSOLE_ERROR : (unsigned int)level, webkit_console_message_get_line(c), source, before, as ? as : text);
    free(as);
}

static void loaded(WebKitWebPage *page, void *data)
{
    (void)data;
    JSCContext *context = webkit_frame_get_js_context_for_script_world(webkit_web_page_get_main_frame(page), isolated);
    JSCValue *title = context ? jsc_context_evaluate(context, "document.title", -1) : NULL;
    char *text = title && jsc_value_is_string(title) ? jsc_value_to_string(title) : NULL;
    if (context) jsc_context_clear_exception(context);
    webkit_web_page_send_message_to_view(page, webkit_user_message_new("nepantla-title", g_variant_new("s", text ? text : "")),
                                         NULL, NULL, NULL);
    g_free(text);
    if (title) g_object_unref(title);
    JSCValue *touch = context ? jsc_context_evaluate(context, touch_source, -1) : NULL;
    char *list = touch && jsc_value_is_string(touch) ? jsc_value_to_string(touch) : NULL;
    if (context) jsc_context_clear_exception(context);
    if (list && *list)
        webkit_web_page_send_message_to_view(page, webkit_user_message_new("nepantla-touch", g_variant_new("s", list)), NULL, NULL,
                                             NULL);
    g_free(list);
    if (touch) g_object_unref(touch);
    take_hits(page, context, HIT_WATCH, 0, 0);
    if (context) g_object_unref(context);
}

static int keep_own(WebKitWebPage *page, GVariant *v)
{
    const char *token = NULL, *list = NULL;
    if (!v || !g_variant_is_of_type(v, "(ss)")) return 0;
    g_variant_get(v, "(&s&s)", &token, &list);
    size_t n = strlen(list) + 1;
    struct own *own = strlen(token) == TOKEN ? calloc(1, sizeof *own + n) : NULL;
    if (!own) return 0;
    memcpy(own->token, token, TOKEN);
    memcpy(own->list, list, n);
    g_object_set_data_full(page, "nepantla-own", own, free);
    return 1;
}

static int away(WebKitWebPage *page, GVariant *v)
{
    unsigned int leaves = 0;
    if (!v || !g_variant_is_of_type(v, "(u)")) return 0;
    g_variant_get(v, "(u)", &leaves);
    JSCContext *context = webkit_frame_get_js_context_for_script_world(webkit_web_page_get_main_frame(page), isolated);
    JSCValue *function = context ? jsc_context_evaluate(context, away_source, -1) : NULL;
    JSCValue *given = context ? jsc_value_new_boolean(context, leaves != 0) : NULL;
    JSCValue *r = function && jsc_value_is_function(function) ? jsc_value_function_callv(function, 1, &given) : NULL;
    if (context) report(context, "away");
    if (r) g_object_unref(r);
    if (given) g_object_unref(given);
    if (function) g_object_unref(function);
    if (context) g_object_unref(context);
    return 1;
}

static int within(WebKitWebPage *page, WebKitUserMessage *m)
{
    JSCContext *context = webkit_frame_get_js_context_for_script_world(webkit_web_page_get_main_frame(page), isolated);
    JSCValue *r = context ? jsc_context_evaluate(context, within_source, -1) : NULL;
    int went = r && jsc_value_to_boolean(r);
    if (context) report(context, "within");
    if (r) g_object_unref(r);
    if (context) g_object_unref(context);
    webkit_user_message_send_reply(m, webkit_user_message_new(went ? "went" : "refused", NULL));
    return 1;
}

static int message(WebKitWebPage *page, WebKitUserMessage *m, void *data)
{
    (void)data;
    GVariant *v = webkit_user_message_get_parameters(m);
    const char *name = webkit_user_message_get_name(m);
    if (strcmp(name, "nepantla-where") == 0) return where(page, m, v);
    if (strcmp(name, "nepantla-news") == 0) return news(page, m);
    if (strcmp(name, "nepantla-own") == 0) return keep_own(page, v);
    if (strcmp(name, "nepantla-port") == 0) return ports_message(page, v);
    if (strcmp(name, "nepantla-away") == 0) return away(page, v);
    if (strcmp(name, "nepantla-within") == 0) return within(page, m);
    if (strcmp(name, "nepantla-hit") == 0) return hit(page, v);
    if (strcmp(name, "nepantla-view") == 0) return view(page, v);
    if (strcmp(name, "nepantla-rtc-pause") == 0) return nepantla_rtc_capture_quiet(page);
    if (strcmp(name, "nepantla-listen") == 0) return keep_listen(page, v);
    if (strcmp(name, "nepantla-reply") == 0) return listen_reply(v);
    if (strcmp(name, "nepantla-traffic") == 0 && v && g_variant_is_of_type(v, "(u)")) {
        unsigned int now = 0;
        g_variant_get(v, "(u)", &now);
        traffic = now & ~(uint32_t)OWN_PAGE;
        keep_third(page, now);
        if (now & OWN_PAGE) own_page = 1;
        return 1;
    }
    if (strcmp(name, "nepantla-asked") == 0) {
        webkit_user_message_send_reply(m, webkit_user_message_new(question.page == page ? "waiting" : "asked", NULL));
        if (question.page == page) forget_question();
        return 1;
    }
    if (strcmp(webkit_user_message_get_name(m), "nepantla-eval") != 0 || !v || !g_variant_is_of_type(v, "(uusss)")) return 0;
    unsigned int id = 0, replace = 0;
    const char *token = NULL, *first = NULL, *script = NULL;
    g_variant_get(v, "(uu&s&s&s)", &id, &replace, &token, &first, &script);
    struct slot s = {.frame = webkit_web_page_get_main_frame(page), .page = page};
    if (*first) attach(token, first, &s);
    int sent = strlen(token) == TOKEN && evaluate(page, token, id, replace != 0, script);
    webkit_user_message_send_reply(m, webkit_user_message_new(sent ? "sent" : "lost", NULL));
    return 1;
}

static void page_created(WebKitWebProcessExtension *extension, WebKitWebPage *page, void *data)
{
    (void)data;
    record_starts(extension, page);
    if (traffic & MEDIA) traffic = (traffic & ~(uint32_t)MEDIA) | ABOUT_MEDIA;
    keep_third(page, traffic);
    g_signal_connect_data(page, "user-message-received", (GCallback)message, NULL, NULL, 0);
    g_signal_connect_data(page, "send-request", (GCallback)send_request, NULL, NULL, 0);
    g_signal_connect_data(page, "console-message-sent", (GCallback)console, NULL, NULL, 0);
    g_signal_connect_data(page, "document-loaded", (GCallback)loaded, NULL, NULL, 0);
}

int __cxa_thread_atexit_impl(void (*leave)(void *), void *object, void *module);
extern void *__dso_handle;

static void leave(void *unused)
{
    (void)unused;
    if (getpid() == gettid()) _exit(0);
}

static void aborted(int s)
{
    char text[96], name[17] = "";
    void *at[48];
    for (struct record *r = records; r; r = r->next) close(r->open); // the system may take long to write the core
    prctl(PR_GET_NAME, name);
    int n = snprintf(text, sizeof text, "nepantla-extension: abort in %s, thread %s\n", getpid() == gettid() ? "main" : "another", name);
    if (n > 0 && write(STDERR_FILENO, text, (size_t)n) == n) backtrace_symbols_fd(at, backtrace(at, 48), STDERR_FILENO);
    signal(s, SIG_DFL);
    raise(s);
}

static void watch_end(void)
{
    void *at[1];
    backtrace(at, 1);
    struct sigaction now = {.sa_handler = aborted, .sa_flags = (int)SA_RESETHAND}, was;
    if (sigaction(SIGABRT, NULL, &was) == 0 && was.sa_handler == SIG_DFL) sigaction(SIGABRT, &now, NULL);
    __cxa_thread_atexit_impl(leave, NULL, &__dso_handle);
}

__attribute__((visibility("default"))) void
webkit_web_process_extension_initialize_with_user_data(WebKitWebProcessExtension *extension, const GVariant *data)
{
    watch_end();
    const char *path = NULL;
    unsigned int now = 0;
    if (data && g_variant_is_of_type((GVariant *)data, "(suss)")) {
        const char *word = "", *key = "";
        g_variant_get((GVariant *)data, "(&su&s&s)", &path, &now, &word, &key);
        snprintf(secret, sizeof secret, "%s", word);
        snprintf(signing, sizeof signing, "%s", key);
    }
    traffic = now;
    if (!path || !strrchr(path, '/') || strlen(path) >= sizeof address.sun_path) return;
    strcpy(address.sun_path, path);
    isolated = webkit_script_world_new_with_name("nepantla");
    g_signal_connect_data(isolated, "window-object-cleared", (GCallback)cleared, NULL, NULL, 0);
    g_signal_connect_data(webkit_script_world_get_default(), "window-object-cleared", (GCallback)hide_cookies, NULL, NULL, 0);
    g_signal_connect_data(extension, "page-created", (GCallback)page_created, NULL, NULL, 0);
    nepantla_rtc_capture_start(); // Install capture support first so rtc.js preserves the existing webkitGetUserMedia implementation.
    nepantla_rtc_start();
}
