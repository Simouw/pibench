/*
 * wiringpi_virtual.c - virtual wiringPi implementation for PiBench
 *
 * Forwards GPIO operations over a Unix domain socket (Linux/macOS) or a
 * loopback TCP connection (Windows) to the PiBench simulation engine.  No host
 * GPIO device is ever opened.  See ../README.md.
 *
 * SPDX-License-Identifier: GPL-3.0-or-later
 */

#define _GNU_SOURCE

#include "wiringPi.h"
#include "softPwm.h"

#include <errno.h>
#include <pthread.h>
#include <signal.h>
#include <stdarg.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

#ifdef _WIN32
#define WIN32_LEAN_AND_MEAN
/* windows.h declares a struct named INPUT, which clashes with wiringPi's
 * numbering enum.  Rename it just for the system headers. */
#define INPUT PIBENCH_WIN_INPUT
#include <winsock2.h>
#include <ws2tcpip.h>
#include <windows.h>
#undef INPUT
#define close closesocket
#ifndef MSG_NOSIGNAL
#define MSG_NOSIGNAL 0
#endif
#define IO_LEN(x) ((int)(x))
typedef SOCKET fd_t;
#define FD_INVALID INVALID_SOCKET
#define FD_IS_INVALID(fd) ((fd) == INVALID_SOCKET)
#define SOCK_EINTR WSAEINTR
#define sock_errno() WSAGetLastError()
#else
#include <fcntl.h>
#include <sys/socket.h>
#include <sys/time.h>
#include <sys/types.h>
#include <sys/un.h>
#include <unistd.h>
#ifdef __APPLE__
#ifndef MSG_NOSIGNAL
#define MSG_NOSIGNAL 0
#endif
#endif
#define IO_LEN(x) (x)
typedef int fd_t;
#define FD_INVALID (-1)
#define FD_IS_INVALID(fd) ((fd) < 0)
#define SOCK_EINTR EINTR
#define sock_errno() errno
#endif

#define JSMN_STATIC
#include "../third_party/jsmn.h"

#define PEND_SLOTS 128
#define MAX_ISR 32
#define IRQ_QUEUE 1024
#define IO_BUF 4096

/* ------------------------------------------------------------------ */
/* state                                                               */
/* ------------------------------------------------------------------ */

static pthread_mutex_t g_conn_lock = PTHREAD_MUTEX_INITIALIZER;
static pthread_mutex_t g_write_lock = PTHREAD_MUTEX_INITIALIZER;
static pthread_mutex_t g_pend_lock = PTHREAD_MUTEX_INITIALIZER;
static pthread_cond_t g_pend_cv = PTHREAD_COND_INITIALIZER;
/* Local timing between GPIO calls.  It excludes the socket round trip, so a
 * bit-banged signal keeps the pulse widths the program actually requested.
 * Thread-local because the ISR thread also issues GPIO calls. */
#if defined(_MSC_VER)
static __declspec(thread) uint64_t t_last_rpc_done_us;
static __declspec(thread) uint64_t t_requested_delay_us;
#else
static __thread uint64_t t_last_rpc_done_us;
static __thread uint64_t t_requested_delay_us;
#endif

static fd_t g_fd = FD_INVALID;
static int g_connected = 0;
static int g_hello_sent = 0;
static int g_setup_done = 0;
static int g_numbering = WPI_MODE_PINS; /* 0=wpi, 1=gpio, 2=phys */
static uint64_t g_next_id = 1;

static int g_pwm_mode = PWM_MODE_MS;
static unsigned int g_pwm_range = 1024;
static int g_pwm_clock = 2;

typedef struct {
  int busy;
  uint64_t id;
  int ready;
  int ok;
  long value;
  unsigned char data[512];
  int data_len;
  char error[512];
} pending_t;

static pending_t g_pend[PEND_SLOTS];

/* ------------------------------------------------------------------ */
/* small helpers                                                       */
/* ------------------------------------------------------------------ */

#ifdef _WIN32
#ifndef CLOCK_REALTIME
#define CLOCK_REALTIME 0
#endif
#ifndef CLOCK_MONOTONIC
#define CLOCK_MONOTONIC 1
#endif
static void pibench_clock_gettime(int clk, struct timespec *ts) {
  if (clk == CLOCK_REALTIME) {
    FILETIME ft;
    ULARGE_INTEGER u;
    GetSystemTimePreciseAsFileTime(&ft);
    u.LowPart = ft.dwLowDateTime;
    u.HighPart = ft.dwHighDateTime;
    u.QuadPart -= 116444736000000000ULL; /* 1601 -> 1970 */
    ts->tv_sec = (time_t)(u.QuadPart / 10000000ULL);
    ts->tv_nsec = (long)((u.QuadPart % 10000000ULL) * 100ULL);
  } else {
    static LARGE_INTEGER freq;
    LARGE_INTEGER counter;
    if (freq.QuadPart == 0)
      QueryPerformanceFrequency(&freq);
    QueryPerformanceCounter(&counter);
    ts->tv_sec = (time_t)(counter.QuadPart / freq.QuadPart);
    ts->tv_nsec = (long)(((counter.QuadPart % freq.QuadPart) * 1000000000LL) /
                         freq.QuadPart);
  }
}
#define clock_gettime pibench_clock_gettime
#endif

static uint64_t now_us(void) {
  struct timespec ts;
  clock_gettime(CLOCK_MONOTONIC, &ts);
  return (uint64_t)ts.tv_sec * 1000000ull + (uint64_t)ts.tv_nsec / 1000ull;
}

static void os_sleep_ns(long ns) {
  if (ns <= 0)
    return;
#ifdef _WIN32
  if (ns >= 1000000L) {
    Sleep((DWORD)(ns / 1000000L));
  } else {
    uint64_t end = now_us() + (uint64_t)(ns / 1000L);
    while (now_us() < end) {
    }
  }
#else
  struct timespec sleeper, dummy;
  sleeper.tv_sec = (time_t)(ns / 1000000000L);
  sleeper.tv_nsec = (long)(ns % 1000000000L);
  while (nanosleep(&sleeper, &dummy) == -1 && errno == EINTR)
    sleeper = dummy;
#endif
}

static uint64_t g_epoch_us;

static void json_escape(const char *in, char *out, size_t outlen) {
  size_t o = 0;
  for (size_t i = 0; in[i] && o + 8 < outlen; i++) {
    unsigned char c = (unsigned char)in[i];
    switch (c) {
    case '"': out[o++] = '\\'; out[o++] = '"'; break;
    case '\\': out[o++] = '\\'; out[o++] = '\\'; break;
    case '\n': out[o++] = '\\'; out[o++] = 'n'; break;
    case '\r': out[o++] = '\\'; out[o++] = 'r'; break;
    case '\t': out[o++] = '\\'; out[o++] = 't'; break;
    default:
      if (c < 0x20) {
        o += (size_t)snprintf(out + o, outlen - o, "\\u%04x", c);
      } else {
        out[o++] = (char)c;
      }
    }
  }
  out[o] = 0;
}

/* raw write of a complete line, holding the write lock */
static int write_all(const char *buf, size_t len) {
  size_t off = 0;
  while (off < len) {
    long long n = send(g_fd, buf + off, IO_LEN(len - off), MSG_NOSIGNAL);
    if (n < 0) {
      if (sock_errno() == SOCK_EINTR)
        continue;
      return -1;
    }
    if (n == 0)
      return -1;
    off += (size_t)n;
  }
  return 0;
}

/* ------------------------------------------------------------------ */
/* interrupt queue and dispatch thread                                 */
/* ------------------------------------------------------------------ */

typedef struct {
  uint32_t slot;
  int pin;
  int value;
  int edge;
  uint64_t ts_us;
} irq_t;

typedef struct {
  int used;
  int pin;   /* resolved BCM pin, as reported by the engine */
  int edge;
  uint32_t slot;
  void (*fn)(void);
  void (*fn2)(struct WPIWfiStatus, void *);
  void *userdata;
  uint64_t debounce_us;
  uint64_t last_ts;
} isr_reg_t;

static isr_reg_t g_isr[MAX_ISR];
static pthread_mutex_t g_isr_lock = PTHREAD_MUTEX_INITIALIZER;

static irq_t g_irq[IRQ_QUEUE];
static int g_irq_head = 0, g_irq_tail = 0;
static int g_irq_dropped = 0;
static pthread_mutex_t g_irq_lock = PTHREAD_MUTEX_INITIALIZER;
static pthread_cond_t g_irq_cv = PTHREAD_COND_INITIALIZER;
static pthread_t g_irq_thread;
static int g_irq_thread_started = 0;

static void *irq_dispatch(void *arg) {
  (void)arg;
  for (;;) {
    pthread_mutex_lock(&g_irq_lock);
    while (g_irq_head == g_irq_tail) {
      pthread_cond_wait(&g_irq_cv, &g_irq_lock);
    }
    irq_t ev = g_irq[g_irq_tail];
    g_irq_tail = (g_irq_tail + 1) % IRQ_QUEUE;
    pthread_mutex_unlock(&g_irq_lock);

    pthread_mutex_lock(&g_isr_lock);
    isr_reg_t *r = NULL;
    for (int i = 0; i < MAX_ISR; i++) {
      if (g_isr[i].used && g_isr[i].slot == ev.slot) {
        r = &g_isr[i];
        break;
      }
    }
    if (!r) {
      pthread_mutex_unlock(&g_isr_lock);
      continue;
    }
    if (r->edge == INT_EDGE_RISING && ev.value != 1) {
      pthread_mutex_unlock(&g_isr_lock);
      continue;
    }
    if (r->edge == INT_EDGE_FALLING && ev.value != 0) {
      pthread_mutex_unlock(&g_isr_lock);
      continue;
    }
    if (r->debounce_us && r->last_ts && ev.ts_us > r->last_ts &&
        ev.ts_us - r->last_ts < r->debounce_us) {
      pthread_mutex_unlock(&g_isr_lock);
      continue;
    }
    r->last_ts = ev.ts_us;
    void (*fn)(void) = r->fn;
    void (*fn2)(struct WPIWfiStatus, void *) = r->fn2;
    void *ud = r->userdata;
    int pin = r->pin;
    pthread_mutex_unlock(&g_isr_lock);

    if (fn)
      fn();
    if (fn2) {
      struct WPIWfiStatus st;
      memset(&st, 0, sizeof st);
      st.statusOK = 1;
      st.pinBCM = (unsigned int)pin;
      st.edge = ev.value ? INT_EDGE_RISING : INT_EDGE_FALLING;
      st.timeStamp_us = (long long)ev.ts_us;
      fn2(st, ud);
    }
  }
  return NULL;
}

static void irq_enqueue(uint32_t slot, int pin, int value, int edge,
                        uint64_t ts_us) {
  pthread_mutex_lock(&g_irq_lock);
  int next = (g_irq_head + 1) % IRQ_QUEUE;
  if (next == g_irq_tail) {
    if (!g_irq_dropped) {
      fprintf(stderr,
              "pibench-wiringpi: interrupt queue overflow; dropping events\n");
    }
    g_irq_dropped = 1;
  } else {
    g_irq[g_irq_head].slot = slot;
    g_irq[g_irq_head].pin = pin;
    g_irq[g_irq_head].value = value;
    g_irq[g_irq_head].edge = edge;
    g_irq[g_irq_head].ts_us = ts_us;
    g_irq_head = next;
  }
  pthread_cond_signal(&g_irq_cv);
  pthread_mutex_unlock(&g_irq_lock);
}

/* ------------------------------------------------------------------ */
/* reader thread: replies + events                                     */
/* ------------------------------------------------------------------ */

static char *find_key(jsmntok_t *toks, int ntok, const char *json,
                      const char *key) {
  /* returns pointer just after the ':' of the first matching key, or NULL */
  (void)toks;
  (void)ntok;
  size_t klen = strlen(key);
  const char *p = json;
  while ((p = strstr(p, "\"")) != NULL) {
    if (strncmp(p + 1, key, klen) == 0 && p[1 + klen] == '"') {
      const char *q = p + klen + 2;
      while (*q == ' ' || *q == '\t')
        q++;
      if (*q == ':') {
        q++;
        while (*q == ' ' || *q == '\t')
          q++;
        return (char *)q;
      }
    }
    p++;
  }
  return NULL;
}

static void complete_pending(uint64_t id, int ok, long value, const char *err,
                             const unsigned char *data, int data_len) {
  pthread_mutex_lock(&g_pend_lock);
  pending_t *s = &g_pend[id % PEND_SLOTS];
  if (s->busy && s->id == id) {
    s->ok = ok;
    s->value = value;
    s->data_len = data_len;
    if (data && data_len > 0) {
      if (data_len > (int)sizeof s->data) data_len = (int)sizeof s->data;
      memcpy(s->data, data, (size_t)data_len);
      s->data_len = data_len;
    }
    s->ready = 1;
    if (err)
      snprintf(s->error, sizeof s->error, "%s", err);
    else
      s->error[0] = 0;
    pthread_cond_broadcast(&g_pend_cv);
  }
  pthread_mutex_unlock(&g_pend_lock);
}

static void handle_line(char *line, jsmntok_t *toks, int ntok) {
  char *ev = find_key(toks, ntok, line, "event");
  if (ev && *ev == '"') {
    char name[32] = {0};
    sscanf(ev + 1, "%31[^\"]", name);
    if (strcmp(name, "irq") == 0) {
      char *ps = find_key(toks, ntok, line, "slot");
      char *pp = find_key(toks, ntok, line, "pin");
      char *pv = find_key(toks, ntok, line, "value");
      char *pe = find_key(toks, ntok, line, "edge");
      char *pt = find_key(toks, ntok, line, "ts_us");
      if (ps && pp && pv) {
        irq_enqueue((uint32_t)strtoul(ps, NULL, 10), (int)strtol(pp, NULL, 10),
                    (int)strtol(pv, NULL, 10), pe ? (int)strtol(pe, NULL, 10) : 0,
                    pt ? strtoull(pt, NULL, 10) : 0);
      }
    } else if (strcmp(name, "shutdown") == 0) {
      /* engine is tearing the run down: unblock every waiter */
      pthread_mutex_lock(&g_pend_lock);
      for (int i = 0; i < PEND_SLOTS; i++) {
        if (g_pend[i].busy && !g_pend[i].ready) {
          g_pend[i].ok = 0;
          g_pend[i].ready = 1;
          snprintf(g_pend[i].error, sizeof g_pend[i].error,
                   "simulation stopped");
        }
      }
      pthread_cond_broadcast(&g_pend_cv);
      pthread_mutex_unlock(&g_pend_lock);
    }
    return;
  }

  char *pid = find_key(toks, ntok, line, "id");
  if (!pid)
    return;
  uint64_t id = strtoull(pid, NULL, 10);
  char *pok = find_key(toks, ntok, line, "ok");
  int ok = pok && strncmp(pok, "true", 4) == 0;
  char *pval = find_key(toks, ntok, line, "value");
  char *pdata = find_key(toks, ntok, line, "data");
  char *perr = find_key(toks, ntok, line, "error");
  unsigned char data[512];
  int data_len = 0;
  if (pdata && *pdata == '[') {
    char *q = pdata + 1;
    while (*q && *q != ']' && data_len < (int)sizeof data) {
      while (*q == ' ' || *q == '\t' || *q == ',')
        q++;
      if (*q == ']' || !*q)
        break;
      data[data_len++] = (unsigned char)strtoul(q, &q, 10);
    }
  }
  char errbuf[512] = {0};
  if (perr && *perr == '"') {
    size_t o = 0;
    for (char *q = perr + 1; *q && *q != '"' && o + 1 < sizeof errbuf; q++) {
      if (*q == '\\' && q[1]) {
        q++;
        switch (*q) {
        case 'n': errbuf[o++] = '\n'; break;
        case 't': errbuf[o++] = '\t'; break;
        default: errbuf[o++] = *q; break;
        }
      } else {
        errbuf[o++] = *q;
      }
    }
  }
  complete_pending(id, ok, pval ? strtol(pval, NULL, 10) : 0,
                   perr ? errbuf : NULL, data, data_len);
}

static void *reader_thread(void *arg) {
  (void)arg;
  char *buf = malloc(1 << 20);
  size_t len = 0;
  jsmntok_t toks[128];
  jsmn_parser parser;
  if (!buf)
    return NULL;

  for (;;) {
    fd_t fd = g_fd;
    if (FD_IS_INVALID(fd))
      break;
    long long n = recv(fd, buf + len, IO_LEN((1 << 20) - 1 - len), 0);
    if (n < 0) {
      if (sock_errno() == SOCK_EINTR)
        continue;
      break;
    }
    if (n == 0)
      break;
    len += (size_t)n;
    buf[len] = 0;
    char *start = buf;
    char *nl;
    while ((nl = memchr(start, '\n', len - (size_t)(start - buf))) != NULL) {
      *nl = 0;
      jsmn_init(&parser);
      int nt = jsmn_parse(&parser, start, (size_t)(nl - start), toks, 128);
      if (nt > 0)
        handle_line(start, toks, nt);
      start = nl + 1;
    }
    size_t used = (size_t)(start - buf);
    if (used > 0) {
      memmove(buf, start, len - used);
      len -= used;
    }
    if (len > (1 << 20) - 2) {
      len = 0; /* runaway line: drop */
    }
  }

  /* connection closed */
  pthread_mutex_lock(&g_pend_lock);
  for (int i = 0; i < PEND_SLOTS; i++) {
    if (g_pend[i].busy && !g_pend[i].ready) {
      g_pend[i].ok = 0;
      g_pend[i].ready = 1;
      snprintf(g_pend[i].error, sizeof g_pend[i].error,
               "simulation connection closed");
    }
  }
  pthread_cond_broadcast(&g_pend_cv);
  pthread_mutex_unlock(&g_pend_lock);
  g_connected = 0;
  free(buf);
  return NULL;
}

/* ------------------------------------------------------------------ */
/* connect / RPC                                                       */
/* ------------------------------------------------------------------ */

static int connect_engine(void) {
#ifdef _WIN32
  const char *port = getenv("PIBENCH_TCP_PORT");
  if (!port || !*port) {
    fprintf(stderr,
            "pibench-wiringpi: PIBENCH_TCP_PORT is not set.\n"
            "  This is the PiBench *virtual* wiringPi library. Run the program\n"
            "  from the PiBench laboratory; it cannot drive real Raspberry Pi GPIO.\n");
    return -1;
  }
  static int wsa_ready = 0;
  if (!wsa_ready) {
    WSADATA wsa;
    if (WSAStartup(MAKEWORD(2, 2), &wsa) != 0) {
      fprintf(stderr, "pibench-wiringpi: WSAStartup failed\n");
      return -1;
    }
    wsa_ready = 1;
  }
  struct addrinfo hints, *res = NULL;
  memset(&hints, 0, sizeof hints);
  hints.ai_family = AF_INET;
  hints.ai_socktype = SOCK_STREAM;
  if (getaddrinfo("127.0.0.1", port, &hints, &res) != 0 || !res) {
    fprintf(stderr, "pibench-wiringpi: cannot resolve 127.0.0.1:%s\n", port);
    return -1;
  }
  fd_t fd = socket(res->ai_family, res->ai_socktype, res->ai_protocol);
  if (FD_IS_INVALID(fd)) {
    fprintf(stderr, "pibench-wiringpi: socket(): %d\n", sock_errno());
    freeaddrinfo(res);
    return -1;
  }
  if (connect(fd, res->ai_addr, (int)res->ai_addrlen) != 0) {
    fprintf(stderr, "pibench-wiringpi: cannot connect to 127.0.0.1:%s: %d\n",
            port, sock_errno());
    close(fd);
    freeaddrinfo(res);
    return -1;
  }
  freeaddrinfo(res);
#else
  const char *path = getenv("PIBENCH_SOCKET");
  if (!path || !*path) {
    fprintf(stderr,
            "pibench-wiringpi: PIBENCH_SOCKET is not set.\n"
            "  This is the PiBench *virtual* wiringPi library. Run the program\n"
            "  from the PiBench laboratory, or set PIBENCH_SOCKET to a simulation\n"
            "  engine socket. It cannot drive real Raspberry Pi GPIO.\n");
    return -1;
  }
  struct sockaddr_un sa;
  memset(&sa, 0, sizeof sa);
  sa.sun_family = AF_UNIX;
  if (strlen(path) >= sizeof sa.sun_path) {
    fprintf(stderr, "pibench-wiringpi: socket path too long: %s\n", path);
    return -1;
  }
  strcpy(sa.sun_path, path);

#ifdef SOCK_CLOEXEC
  fd_t fd = socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
#else
  fd_t fd = socket(AF_UNIX, SOCK_STREAM, 0);
  if (!FD_IS_INVALID(fd))
    fcntl(fd, F_SETFD, FD_CLOEXEC);
#endif
  if (FD_IS_INVALID(fd)) {
    fprintf(stderr, "pibench-wiringpi: socket(): %s\n", strerror(errno));
    return -1;
  }
  if (connect(fd, (struct sockaddr *)&sa, sizeof sa) != 0) {
    fprintf(stderr, "pibench-wiringpi: cannot connect to %s: %s\n", path,
            strerror(errno));
    close(fd);
    return -1;
  }
#endif
  g_fd = fd;
  g_connected = 1;
  if (!g_irq_thread_started) {
    pthread_create(&g_irq_thread, NULL, irq_dispatch, NULL);
    pthread_detach(g_irq_thread);
    g_irq_thread_started = 1;
  }
  pthread_t th;
  pthread_create(&th, NULL, reader_thread, NULL);
  pthread_detach(th);
  return 0;
}

/* Send a request and wait for the matching reply.
 * `body` is the already-serialised operation, e.g. "\"op\":\"digital_read\",\"pin\":17".
 * Returns 0 and stores the reply value in *out on success. */
static int rpc(const char *body, long *out, char *errbuf, size_t errlen) {
  if (!g_connected)
    return -1;
  uint64_t now = now_us();
  uint64_t measured = t_last_rpc_done_us ? now - t_last_rpc_done_us : 0;
  /* For bit-banged buses, the delay the program actually asked for is the
   * authoritative pulse width.  It is immune to host scheduling jitter;
   * fall back to measured elapsed time when the program used sleep() directly
   * or did not call a WiringPi delay at all. */
  uint64_t gap = t_requested_delay_us ? t_requested_delay_us : measured;
  t_requested_delay_us = 0;

  char msg[IO_BUF];
  pthread_mutex_lock(&g_pend_lock);
  uint64_t id = g_next_id++;
  int slot = (int)(id % PEND_SLOTS);
  for (int i = 0; i < PEND_SLOTS; i++) {
    int cand = (slot + i) % PEND_SLOTS;
    if (!g_pend[cand].busy) {
      slot = cand;
      break;
    }
  }
  pending_t *s = &g_pend[slot];
  if (s->busy) {
    pthread_mutex_unlock(&g_pend_lock);
    if (errbuf)
      snprintf(errbuf, errlen, "too many in-flight GPIO requests");
    return -1;
  }
  s->busy = 1;
  s->id = id;
  s->ready = 0;
  s->ok = 0;
  s->value = 0;
  s->data_len = 0;
  s->error[0] = 0;
  pthread_mutex_unlock(&g_pend_lock);

  int n = snprintf(msg, sizeof msg,
                   "{\"id\":%llu,\"gap_us\":%llu,%s}\n",
                   (unsigned long long)id, (unsigned long long)gap, body);
  if (n <= 0 || (size_t)n >= sizeof msg) {
    pthread_mutex_lock(&g_pend_lock);
    s->busy = 0;
    pthread_mutex_unlock(&g_pend_lock);
    return -1;
  }

  pthread_mutex_lock(&g_write_lock);
  int wrc = write_all(msg, (size_t)n);
  pthread_mutex_unlock(&g_write_lock);
  if (wrc != 0) {
    pthread_mutex_lock(&g_pend_lock);
    s->busy = 0;
    pthread_mutex_unlock(&g_pend_lock);
    g_connected = 0;
    if (errbuf)
      snprintf(errbuf, errlen, "simulation engine connection lost");
    t_last_rpc_done_us = now_us();
    return -1;
  }

  pthread_mutex_lock(&g_pend_lock);
  while (!s->ready) {
    if (!g_connected)
      break;
    /* bounded wait: the engine ticks at 1 kHz, but never hang forever */
    struct timespec ts;
    clock_gettime(CLOCK_REALTIME, &ts);
    ts.tv_sec += 5;
    int rc = pthread_cond_timedwait(&g_pend_cv, &g_pend_lock, &ts);
    if (rc == ETIMEDOUT)
      break;
  }
  int ok = s->ready && s->ok;
  long value = s->value;
  char err[512];
  snprintf(err, sizeof err, "%s", s->error);
  s->busy = 0;
  pthread_mutex_unlock(&g_pend_lock);

  if (!ok) {
    if (errbuf)
      snprintf(errbuf, errlen, "%s", err[0] ? err : "request failed");
    t_last_rpc_done_us = now_us();
    return -1;
  }
  if (out)
    *out = value;
  t_last_rpc_done_us = now_us();
  return 0;
}

static void rpc_void(const char *body) {
  char err[256];
  if (rpc(body, NULL, err, sizeof err) != 0 && err[0]) {
    fprintf(stderr, "pibench-wiringpi: %s\n", err);
  }
}

static int rpc_checked(const char *body, long *out, const char *what) {
  char err[512];
  if (rpc(body, out, err, sizeof err) != 0) {
    fprintf(stderr, "pibench-wiringpi: %s: %s\n", what, err);
    return -1;
  }
  return 0;
}

/* Send a request and copy the reply's byte array into out.
 * Returns the number of bytes, or -1 on failure. */
static int rpc_bytes(const char *body, unsigned char *out, int outcap,
                     long *value, const char *what) {
  if (!g_connected)
    return -1;
  uint64_t now = now_us();
  uint64_t measured = t_last_rpc_done_us ? now - t_last_rpc_done_us : 0;
  uint64_t gap = t_requested_delay_us ? t_requested_delay_us : measured;
  t_requested_delay_us = 0;
  char msg[IO_BUF];
  pthread_mutex_lock(&g_pend_lock);
  uint64_t id = g_next_id++;
  int slot = (int)(id % PEND_SLOTS);
  for (int i = 0; i < PEND_SLOTS; i++) {
    int cand = (slot + i) % PEND_SLOTS;
    if (!g_pend[cand].busy) {
      slot = cand;
      break;
    }
  }
  pending_t *s = &g_pend[slot];
  if (s->busy) {
    pthread_mutex_unlock(&g_pend_lock);
    return -1;
  }
  s->busy = 1;
  s->id = id;
  s->ready = 0;
  s->ok = 0;
  s->value = 0;
  s->data_len = 0;
  s->error[0] = 0;
  pthread_mutex_unlock(&g_pend_lock);
  int n = snprintf(msg, sizeof msg,
                   "{\"id\":%llu,\"gap_us\":%llu,%s}\n",
                   (unsigned long long)id, (unsigned long long)gap, body);
  if (n <= 0 || (size_t)n >= sizeof msg) {
    pthread_mutex_lock(&g_pend_lock);
    s->busy = 0;
    pthread_mutex_unlock(&g_pend_lock);
    return -1;
  }
  pthread_mutex_lock(&g_write_lock);
  int wrc = write_all(msg, (size_t)n);
  pthread_mutex_unlock(&g_write_lock);
  if (wrc != 0) {
    pthread_mutex_lock(&g_pend_lock);
    s->busy = 0;
    pthread_mutex_unlock(&g_pend_lock);
    return -1;
  }
  pthread_mutex_lock(&g_pend_lock);
  while (!s->ready) {
    if (!g_connected)
      break;
    struct timespec ts;
    clock_gettime(CLOCK_REALTIME, &ts);
    ts.tv_sec += 5;
    if (pthread_cond_timedwait(&g_pend_cv, &g_pend_lock, &ts) == ETIMEDOUT)
      break;
  }
  int ok = s->ready && s->ok;
  int len = s->data_len;
  char err[512];
  snprintf(err, sizeof err, "%s", s->error);
  if (value)
    *value = s->value;
  if (ok && out && outcap > 0) {
    if (len > outcap)
      len = outcap;
    memcpy(out, s->data, (size_t)len);
  }
  s->busy = 0;
  pthread_mutex_unlock(&g_pend_lock);
  if (!ok) {
    if (err[0])
      fprintf(stderr, "pibench-wiringpi: %s: %s\n", what, err);
    t_last_rpc_done_us = now_us();
    return -1;
  }
  t_last_rpc_done_us = now_us();
  return len;
}

static void vdiag_send(const char *level, const char *msg) {
  if (!g_connected)
    return;
  char esc[1024];
  json_escape(msg, esc, sizeof esc);
  char body[1200];
  snprintf(body, sizeof body, "\"op\":\"diag\",\"level\":\"%s\",\"message\":\"%s\"",
           level, esc);
  char err[256];
  rpc(body, NULL, err, sizeof err);
}

static void vdiag(const char *fmt, ...) {
  char msg[768];
  va_list ap;
  va_start(ap, fmt);
  vsnprintf(msg, sizeof msg, fmt, ap);
  va_end(ap);
  fprintf(stderr, "pibench-wiringpi: %s\n", msg);
  vdiag_send("warn", msg);
}

/* ------------------------------------------------------------------ */
/* setup                                                               */
/* ------------------------------------------------------------------ */

static int do_setup(int numbering) {
  pthread_mutex_lock(&g_conn_lock);
  if (!g_connected) {
    if (connect_engine() != 0) {
      pthread_mutex_unlock(&g_conn_lock);
      return -1;
    }
  }
  if (!g_hello_sent) {
    char body[1024];
    char exe[512] = "student-program";
    FILE *f = fopen("/proc/self/comm", "r");
    if (f) {
      if (fgets(exe, sizeof exe, f)) {
        char *nl = strchr(exe, '\n');
        if (nl)
          *nl = 0;
      }
      fclose(f);
    }
    char esc[700];
    json_escape(exe, esc, sizeof esc);
    snprintf(body, sizeof body,
             "\"op\":\"hello\",\"pid\":%d,\"argv\":[\"%s\"]", (int)getpid(),
             esc);
    if (rpc_checked(body, NULL, "hello") != 0) {
      pthread_mutex_unlock(&g_conn_lock);
      return -1;
    }
    g_hello_sent = 1;
  }
  const char *nname = numbering == WPI_MODE_GPIO ? "gpio"
                      : numbering == WPI_MODE_PHYS ? "phys"
                                                   : "wpi";
  char body[128];
  snprintf(body, sizeof body, "\"op\":\"setup\",\"numbering\":\"%s\"", nname);
  if (rpc_checked(body, NULL, "setup") != 0) {
    pthread_mutex_unlock(&g_conn_lock);
    return -1;
  }
  g_numbering = numbering;
  g_setup_done = 1;
  /* real wiringPi starts millis()/micros() at setup time */
  g_epoch_us = now_us();
  pthread_mutex_unlock(&g_conn_lock);
  return 0;
}

int wiringPiSetup(void) { return do_setup(WPI_MODE_PINS); }
int wiringPiSetupGpio(void) { return do_setup(WPI_MODE_GPIO); }
int wiringPiSetupPhys(void) { return do_setup(WPI_MODE_PHYS); }

int wiringPiSetupSys(void) {
  vdiag_send(
      "info",
      "wiringPiSetupSys() mapped to BCM numbering in the virtual laboratory");
  return do_setup(WPI_MODE_GPIO);
}

int wiringPiSetupPinType(enum WPI_PIN_TYPE pinType) {
  switch (pinType) {
  case WPI_PIN_BCM: return wiringPiSetupGpio();
  case WPI_PIN_WPI: return wiringPiSetup();
  case WPI_PIN_PHYS: return wiringPiSetupPhys();
  }
  return -1;
}

/* ------------------------------------------------------------------ */
/* GPIO                                                                */
/* ------------------------------------------------------------------ */

static int pin_valid(int pin) {
  if (pin < 0 || pin > 63) {
    vdiag("invalid pin number %d", pin);
    return 0;
  }
  return 1;
}

static void require_setup(const char *fn) {
  if (!g_setup_done) {
    vdiag("%s() called before a wiringPiSetup*() call", fn);
  }
}

void pinMode(int pin, int mode) {
  require_setup("pinMode");
  if (!pin_valid(pin))
    return;
  char body[128];
  snprintf(body, sizeof body, "\"op\":\"pin_mode\",\"pin\":%d,\"mode\":%d", pin,
           mode);
  rpc_void(body);
}

void pullUpDnControl(int pin, int pud) {
  require_setup("pullUpDnControl");
  if (!pin_valid(pin))
    return;
  char body[128];
  snprintf(body, sizeof body, "\"op\":\"pull_up_dn\",\"pin\":%d,\"pud\":%d",
           pin, pud);
  rpc_void(body);
}

int digitalRead(int pin) {
  require_setup("digitalRead");
  if (!pin_valid(pin))
    return 0;
  char body[96];
  long v = 0;
  snprintf(body, sizeof body, "\"op\":\"digital_read\",\"pin\":%d", pin);
  if (rpc_checked(body, &v, "digitalRead") != 0)
    return 0;
  return (int)v;
}

void digitalWrite(int pin, int value) {
  require_setup("digitalWrite");
  if (!pin_valid(pin))
    return;
  char body[128];
  snprintf(body, sizeof body,
           "\"op\":\"digital_write\",\"pin\":%d,\"value\":%d", pin,
           value ? 1 : 0);
  rpc_void(body);
}

void pwmWrite(int pin, int value) {
  require_setup("pwmWrite");
  if (!pin_valid(pin))
    return;
  char body[128];
  snprintf(body, sizeof body, "\"op\":\"pwm_write\",\"pin\":%d,\"value\":%u",
           pin, value < 0 ? 0u : (unsigned)value);
  rpc_void(body);
}

void pwmSetMode(int mode) {
  g_pwm_mode = mode;
  char body[96];
  snprintf(body, sizeof body, "\"op\":\"pwm_set_mode\",\"mode\":%d", mode);
  rpc_void(body);
}

void pwmSetRange(unsigned int range) {
  g_pwm_range = range;
  char body[96];
  snprintf(body, sizeof body, "\"op\":\"pwm_set_range\",\"range\":%u", range);
  rpc_void(body);
}

void pwmSetClock(int divisor) {
  g_pwm_clock = divisor;
  char body[96];
  snprintf(body, sizeof body, "\"op\":\"pwm_set_clock\",\"clock\":%d", divisor);
  rpc_void(body);
}

void digitalWriteByte(int value) {
  /* wiringPi writes the low 8 wiringPi-numbered pins */
  for (int i = 0; i < 8; i++)
    digitalWrite(i, (value >> i) & 1);
}

unsigned int digitalReadByte(void) {
  unsigned int v = 0;
  for (int i = 0; i < 8; i++)
    if (digitalRead(i))
      v |= (1u << i);
  return v;
}

void analogWrite(int pin, int value) {
  (void)pin;
  (void)value;
  vdiag("analogWrite() is not supported by the virtual laboratory "
        "(no DAC/PWM hardware abstraction in this build)");
}

int analogRead(int pin) {
  (void)pin;
  vdiag("analogRead() is not supported: the V0 laboratory has no ADC model. "
        "Use a digital sensor or an external ADC component.");
  return 0;
}

/* ------------------------------------------------------------------ */
/* interrupts                                                          */
/* ------------------------------------------------------------------ */

static int isr_register(int pin, int edge, void (*fn)(void),
                        void (*fn2)(struct WPIWfiStatus, void *), void *ud,
                        unsigned long debounce_us) {
  require_setup("wiringPiISR");
  if (!pin_valid(pin))
    return -1;
  if (edge < INT_EDGE_SETUP || edge > INT_EDGE_BOTH) {
    vdiag("wiringPiISR: invalid edge mode %d", edge);
    return -1;
  }
  pthread_mutex_lock(&g_isr_lock);
  int idx = -1;
  for (int i = 0; i < MAX_ISR; i++)
    if (!g_isr[i].used) {
      idx = i;
      break;
    }
  if (idx < 0) {
    pthread_mutex_unlock(&g_isr_lock);
    vdiag("wiringPiISR: too many handlers (max %d)", MAX_ISR);
    return -1;
  }
  uint32_t slot = (uint32_t)idx;
  g_isr[idx].used = 1;
  g_isr[idx].pin = -1;
  g_isr[idx].edge = edge;
  g_isr[idx].slot = slot;
  g_isr[idx].fn = fn;
  g_isr[idx].fn2 = fn2;
  g_isr[idx].userdata = ud;
  g_isr[idx].debounce_us = debounce_us;
  g_isr[idx].last_ts = 0;
  pthread_mutex_unlock(&g_isr_lock);

  char body[192];
  snprintf(body, sizeof body,
           "\"op\":\"isr\",\"pin\":%d,\"edge\":%d,\"slot\":%u,"
           "\"debounce_us\":%lu",
           pin, edge, slot, debounce_us);
  long bcm = -1;
  char err[512];
  if (rpc(body, &bcm, err, sizeof err) != 0) {
    fprintf(stderr, "pibench-wiringpi: wiringPiISR: %s\n", err);
    pthread_mutex_lock(&g_isr_lock);
    g_isr[idx].used = 0;
    pthread_mutex_unlock(&g_isr_lock);
    return -1;
  }
  pthread_mutex_lock(&g_isr_lock);
  g_isr[idx].pin = (int)bcm;
  pthread_mutex_unlock(&g_isr_lock);
  return 0;
}

int wiringPiISR(int pin, int mode, void (*function)(void)) {
  return isr_register(pin, mode, function, NULL, NULL, 0);
}

int wiringPiISR2(int pin, int edgeMode,
                 void (*function)(struct WPIWfiStatus wfiStatus, void *userdata),
                 unsigned long debounce_period_us, void *userdata) {
  return isr_register(pin, edgeMode, NULL, function, userdata,
                      debounce_period_us);
}

int wiringPiISRStop(int pin) {
  pthread_mutex_lock(&g_isr_lock);
  int found = -1;
  for (int i = 0; i < MAX_ISR; i++) {
    if (g_isr[i].used && g_isr[i].pin == pin) {
      found = i;
      break;
    }
  }
  if (found >= 0)
    g_isr[found].used = 0;
  pthread_mutex_unlock(&g_isr_lock);

  char body[96];
  snprintf(body, sizeof body, "\"op\":\"isr_stop\",\"pin\":%d", pin);
  rpc_void(body);
  return found >= 0 ? 0 : -1;
}

/* ------------------------------------------------------------------ */
/* timing                                                              */
/* ------------------------------------------------------------------ */

void delay(unsigned int ms) {
  t_requested_delay_us += (uint64_t)ms * 1000ull;
  os_sleep_ns((long)ms * 1000000L);
}

void delayMicrosecondsHard(unsigned int us) {
  t_requested_delay_us += us;
  uint64_t end = now_us() + us;
  while (now_us() < end) {
  }
}

void shiftOut(int dPin, int cPin, int order, int val) {
  require_setup("shiftOut");
  for (int i = 0; i < 8; i++) {
    int bit = (order == MSBFIRST) ? ((val >> (7 - i)) & 1) : ((val >> i) & 1);
    digitalWrite(dPin, bit ? HIGH : LOW);
    digitalWrite(cPin, HIGH);
    digitalWrite(cPin, LOW);
  }
}

unsigned char shiftIn(int dPin, int cPin, int order) {
  require_setup("shiftIn");
  unsigned char value = 0;
  for (int i = 0; i < 8; i++) {
    value |= (unsigned char)((digitalRead(dPin) ? 1 : 0) << i);
    digitalWrite(cPin, HIGH);
    digitalWrite(cPin, LOW);
  }
  if (order == MSBFIRST) {
    unsigned char r = 0;
    for (int i = 0; i < 8; i++)
      if (value & (1 << i)) r |= (unsigned char)(1 << (7 - i));
    return r;
  }
  return value;
}

void delayMicroseconds(unsigned int us) {
  if (us == 0)
    return;
  if (us < 100) {
    delayMicrosecondsHard(us);
    return;
  }
  t_requested_delay_us += us;
  os_sleep_ns((long)us * 1000L);
}

unsigned int millis(void) { return (unsigned int)((now_us() - g_epoch_us) / 1000ull); }

unsigned int micros(void) { return (unsigned int)(now_us() - g_epoch_us); }

unsigned long long piMicros64(void) { return now_us() - g_epoch_us; }

/* ------------------------------------------------------------------ */
/* board information                                                   */
/* ------------------------------------------------------------------ */

int piGpioLayout(void) { return 3; }
int piBoardRev(void) { return 3; }
int piBoard40Pin(void) { return 1; }
int piRP1Model(void) { return 0; }

void piBoardId(int *model, int *rev, int *mem, int *maker, int *overVolted) {
  if (model)
    *model = PI_MODEL_4B;
  if (rev)
    *rev = 0xd03114;
  if (mem)
    *mem = 4096;
  if (maker)
    *maker = 0;
  if (overVolted)
    *overVolted = 0;
}

/* WiringPi numbering -> BCM (40-pin revision 2 / B+ / Pi 3 / Pi 4). */
static const int pinToGpioR2[64] = {
    17, 18, 27, 22, 23, 24, 25, 4, 2, 3, 8, 7, 10, 9, 11, 14,
    15, 28, 29, 30, 31, 5, 6, 13, 19, 26, 12, 16, 20, 21, 0, 1,
    -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1,
    -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1};

/* Physical pin -> BCM for the 40-pin header. */
static const int physToGpioR2[64] = {
    -1, -1, -1, 2,  -1, 3,  -1, 4,  14, -1, 15, 17, 18, 27, -1, 22,
    23, -1, 24, 10, -1, 9,  25, 11, 8,  -1, 7,  0,  1,  5,  -1, 6,
    12, 13, -1, 19, 16, 26, 20, -1, 21, -1, -1, -1, -1, -1, -1, -1,
    -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1, -1};

int wpiPinToGpio(int wpiPin) {
  if (wpiPin < 0 || wpiPin > 63)
    return -1;
  return pinToGpioR2[wpiPin];
}

int physPinToGpio(int physPin) {
  if (physPin < 0 || physPin > 63)
    return -1;
  return physToGpioR2[physPin];
}

/* ------------------------------------------------------------------ */
/* threads / misc                                                      */
/* ------------------------------------------------------------------ */

int piHiPri(const int pri) {
  (void)pri;
  return 0; /* priorities are not meaningful inside the sandbox */
}

int piThreadCreate(void *(*fn)(void *)) {
  pthread_t th;
  if (pthread_create(&th, NULL, fn, NULL) != 0)
    return -1;
  pthread_detach(th);
  return 0;
}

static pthread_mutex_t g_pi_locks[4] = {
    PTHREAD_MUTEX_INITIALIZER, PTHREAD_MUTEX_INITIALIZER,
    PTHREAD_MUTEX_INITIALIZER, PTHREAD_MUTEX_INITIALIZER};

void piLock(int key) {
  if (key >= 0 && key < 4)
    pthread_mutex_lock(&g_pi_locks[key]);
}

void piUnlock(int key) {
  if (key >= 0 && key < 4)
    pthread_mutex_unlock(&g_pi_locks[key]);
}

int wiringPiGpioDeviceGetFd(void) { return -1; }

/* ------------------------------------------------------------------ */
/* unsupported subsystems: explicit diagnostics, never silent no-ops    */
/* ------------------------------------------------------------------ */

void pwmToneWrite(int pin, int freq) {
  (void)pin;
  (void)freq;
  vdiag("pwmToneWrite() is not supported by the V0 virtual laboratory");
}

void pinModeAlt(int pin, int mode) {
  (void)pin;
  (void)mode;
  vdiag("pinModeAlt() is not supported by the V0 virtual laboratory");
}

int getAlt(int pin) {
  (void)pin;
  vdiag("getAlt() is not supported by the V0 virtual laboratory");
  return -1;
}

void setPadDrive(int group, int value) {
  (void)group;
  (void)value;
  vdiag("setPadDrive() is not supported by the V0 virtual laboratory");
}

int softToneCreate(int pin) {
  require_setup("softToneCreate");
  (void)pin;
  return 0;
}
void softToneWrite(int pin, int freq) {
  require_setup("softToneWrite");
  char body[128];
  snprintf(body, sizeof body, "\"op\":\"tone_write\",\"pin\":%d,\"frequency\":%d",
           pin, freq);
  rpc_void(body);
}
void softToneStop(int pin) { softToneWrite(pin, 0); }

/* ------------------------------------------------------------------ */
/* I2C                                                                 */
/* ------------------------------------------------------------------ */

int wiringPiI2CSetup(int devId) {
  require_setup("wiringPiI2CSetup");
  long fd = -1;
  char body[128];
  snprintf(body, sizeof body, "\"op\":\"i2c_setup\",\"dev_id\":%d", devId);
  if (rpc_checked(body, &fd, "wiringPiI2CSetup") != 0)
    return -1;
  return (int)fd;
}
int wiringPiI2CRead(int fd) {
  long v = -1;
  char body[128];
  snprintf(body, sizeof body, "\"op\":\"i2c_read\",\"fd\":%d,\"len\":1", fd);
  if (rpc_checked(body, &v, "wiringPiI2CRead") != 0)
    return -1;
  return (int)v;
}
int wiringPiI2CWrite(int fd, int data) {
  char body[160];
  snprintf(body, sizeof body,
           "\"op\":\"i2c_write\",\"fd\":%d,\"data\":[%d]", fd, data & 0xFF);
  return rpc_checked(body, NULL, "wiringPiI2CWrite");
}
int wiringPiI2CWriteReg8(int fd, int reg, int value) {
  char body[192];
  snprintf(body, sizeof body,
           "\"op\":\"i2c_write_reg8\",\"fd\":%d,\"reg\":%d,\"value\":%d", fd,
           reg & 0xFF, value & 0xFF);
  return rpc_checked(body, NULL, "wiringPiI2CWriteReg8");
}
int wiringPiI2CWriteReg16(int fd, int reg, int value) {
  char body[192];
  snprintf(body, sizeof body,
           "\"op\":\"i2c_write_reg16\",\"fd\":%d,\"reg\":%d,\"value\":%d", fd,
           reg & 0xFF, value & 0xFFFF);
  return rpc_checked(body, NULL, "wiringPiI2CWriteReg16");
}
int wiringPiI2CReadReg8(int fd, int reg) {
  long v = -1;
  char body[192];
  snprintf(body, sizeof body,
           "\"op\":\"i2c_read_reg8\",\"fd\":%d,\"reg\":%d", fd, reg & 0xFF);
  if (rpc_checked(body, &v, "wiringPiI2CReadReg8") != 0)
    return -1;
  return (int)v;
}
int wiringPiI2CReadReg16(int fd, int reg) {
  long v = -1;
  char body[192];
  snprintf(body, sizeof body,
           "\"op\":\"i2c_read_reg16\",\"fd\":%d,\"reg\":%d", fd, reg & 0xFF);
  if (rpc_checked(body, &v, "wiringPiI2CReadReg16") != 0)
    return -1;
  return (int)v;
}

/* ------------------------------------------------------------------ */
/* SPI                                                                 */
/* ------------------------------------------------------------------ */

int wiringPiSPISetupMode(int channel, int speed, int mode);

int wiringPiSPISetup(int channel, int speed) {
  return wiringPiSPISetupMode(channel, speed, 0);
}
int wiringPiSPISetupMode(int channel, int speed, int mode) {
  require_setup("wiringPiSPISetup");
  long v = -1;
  char body[192];
  snprintf(body, sizeof body,
           "\"op\":\"spi_setup\",\"channel\":%d,\"speed\":%d,\"mode\":%d",
           channel, speed, mode);
  if (rpc_checked(body, &v, "wiringPiSPISetup") != 0)
    return -1;
  return (int)v;
}
int wiringPiSPIDataRW(int channel, unsigned char *data, int len) {
  if (!data || len <= 0 || len > 480)
    return -1;
  char body[4096];
  int off = snprintf(body, sizeof body,
                     "\"op\":\"spi_data_rw\",\"channel\":%d,\"data\":[", channel);
  for (int i = 0; i < len && off < (int)sizeof body - 8; i++) {
    off += snprintf(body + off, sizeof body - (size_t)off, "%s%d",
                    i ? "," : "", data[i]);
  }
  snprintf(body + off, sizeof body - (size_t)off, "]");
  int n = rpc_bytes(body, data, len, NULL, "wiringPiSPIDataRW");
  return n < 0 ? -1 : n;
}

/* ------------------------------------------------------------------ */
/* serial                                                              */
/* ------------------------------------------------------------------ */

int serialOpen(const char *device, int baud) {
  require_setup("serialOpen");
  char esc[256];
  json_escape(device ? device : "", esc, sizeof esc);
  long fd = -1;
  char body[512];
  snprintf(body, sizeof body,
           "\"op\":\"serial_open\",\"device\":\"%s\",\"baud\":%d", esc,
           baud);
  if (rpc_checked(body, &fd, "serialOpen") != 0)
    return -1;
  return (int)fd;
}
void serialClose(int fd) {
  char body[128];
  snprintf(body, sizeof body, "\"op\":\"serial_close\",\"fd\":%d", fd);
  rpc_void(body);
}
void serialPutchar(int fd, unsigned char c) {
  char body[160];
  snprintf(body, sizeof body,
           "\"op\":\"serial_write\",\"fd\":%d,\"data\":[%u]", fd, c);
  rpc_void(body);
}
void serialPuts(int fd, const char *s) {
  if (!s)
    return;
  size_t len = strlen(s);
  if (len > 4000)
    len = 4000;
  char body[8192];
  int off = snprintf(body, sizeof body,
                     "\"op\":\"serial_write\",\"fd\":%d,\"data\":[", fd);
  for (size_t i = 0; i < len && off < (int)sizeof body - 8; i++) {
    off += snprintf(body + off, sizeof body - (size_t)off, "%s%u",
                    i ? "," : "", (unsigned char)s[i]);
  }
  snprintf(body + off, sizeof body - (size_t)off, "]");
  rpc_void(body);
}
void serialPrintf(int fd, const char *fmt, ...) {
  char buf[4096];
  va_list ap;
  va_start(ap, fmt);
  vsnprintf(buf, sizeof buf, fmt, ap);
  va_end(ap);
  serialPuts(fd, buf);
}
int serialDataAvail(int fd) {
  long v = 0;
  char body[128];
  snprintf(body, sizeof body, "\"op\":\"serial_avail\",\"fd\":%d", fd);
  if (rpc_checked(body, &v, "serialDataAvail") != 0)
    return -1;
  return (int)v;
}
int serialGetchar(int fd) {
  long v = -1;
  char body[128];
  snprintf(body, sizeof body, "\"op\":\"serial_read\",\"fd\":%d", fd);
  if (rpc_checked(body, &v, "serialGetchar") != 0)
    return -1;
  return (int)v;
}

/* ------------------------------------------------------------------ */
/* software PWM                                                        */
/* ------------------------------------------------------------------ */

static int sp_range[64];
static int sp_value[64];
static pthread_mutex_t sp_lock = PTHREAD_MUTEX_INITIALIZER;

int softPwmCreate(int pin, int initialValue, int pwmRange) {
  require_setup("softPwmCreate");
  if (pin < 0 || pin > 63 || pwmRange <= 0) {
    vdiag("softPwmCreate: invalid pin %d or range %d", pin, pwmRange);
    return -1;
  }
  pthread_mutex_lock(&sp_lock);
  if (sp_range[pin] != 0) {
    pthread_mutex_unlock(&sp_lock);
    vdiag("softPwmCreate: pin %d already has a software PWM running", pin);
    return -1;
  }
  if (initialValue < 0)
    initialValue = 0;
  if (initialValue > pwmRange)
    initialValue = pwmRange;
  sp_range[pin] = pwmRange;
  sp_value[pin] = initialValue;
  pthread_mutex_unlock(&sp_lock);

  pinMode(pin, OUTPUT);
  digitalWrite(pin, LOW);

  char body[160];
  snprintf(body, sizeof body,
           "\"op\":\"soft_pwm_create\",\"pin\":%d,\"value\":%d,\"range\":%d",
           pin, initialValue, pwmRange);
  char err[256];
  if (rpc(body, NULL, err, sizeof err) != 0) {
    fprintf(stderr, "pibench-wiringpi: softPwmCreate: %s\n", err);
    pthread_mutex_lock(&sp_lock);
    sp_range[pin] = 0;
    pthread_mutex_unlock(&sp_lock);
    return -1;
  }
  return 0;
}

void softPwmWrite(int pin, int value) {
  if (pin < 0 || pin > 63)
    return;
  pthread_mutex_lock(&sp_lock);
  int range = sp_range[pin];
  if (range <= 0) {
    pthread_mutex_unlock(&sp_lock);
    vdiag("softPwmWrite: pin %d has no software PWM (call softPwmCreate)",
          pin);
    return;
  }
  if (value < 0)
    value = 0;
  if (value > range)
    value = range;
  sp_value[pin] = value;
  pthread_mutex_unlock(&sp_lock);

  char body[128];
  snprintf(body, sizeof body, "\"op\":\"soft_pwm_write\",\"pin\":%d,\"value\":%d",
           pin, value);
  rpc_void(body);
}

void softPwmStop(int pin) {
  if (pin < 0 || pin > 63)
    return;
  pthread_mutex_lock(&sp_lock);
  sp_range[pin] = 0;
  sp_value[pin] = 0;
  pthread_mutex_unlock(&sp_lock);
  char body[96];
  snprintf(body, sizeof body, "\"op\":\"soft_pwm_stop\",\"pin\":%d", pin);
  rpc_void(body);
}

/* ------------------------------------------------------------------ */
/* constructor                                                         */
/* ------------------------------------------------------------------ */

__attribute__((constructor)) static void pibench_wiringpi_init(void) {
#ifndef _WIN32
  signal(SIGPIPE, SIG_IGN);
#endif
  g_epoch_us = now_us();
}

__attribute__((destructor)) static void pibench_wiringpi_fini(void) {
  if (g_connected) {
    char body[] = "\"op\":\"bye\"";
    char err[64];
    rpc(body, NULL, err, sizeof err);
    g_connected = 0;
    if (!FD_IS_INVALID(g_fd))
      close(g_fd);
  }
}
