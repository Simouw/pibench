/*
 * PiBench stdout tracer (LD_PRELOAD).
 *
 * Every process writes to its own trace-<pid>.log while its real standard
 * output is forwarded unchanged.  The planner→driver pipeline can therefore be
 * observed without modifying the student's Bash script or C code.
 *
 * stdout is replaced by an unbuffered fopencookie stream; this catches printf,
 * puts and fprintf(stdout).  Direct write(1, ...) calls are caught as well.
 * Observation never changes the bytes or the exit status of the program.
 */
#define _GNU_SOURCE
#include <dlfcn.h>
#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/syscall.h>
#include <sys/types.h>
#include <unistd.h>

static int trace_fd = -1;
static ssize_t (*real_write)(int, const void *, size_t) = 0;

static void log_bytes(const char *buf, size_t len) {
  if (trace_fd < 0 || !buf || !len)
    return;
  size_t off = 0;
  while (off < len) {
    ssize_t w = syscall(SYS_write, trace_fd, buf + off, len - off);
    if (w <= 0)
      break;
    off += (size_t)w;
  }
}

static ssize_t cookie_write(void *cookie, const char *buf, size_t size) {
  (void)cookie;
  log_bytes(buf, size);
  size_t off = 0;
  while (off < size) {
    ssize_t w = syscall(SYS_write, STDOUT_FILENO, buf + off, size - off);
    if (w <= 0)
      break;
    off += (size_t)w;
  }
  return (ssize_t)size;
}

static int cookie_close(void *cookie) {
  (void)cookie;
  if (trace_fd >= 0) {
    close(trace_fd);
    trace_fd = -1;
  }
  return 0;
}

__attribute__((constructor)) static void pibench_trace_init(void) {
  const char *dir = getenv("PIBENCH_TRACE_DIR");
  if (!dir || !*dir)
    return;
  char path[512];
  int n = snprintf(path, sizeof path, "%s/trace-%ld.log", dir, (long)getpid());
  if (n <= 0 || (size_t)n >= sizeof path)
    return;
  trace_fd = open(path, O_WRONLY | O_CREAT | O_APPEND | O_CLOEXEC, 0600);
  if (trace_fd < 0)
    return;
  cookie_io_functions_t fns;
  memset(&fns, 0, sizeof fns);
  fns.write = cookie_write;
  fns.close = cookie_close;
  FILE *f = fopencookie(NULL, "w", fns);
  if (f) {
    setvbuf(f, NULL, _IONBF, 0);
    stdout = f;
  }
}

/* Direct write(1) calls bypass stdio; capture those too. */
ssize_t write(int fd, const void *buf, size_t count) {
  if (!real_write)
    real_write = (ssize_t (*)(int, const void *, size_t))dlsym(RTLD_NEXT, "write");
  if (!real_write)
    return -1;
  if (fd == STDOUT_FILENO && trace_fd >= 0)
    log_bytes((const char *)buf, count);
  return real_write(fd, buf, count);
}
