// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

#ifndef _GNU_SOURCE
#define _GNU_SOURCE
#endif
#include <errno.h>
#include <fcntl.h>
#include <ifaddrs.h>
#include <jni.h>
#include <net/if.h>
#include <netdb.h>
#include <netinet/in.h>
#include <pthread.h>
#include <stdio.h>
#include <string.h>
#include <strings.h>
#include <sys/epoll.h>
#include <sys/socket.h>
#include <unistd.h>

#include "nepantla_protocol.h"

#define MAX_UDP 512 // The worker limits each view to 192 sockets so other views can still open sockets.
#define MAX_FOUND 16
#define BUFFER (1 << 20)
#define LINE 128

union endpoint {
    struct sockaddr sa;
    struct sockaddr_in v4;
    struct sockaddr_in6 v6;
    struct sockaddr_storage any;
};

static int result_of(int e)
{
    switch (e) {
    case EPERM:
    case EACCES: return NEPANTLA_NET_NO_PERMISSION;
    case EADDRNOTAVAIL:
    case EAFNOSUPPORT:
    case ENETDOWN:
    case ENETUNREACH: return NEPANTLA_NET_UNREACHABLE;
    default: return NEPANTLA_NET_FAILED;
    }
}

static int rtc_pipe(const char *bytes, size_t n)
{
    int p[2];
    if (pipe2(p, O_CLOEXEC) != 0) return -NEPANTLA_NET_FAILED;
    // The reply fits in the pipe buffer, so the writer need not wait for the reader.
    ssize_t done = fcntl(p[1], F_SETFL, O_NONBLOCK) == 0 ? write(p[1], bytes, n) : -1;
    close(p[1]);
    if (done == (ssize_t)n) return p[0];
    close(p[0]);
    return -NEPANTLA_NET_FAILED;
}

// Parse a numeric address, including an optional scope for link-local addresses, without a DNS lookup.
static socklen_t numeric(const char *text, int port, union endpoint *out)
{
    struct addrinfo hints = {.ai_socktype = SOCK_DGRAM, .ai_flags = AI_NUMERICHOST | AI_NUMERICSERV}, *a = NULL;
    char service[8];
    snprintf(service, sizeof service, "%d", port);
    if (getaddrinfo(text, service, &hints, &a) != 0) return 0;
    socklen_t size = (size_t)a->ai_addrlen <= sizeof *out ? a->ai_addrlen : 0;
    memset(out, 0, sizeof *out);
    if (size) memcpy(out, a->ai_addr, size);
    freeaddrinfo(a);
    return size;
}

static int same_host(const union endpoint *a, const struct sockaddr *b)
{
    if (!b || b->sa_family != a->sa.sa_family) return 0;
    const struct sockaddr_in *four = (const void *)b;
    if (b->sa_family == AF_INET) return four->sin_addr.s_addr == a->v4.sin_addr.s_addr;
    const struct sockaddr_in6 *six = (const void *)b;
    if (memcmp(&six->sin6_addr, &a->v6.sin6_addr, sizeof six->sin6_addr) != 0) return 0;
    return !IN6_IS_ADDR_LINKLOCAL(&six->sin6_addr) || six->sin6_scope_id == a->v6.sin6_scope_id;
}

static int unspecified(const union endpoint *a)
{
    if (a->sa.sa_family == AF_INET) return a->v4.sin_addr.s_addr == htonl(INADDR_ANY);
    return IN6_IS_ADDR_UNSPECIFIED(&a->v6.sin6_addr);
}

// A UDP connect selects the default source address without sending a packet. Bionic marks the socket first so the
// result respects VPNs and network bindings. LinkProperties requires ACCESS_NETWORK_STATE and cannot identify which
// source address the route would use.
static int routed(int family, union endpoint *from)
{
    union endpoint to;
    socklen_t size = numeric(family == AF_INET ? "8.8.8.8" : "2001:4860:4860::8888", 53, &to);
    if (!size) return 0;
    int s = socket(family, SOCK_DGRAM | SOCK_CLOEXEC, IPPROTO_UDP);
    if (s < 0) return 0;
    socklen_t got = sizeof *from;
    memset(from, 0, sizeof *from);
    int ok = connect(s, &to.sa, size) == 0 && getsockname(s, &from->sa, &got) == 0;
    close(s);
    return ok && !unspecified(from);
}

// Track sockets in an epoll set without retaining extra descriptors. The kernel removes each entry when the last
// descriptor closes, even if it was passed to the Linux process.
static pthread_mutex_t counting = PTHREAD_MUTEX_INITIALIZER;
static int watched = -1;

static int udp_open(void)
{
    if (watched < 0) watched = epoll_create1(EPOLL_CLOEXEC);
    if (watched < 0) return -1;
    char path[40];
    snprintf(path, sizeof path, "/proc/self/fdinfo/%d", watched);
    FILE *f = fopen(path, "re");
    if (!f) return -1;
    char line[256];
    int n = 0;
    while (fgets(line, sizeof line, f)) n += strncmp(line, "tfd:", 4) == 0;
    fclose(f);
    return n;
}

static int bound(const union endpoint *a, socklen_t size)
{
    int s = socket(a->sa.sa_family, SOCK_DGRAM | SOCK_CLOEXEC | SOCK_NONBLOCK, IPPROTO_UDP), on = 1, room = BUFFER;
    if (s < 0) return -result_of(errno);
    if (a->sa.sa_family == AF_INET6) setsockopt(s, IPPROTO_IPV6, IPV6_V6ONLY, &on, sizeof on);
    setsockopt(s, SOL_SOCKET, SO_RCVBUF, &room, sizeof room);
    setsockopt(s, SOL_SOCKET, SO_SNDBUF, &room, sizeof room);
    if (bind(s, &a->sa, size) == 0) return s;
    int e = errno;
    close(s);
    return -result_of(e);
}

// Allow only wildcard addresses or addresses returned by rtc_addresses. Let the kernel choose the port to avoid
// receiving traffic intended for other apps.
static int rtc_udp(const char *local, int port)
{
    union endpoint a, from;
    if (port != 0) return -NEPANTLA_NET_FAILED;
    socklen_t size = numeric(local, port, &a);
    if (!size || (a.sa.sa_family != AF_INET && a.sa.sa_family != AF_INET6)) return -NEPANTLA_NET_FAILED;
    if (!unspecified(&a) && !(routed(a.sa.sa_family, &from) && same_host(&a, &from.sa))) return -NEPANTLA_NET_UNREACHABLE;
    pthread_mutex_lock(&counting);
    int n = udp_open(), s = n < 0 || n >= MAX_UDP ? -NEPANTLA_NET_FAILED : bound(&a, size);
    if (s >= 0 && epoll_ctl(watched, EPOLL_CTL_ADD, s, &(struct epoll_event){0}) != 0) {
        close(s);
        s = -NEPANTLA_NET_FAILED;
    }
    pthread_mutex_unlock(&counting);
    return s;
}

static int prefix(const struct sockaddr *mask, int family)
{
    if (!mask) return family == AF_INET ? 32 : 128;
    const unsigned char *b = family == AF_INET
                                 ? (const void *)&((const struct sockaddr_in *)(const void *)mask)->sin_addr
                                 : (const void *)&((const struct sockaddr_in6 *)(const void *)mask)->sin6_addr;
    int n = 0;
    for (int i = 0; i < (family == AF_INET ? 4 : 16); i++) n += __builtin_popcount(b[i]);
    return n;
}

// Report only the default source address for each address family, in the format "name index address prefix default".
static int rtc_addresses(void)
{
    struct ifaddrs *all = NULL;
    if (getifaddrs(&all) != 0) return -result_of(errno);
    char lines[2 * LINE];
    size_t n = 0;
    for (int k = 0; k < 2; k++) {
        union endpoint from;
        char text[INET6_ADDRSTRLEN + IF_NAMESIZE];
        if (!routed(k ? AF_INET6 : AF_INET, &from)) continue;
        for (struct ifaddrs *i = all; i; i = i->ifa_next) {
            if (!same_host(&from, i->ifa_addr)) continue;
            socklen_t size = k ? sizeof from.v6 : sizeof from.v4;
            if (getnameinfo(i->ifa_addr, size, text, sizeof text, NULL, 0, NI_NUMERICHOST) != 0) continue;
            int w = snprintf(lines + n, sizeof lines - n, "%s %u %s %d 1\n", i->ifa_name, if_nametoindex(i->ifa_name),
                             text, prefix(i->ifa_netmask, i->ifa_addr->sa_family));
            if (w > 0 && (size_t)w < sizeof lines - n) n += (size_t)w;
            break;
        }
    }
    freeifaddrs(all);
    return rtc_pipe(lines, n);
}

// As in nepantla_net.c: these names never leave the device (RFC 6761).
static int is_localhost(const char *host)
{
    static const char name[] = "localhost";
    size_t n = strlen(host), k = sizeof name - 1;
    if (n && host[n - 1] == '.') n--;
    return n >= k && strncasecmp(host + n - k, name, k) == 0 && (n == k || host[n - k - 1] == '.');
}

// Write one address per line in resolver order. Return the byte count, or zero if the name has no addresses.
static size_t rtc_lookup(const char *name, char *out, size_t room)
{
    if (is_localhost(name)) return (size_t)snprintf(out, room, "127.0.0.1\n::1\n");
    struct addrinfo hints = {.ai_socktype = SOCK_DGRAM, .ai_flags = AI_ADDRCONFIG}, *all = NULL;
    if (getaddrinfo(name, NULL, &hints, &all) != 0) return 0;
    size_t n = 0;
    int found = 0;
    for (struct addrinfo *a = all; a && found < MAX_FOUND; a = a->ai_next) {
        char text[INET6_ADDRSTRLEN + IF_NAMESIZE];
        if (getnameinfo(a->ai_addr, a->ai_addrlen, text, sizeof text, NULL, 0, NI_NUMERICHOST) != 0) continue;
        int w = snprintf(out + n, room - n, "%s\n", text);
        if (w <= 0 || (size_t)w >= room - n) break;
        n += (size_t)w;
        found++;
    }
    freeaddrinfo(all);
    return n;
}

#define RTC(name) Java_io_github_blacksignum_nepantla_Rtc_##name

// Copy the request into a NUL-terminated string. Reject empty input, oversized input and embedded NUL bytes.
static int text_of(JNIEnv *env, jbyteArray bytes, char out[static NEPANTLA_NET_HOST + 1])
{
    jsize n = (*env)->GetArrayLength(env, bytes);
    if (n <= 0 || n > NEPANTLA_NET_HOST) return 0;
    (*env)->GetByteArrayRegion(env, bytes, 0, n, (jbyte *)out);
    out[n] = 0;
    return strlen(out) == (size_t)n;
}

JNIEXPORT jint JNICALL RTC(udp)(JNIEnv *env, jclass cls, jbyteArray address, jint port)
{
    (void)cls;
    char text[NEPANTLA_NET_HOST + 1];
    return text_of(env, address, text) ? rtc_udp(text, port) : -NEPANTLA_NET_FAILED;
}

JNIEXPORT jint JNICALL RTC(addresses)(JNIEnv *env, jclass cls)
{
    (void)env, (void)cls;
    return rtc_addresses();
}

JNIEXPORT jbyteArray JNICALL RTC(lookup)(JNIEnv *env, jclass cls, jbyteArray name)
{
    (void)cls;
    char text[NEPANTLA_NET_HOST + 1], lines[MAX_FOUND * LINE];
    if (!text_of(env, name, text)) return NULL;
    size_t n = rtc_lookup(text, lines, sizeof lines);
    if (!n) return NULL;
    jbyteArray out = (*env)->NewByteArray(env, (jsize)n);
    if (out) (*env)->SetByteArrayRegion(env, out, 0, (jsize)n, (const jbyte *)lines);
    return out;
}

JNIEXPORT jint JNICALL RTC(pipe)(JNIEnv *env, jclass cls, jbyteArray lines)
{
    (void)cls;
    char b[MAX_FOUND * LINE];
    jsize n = (*env)->GetArrayLength(env, lines);
    if (n < 0 || (size_t)n > sizeof b) return -NEPANTLA_NET_FAILED;
    (*env)->GetByteArrayRegion(env, lines, 0, n, (jbyte *)b);
    return rtc_pipe(b, (size_t)n);
}
