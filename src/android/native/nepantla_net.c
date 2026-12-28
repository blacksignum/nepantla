// Copyright © 2026 Goulielmos (for the Anhaven Project)
// SPDX-License-Identifier: GPL-3.0-only

#include <arpa/inet.h>
#include <errno.h>
#include <fcntl.h>
#include <jni.h>
#include <netdb.h>
#include <netinet/in.h>
#include <netinet/tcp.h>
#include <poll.h>
#include <stdatomic.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <strings.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <time.h>
#include <unistd.h>

#include "nepantla_protocol.h"

#define JNI(name) Java_io_github_blacksignum_nepantla_Native_##name
#define MAX_ADDRESSES 16
#define STEP_MS 250
#define LOOK_MS 100
#define LIMIT_MS 240000
#define KEEPALIVE_S 45

static const char *const PATHS[] = {"/run/xdg/anhaven-window/nepantla-net.sock", "/run/xdg/anhaven-hub/nepantla-net.sock"};

union address {
    struct sockaddr sa;
    struct sockaddr_in v4;
    struct sockaddr_in6 v6;
};

static int64_t now_ms(void)
{
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return (int64_t)t.tv_sec * 1000 + t.tv_nsec / 1000000;
}

static int is_localhost(const char *host)
{
    static const char name[] = "localhost";
    size_t n = strlen(host), k = sizeof name - 1;
    if (n && host[n - 1] == '.') n--;
    return n >= k && strncasecmp(host + n - k, name, k) == 0 && (n == k || host[n - k - 1] == '.');
}

static int resolve(const char *host, int port, union address *out)
{
    if (is_localhost(host)) {
        out[0].v4 = (struct sockaddr_in){.sin_family = AF_INET, .sin_port = htons((uint16_t)port),
                                         .sin_addr.s_addr = htonl(INADDR_LOOPBACK)};
        out[1].v6 = (struct sockaddr_in6){.sin6_family = AF_INET6, .sin6_port = htons((uint16_t)port),
                                          .sin6_addr = IN6ADDR_LOOPBACK_INIT};
        return 2;
    }
    char service[8];
    snprintf(service, sizeof service, "%d", port);
    struct addrinfo hints = {.ai_family = AF_UNSPEC, .ai_socktype = SOCK_STREAM, .ai_flags = AI_ADDRCONFIG | AI_NUMERICSERV};
    struct addrinfo *list = NULL;
    if (getaddrinfo(host, service, &hints, &list) != 0) return 0;
    int n = 0, first = list ? list->ai_family : 0;
    const struct addrinfo *own = list, *other = list;
    while (n < MAX_ADDRESSES) {
        while (own && own->ai_family != first) own = own->ai_next;
        while (other && (other->ai_family == first || (other->ai_family != AF_INET && other->ai_family != AF_INET6)))
            other = other->ai_next;
        if (!own && !other) break;
        const struct addrinfo *a = own && (n % 2 == 0 || !other) ? own : other;
        if ((size_t)a->ai_addrlen <= sizeof *out) memcpy(&out[n++], a->ai_addr, a->ai_addrlen);
        if (a == own) own = own->ai_next;
        else other = other->ai_next;
    }
    freeaddrinfo(list);
    return n;
}

static int result_of(int e)
{
    switch (e) {
    case ECONNREFUSED: return NEPANTLA_NET_REFUSED;
    case ETIMEDOUT: return NEPANTLA_NET_TIMEOUT;
    case EPERM:
    case EACCES: return NEPANTLA_NET_NO_PERMISSION;
    case ENETUNREACH:
    case EHOSTUNREACH:
    case EADDRNOTAVAIL:
    case EAFNOSUPPORT:
    case ENETDOWN: return NEPANTLA_NET_UNREACHABLE;
    default: return NEPANTLA_NET_FAILED;
    }
}

static int start(const union address *a, int *error)
{
    int s = socket(a->sa.sa_family, SOCK_STREAM | SOCK_CLOEXEC | SOCK_NONBLOCK, IPPROTO_TCP);
    if (s < 0) {
        *error = errno;
        return -1;
    }
    int on = 1, wait = KEEPALIVE_S;
    setsockopt(s, IPPROTO_TCP, TCP_NODELAY, &on, sizeof on);
    setsockopt(s, SOL_SOCKET, SO_KEEPALIVE, &on, sizeof on);
    setsockopt(s, IPPROTO_TCP, TCP_KEEPIDLE, &wait, sizeof wait);
    setsockopt(s, IPPROTO_TCP, TCP_KEEPINTVL, &wait, sizeof wait);
    if (connect(s, &a->sa, a->sa.sa_family == AF_INET ? sizeof a->v4 : sizeof a->v6) == 0 || errno == EINPROGRESS) return s;
    *error = errno;
    close(s);
    return -1;
}

static int dial(const char *host, int port, const atomic_int *cancelled)
{
    union address to[MAX_ADDRESSES];
    memset(to, 0, sizeof to);
    int count = resolve(host, port, to), next = 0, live = 0, found = -1, result = NEPANTLA_NET_FAILED;
    if (count == 0) return -NEPANTLA_NET_NAME;
    struct pollfd p[MAX_ADDRESSES];
    int64_t end = now_ms() + LIMIT_MS, step = 0;
    while (found < 0 && !atomic_load(cancelled)) {
        int64_t now = now_ms();
        if (now >= end) {
            result = NEPANTLA_NET_TIMEOUT;
            break;
        }
        if (next < count && (live == 0 || now >= step)) {
            int error = 0, s = start(&to[next++], &error);
            if (s >= 0) p[live++] = (struct pollfd){.fd = s, .events = POLLOUT};
            else if (result != NEPANTLA_NET_REFUSED) result = result_of(error);
            step = now + STEP_MS;
            continue;
        }
        if (live == 0) break;
        if (poll(p, (nfds_t)live, LOOK_MS) <= 0) continue;
        for (int i = live - 1; i >= 0 && found < 0; i--) {
            if (!p[i].revents) continue;
            int error = 0;
            socklen_t size = sizeof error;
            if (getsockopt(p[i].fd, SOL_SOCKET, SO_ERROR, &error, &size) != 0) error = errno;
            if (error == 0) {
                found = p[i].fd;
            } else {
                close(p[i].fd);
                if (result != NEPANTLA_NET_REFUSED) result = result_of(error);
            }
            p[i] = p[--live];
            step = 0;
        }
    }
    for (int i = 0; i < live; i++) close(p[i].fd);
    return found >= 0 ? found : -result;
}

JNIEXPORT jint JNICALL JNI(openRequests)(JNIEnv *env, jclass cls, jbyteArray bytes)
{
    (void)cls;
    struct nepantla_hello hello;
    if ((*env)->GetArrayLength(env, bytes) != sizeof hello) return -1;
    (*env)->GetByteArrayRegion(env, bytes, 0, sizeof hello, (jbyte *)&hello);
    for (unsigned i = 0; i < sizeof PATHS / sizeof *PATHS; i++) {
        int s = socket(AF_UNIX, SOCK_SEQPACKET | SOCK_CLOEXEC, 0);
        if (s < 0) return -1;
        struct sockaddr_un sa = {.sun_family = AF_UNIX};
        strncpy(sa.sun_path, PATHS[i], sizeof sa.sun_path - 1);
        if (connect(s, (struct sockaddr *)&sa, sizeof sa) == 0 && send(s, &hello, sizeof hello, MSG_NOSIGNAL) == sizeof hello) return s;
        close(s);
    }
    return -1;
}

JNIEXPORT jbyteArray JNICALL JNI(nextRequest)(JNIEnv *env, jclass cls, jint channel, jintArray head)
{
    (void)cls;
    size_t room = sizeof(struct nepantla_net_ask) + NEPANTLA_NET_ASK;
    struct nepantla_net_ask *ask = malloc(room);
    if (!ask) return NULL;
    ssize_t n;
    do n = recv(channel, ask, room, 0);
    while (n < 0 && errno == EINTR);
    jbyteArray more = NULL;
    if (n >= (ssize_t)sizeof *ask) {
        jint words[3] = {(jint)ask->id, (jint)ask->port, (jint)ask->flags};
        jsize len = (jsize)(n - (ssize_t)sizeof *ask);
        (*env)->SetIntArrayRegion(env, head, 0, 3, words);
        more = (*env)->NewByteArray(env, len);
        if (more) (*env)->SetByteArrayRegion(env, more, 0, len, (const jbyte *)(ask + 1));
    }
    free(ask);
    return more;
}

JNIEXPORT jint JNICALL JNI(dial)(JNIEnv *env, jclass cls, jbyteArray name, jint port, jobject cancelled)
{
    (void)cls;
    char host[NEPANTLA_NET_HOST + 1] = "";
    jsize len = (*env)->GetArrayLength(env, name);
    atomic_int *flag = (*env)->GetDirectBufferAddress(env, cancelled);
    if (!flag || len <= 0 || len > NEPANTLA_NET_HOST || port <= 0 || port > 65535) return -NEPANTLA_NET_FAILED;
    (*env)->GetByteArrayRegion(env, name, 0, len, (jbyte *)host);
    return dial(host, port, flag);
}

JNIEXPORT void JNICALL JNI(answerRequest)(JNIEnv *env, jclass cls, jint channel, jint id, jint result)
{
    (void)env, (void)cls;
    struct nepantla_net_answer a = {.id = (uint32_t)id, .result = result < 0 ? -result : 0};
    struct iovec iov = {&a, sizeof a};
    union {
        struct cmsghdr head;
        char bytes[CMSG_SPACE(sizeof(int))];
    } c = {0};
    struct msghdr mh = {.msg_iov = &iov, .msg_iovlen = 1};
    if (result >= 0) {
        mh.msg_control = c.bytes;
        mh.msg_controllen = sizeof c.bytes;
        c.head = (struct cmsghdr){.cmsg_level = SOL_SOCKET, .cmsg_type = SCM_RIGHTS, .cmsg_len = CMSG_LEN(sizeof(int))};
        memcpy(CMSG_DATA(&c.head), &result, sizeof(int));
    }
    if (channel >= 0) sendmsg(channel, &mh, MSG_NOSIGNAL);
    if (result >= 0) close(result);
}

JNIEXPORT void JNICALL JNI(closeRequests)(JNIEnv *env, jclass cls, jint channel)
{
    (void)env, (void)cls;
    close(channel);
}
