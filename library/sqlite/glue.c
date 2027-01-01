/* SQLite for programs on Linux, without the C library and without any other file. It is compiled
   on Windows with the calls of Windows, as Kinetica calls it; `make.kin` says how. The functions
   in `Host` come from `library/bases.kin`: one asks the kernel, the others give memory. */
#define SQLITE_API
#include "sqlite3.h"

typedef sqlite3_int64 i64;
typedef struct {
  i64 (*ask)(i64 number, i64 a, i64 b, i64 c, i64 d, i64 e, i64 f);
  void *(*get)(i64 size);
  void (*drop)(void *p);
  i64 (*me)(void);
  double (*log)(double x);
} Host;
static Host host;
int _fltused = 1;

/* ---- what C expects ---- */

#pragma function(memcpy, memmove, memset, memcmp, strlen, strcmp, strncmp)
void *memcpy(void *to, const void *from, size_t n) {
  char *a = to; const char *b = from;
  while (n >= 8) { *(__int64 __unaligned *)a = *(const __int64 __unaligned *)b; a += 8; b += 8; n -= 8; }
  while (n--) *a++ = *b++;
  return to;
}
void *memmove(void *to, const void *from, size_t n) {
  char *a = to; const char *b = from;
  if (a <= b || a >= b + n) return memcpy(to, from, n);
  while (n >= 8) { n -= 8; *(__int64 __unaligned *)(a + n) = *(const __int64 __unaligned *)(b + n); }
  while (n--) a[n] = b[n];
  return to;
}
void *memset(void *to, int c, size_t n) {
  char *a = to;
  __int64 all = 0x0101010101010101 * (c & 255);
  while (n >= 8) { *(__int64 __unaligned *)a = all; a += 8; n -= 8; }
  while (n--) *a++ = (char)c;
  return to;
}
int memcmp(const void *x, const void *y, size_t n) {
  const unsigned char *a = x, *b = y;
  while (n >= 8 && *(const __int64 __unaligned *)a == *(const __int64 __unaligned *)b) { a += 8; b += 8; n -= 8; }
  for (; n; a++, b++, n--) if (*a != *b) return *a - *b;
  return 0;
}
size_t strlen(const char *s) { const char *a = s; while (*s) s++; return s - a; }
int strcmp(const char *a, const char *b) {
  while (*a && *a == *b) a++, b++;
  return (unsigned char)*a - (unsigned char)*b;
}
int strncmp(const char *a, const char *b, size_t n) {
  for (; n; a++, b++, n--) if (*a != *b || !*a) return (unsigned char)*a - (unsigned char)*b;
  return 0;
}
static int has(const char *s, char c) { for (; *s; s++) if (*s == c) return 1; return 0; }
size_t strcspn(const char *s, const char *no) { size_t n = 0; while (s[n] && !has(no, s[n])) n++; return n; }
size_t strspn(const char *s, const char *yes) { size_t n = 0; while (s[n] && has(yes, s[n])) n++; return n; }
const char *strchr_(const char *s, int c) { for (;; s++) { if (*s == (char)c) return s; if (!*s) return 0; } }
const char *strrchr_(const char *s, int c) { const char *r = 0; for (;; s++) { if (*s == (char)c) r = s; if (!*s) return r; } }
#pragma comment(linker, "/ALTERNATENAME:strchr=strchr_")
#pragma comment(linker, "/ALTERNATENAME:strrchr=strrchr_")

const void *memchr_(const void *p, int c, size_t n) { const unsigned char *s = p; for (; n; s++, n--) if (*s == (unsigned char)c) return s; return 0; }
#pragma comment(linker, "/ALTERNATENAME:memchr=memchr_")
int _dsign(double x) { return *(__int64 *)&x < 0 ? 0x8000 : 0; }
double log_(double x) { return host.log(x); }
#pragma comment(linker, "/ALTERNATENAME:log=log_")
/* A heap: never slow, and needs no memory. */
static void swap(char *a, char *b, size_t n) { while (n--) { char c = *a; *a++ = *b; *b++ = c; } }
static void sink(char *p, size_t i, size_t n, size_t z, int (*f)(const void *, const void *)) {
  size_t k;
  while ((k = 2 * i + 1) < n) {
    if (k + 1 < n && f(p + k * z, p + (k + 1) * z) < 0) k++;
    if (f(p + i * z, p + k * z) >= 0) return;
    swap(p + i * z, p + k * z, z);
    i = k;
  }
}
void qsort(void *v, size_t n, size_t z, int (*f)(const void *, const void *)) {
  char *p = v; size_t i;
  for (i = n / 2; i-- > 0;) sink(p, i, n, z, f);
  for (i = n; i > 1;) { i--; swap(p, p + i * z, z); sink(p, 0, i, z, f); }
}

/* ---- the kernel ---- */

enum { E_INTR = -4, E_AGAIN = -11, E_ACCES = -13, E_ISDIR = -21, E_NOENT = -2, E_NOSPC = -28 };
static i64 ask(i64 n, i64 a, i64 b, i64 c, i64 d) {
  i64 r;
  do r = host.ask(n, a, b, c, d, 0, 0); while (r == E_INTR);
  return r;
}
#define P(x) ((i64)(x))
static int bad(i64 r) { return r < 0 && r > -4096; }
static i64 open_file(const char *name, i64 how, i64 mode) { return ask(257, -100, P(name), how | 02000000, mode); }
static void shut(i64 fd) { host.ask(3, fd, 0, 0, 0, 0, 0); }

/* A lock of the open file, not of the whole program: two connections of one program keep each
   other out, and other programs with SQLite see it as they see their own. */
static i64 lock_bytes(i64 fd, int kind, i64 from, i64 n) {
  struct { short kind, whence; int pad; i64 from, n; int pid, pad2; } l;
  memset(&l, 0, sizeof l);
  l.kind = (short)kind; l.from = from; l.n = n;
  return ask(72, fd, 37, P(&l), 0);
}
enum { READ = 0, WRITE = 1, FREE = 2 };
static int lock_error(i64 r) { return r == E_AGAIN || r == E_ACCES ? SQLITE_BUSY : SQLITE_IOERR_LOCK; }

/* ---- files ---- */

/* The index of a log, in memory that all programs with this database share */
typedef struct { i64 fd; int count, size; void **parts; int may_write; } Shared;
typedef struct {
  sqlite3_file base;
  i64 fd;
  int level, error, step;
  const char *name;       /* stays as long as the file is open */
  Shared *shared;
} File;

static int f_close(sqlite3_file *p) {
  File *f = (File *)p;
  if (f->fd >= 0) shut(f->fd);
  f->fd = -1;
  return SQLITE_OK;
}
static int f_read(sqlite3_file *p, void *to, int n, i64 at) {
  File *f = (File *)p; int have = 0;
  while (have < n) {
    i64 r = ask(17, f->fd, P((char *)to + have), n - have, at + have);
    if (bad(r)) { f->error = (int)-r; return SQLITE_IOERR_READ; }
    if (r == 0) { memset((char *)to + have, 0, n - have); return SQLITE_IOERR_SHORT_READ; }
    have += (int)r;
  }
  return SQLITE_OK;
}
static int f_write(sqlite3_file *p, const void *from, int n, i64 at) {
  File *f = (File *)p; int done = 0;
  while (done < n) {
    i64 r = ask(18, f->fd, P((const char *)from + done), n - done, at + done);
    if (bad(r) || r == 0) { f->error = (int)-r; return r == E_NOSPC || r == 0 ? SQLITE_FULL : SQLITE_IOERR_WRITE; }
    done += (int)r;
  }
  return SQLITE_OK;
}
static int f_cut(sqlite3_file *p, i64 n) {
  File *f = (File *)p; i64 r;
  if (f->step > 0) n = (n + f->step - 1) / f->step * f->step;
  r = ask(77, f->fd, n, 0, 0);
  if (bad(r)) { f->error = (int)-r; return SQLITE_IOERR_TRUNCATE; }
  return SQLITE_OK;
}
/* The folder too, so that a new or a deleted name is there after the power was gone. */
static int keep_folder(const char *name) {
  char d[4100]; size_t n = strlen(name); i64 fd;
  if (n > 4096) return SQLITE_OK;
  memcpy(d, name, n + 1);
  while (n > 1 && d[n - 1] != '/') n--;
  if (n > 1) n--;
  d[n] = 0;
  if (d[0] != '/') { d[0] = '.'; d[1] = 0; }
  fd = open_file(d, 0200000, 0);
  if (!bad(fd)) { ask(74, fd, 0, 0, 0); shut(fd); }
  return SQLITE_OK;
}
static int f_sync(sqlite3_file *p, int how) {
  File *f = (File *)p; i64 r = ask(how & SQLITE_SYNC_DATAONLY ? 75 : 74, f->fd, 0, 0, 0);
  if (bad(r)) { f->error = (int)-r; return SQLITE_IOERR_FSYNC; }
  if (f->level < 0) { keep_folder(f->name); f->level = 0; }
  return SQLITE_OK;
}
/* What the kernel says about a file: 144 bytes, the size at 48, the mode at 24 */
typedef struct { i64 w[18]; } About;
static int f_size(sqlite3_file *p, i64 *n) {
  File *f = (File *)p; About a; i64 r = ask(5, f->fd, P(&a), 0, 0);
  if (bad(r)) { f->error = (int)-r; return SQLITE_IOERR_FSTAT; }
  *n = a.w[6];
  return SQLITE_OK;
}

#define PENDING 0x40000000
#define RESERVED (PENDING + 1)
#define SHARED_AT (PENDING + 2)
#define SHARED_N 510
static int f_lock(sqlite3_file *p, int want) {
  File *f = (File *)p; i64 r;
  if (f->level < 0) f->level = 0;
  if (f->level >= want) return SQLITE_OK;
  if (want == SQLITE_LOCK_SHARED) {
    /* Somebody who waits to write holds this one; nobody new may read then. */
    r = lock_bytes(f->fd, READ, PENDING, 1);
    if (!bad(r)) { r = lock_bytes(f->fd, READ, SHARED_AT, SHARED_N); lock_bytes(f->fd, FREE, PENDING, 1); }
  } else if (want == SQLITE_LOCK_RESERVED) r = lock_bytes(f->fd, WRITE, RESERVED, 1);
  else {
    r = 0;
    if (f->level < SQLITE_LOCK_PENDING) {
      r = lock_bytes(f->fd, WRITE, PENDING, 1);
      if (!bad(r)) f->level = SQLITE_LOCK_PENDING;
    }
    if (!bad(r) && want == SQLITE_LOCK_EXCLUSIVE) r = lock_bytes(f->fd, WRITE, SHARED_AT, SHARED_N);
  }
  if (bad(r)) { f->error = (int)-r; return lock_error(r); }
  f->level = want;
  return SQLITE_OK;
}
static int f_unlock(sqlite3_file *p, int to) {
  File *f = (File *)p; i64 r = 0;
  if (f->level <= to) return SQLITE_OK;
  if (to == SQLITE_LOCK_SHARED) {
    if (f->level == SQLITE_LOCK_EXCLUSIVE) r = lock_bytes(f->fd, READ, SHARED_AT, SHARED_N);
    if (!bad(r)) r = lock_bytes(f->fd, FREE, PENDING, 2);
  } else r = lock_bytes(f->fd, FREE, PENDING, 2 + SHARED_N);
  if (bad(r)) { f->error = (int)-r; return SQLITE_IOERR_UNLOCK; }
  f->level = to;
  return SQLITE_OK;
}
static int f_is_reserved(sqlite3_file *p, int *out) {
  File *f = (File *)p;
  struct { short kind, whence; int pad; i64 from, n; int pid, pad2; } l;
  *out = 0;
  if (f->level >= SQLITE_LOCK_RESERVED) { *out = 1; return SQLITE_OK; }
  memset(&l, 0, sizeof l);
  l.kind = WRITE; l.from = RESERVED; l.n = 1;
  if (bad(ask(72, f->fd, 36, P(&l), 0))) return SQLITE_IOERR_CHECKRESERVEDLOCK;
  *out = l.kind != FREE;
  return SQLITE_OK;
}
static int temp_name(char *out);
static int f_control(sqlite3_file *p, int what, void *arg) {
  File *f = (File *)p;
  switch (what) {
    case SQLITE_FCNTL_LOCKSTATE: *(int *)arg = f->level < 0 ? 0 : f->level; return SQLITE_OK;
    case SQLITE_FCNTL_LAST_ERRNO: *(int *)arg = f->error; return SQLITE_OK;
    case SQLITE_FCNTL_CHUNK_SIZE: f->step = *(int *)arg; return SQLITE_OK;
    case SQLITE_FCNTL_HAS_MOVED: {
      About a, b;
      *(int *)arg = f->name && (bad(ask(4, P(f->name), P(&a), 0, 0)) || bad(ask(5, f->fd, P(&b), 0, 0)) || a.w[1] != b.w[1]);
      return SQLITE_OK;
    }
    case SQLITE_FCNTL_TEMPFILENAME: {
      char *t = sqlite3_malloc(4096);
      if (!t) return SQLITE_NOMEM;
      temp_name(t);
      *(char **)arg = t;
      return SQLITE_OK;
    }
  }
  return SQLITE_NOTFOUND;
}
static int f_sector(sqlite3_file *p) { return 4096; }
static int f_traits(sqlite3_file *p) { return SQLITE_IOCAP_POWERSAFE_OVERWRITE | SQLITE_IOCAP_SUBPAGE_READ; }

/* ---- the shared index ---- */

#define ALL_AT ((22 + SQLITE_SHM_NLOCK) * 4)
#define ALIVE (ALL_AT + SQLITE_SHM_NLOCK)
static void shared_end(Shared *s) {
  int i;
  for (i = 0; i < s->count; i++) ask(11, P(s->parts[i]), s->size, 0, 0);
  sqlite3_free(s->parts);
  if (s->fd >= 0) shut(s->fd);
  sqlite3_free(s);
}
static int shared_begin(File *f) {
  char *name; i64 r; About a, b; Shared *s = sqlite3_malloc(sizeof *s);
  if (!s) return SQLITE_NOMEM;
  memset(s, 0, sizeof *s);
  s->fd = -1;
  name = sqlite3_mprintf("%s-shm", f->name);
  if (!name) { shared_end(s); return SQLITE_NOMEM; }
  for (;;) {
    r = bad(ask(5, f->fd, P(&a), 0, 0)) ? -1 : open_file(name, 0102, a.w[3] & 0777);
    s->may_write = 1;
    if (bad(r)) { r = open_file(name, 0, 0); s->may_write = 0; }
    if (bad(r)) { sqlite3_free(name); shared_end(s); return SQLITE_CANTOPEN; }
    s->fd = r;
    /* The first one here begins anew: nobody else knows what is in it. */
    if (s->may_write && !bad(lock_bytes(s->fd, WRITE, ALIVE, 1))) r = ask(77, s->fd, 3, 0, 0);
    else r = 0;
    if (!bad(r)) r = lock_bytes(s->fd, READ, ALIVE, 1);
    /* It may have been deleted between opening and locking. */
    if (!bad(r) && !bad(ask(5, s->fd, P(&a), 0, 0)) && !bad(ask(4, P(name), P(&b), 0, 0)) && a.w[1] == b.w[1]) break;
    if (bad(r)) { sqlite3_free(name); shared_end(s); return lock_error(r); }
    shut(s->fd);
    s->fd = -1;
  }
  sqlite3_free(name);
  f->shared = s;
  return SQLITE_OK;
}
static int f_map(sqlite3_file *p, int part, int size, int more, void volatile **out) {
  File *f = (File *)p; Shared *s; About a; i64 r; int rc;
  *out = 0;
  if (!f->shared && (rc = shared_begin(f))) return rc;
  s = f->shared;
  s->size = size;
  while (s->count <= part) {
    i64 need = (i64)(s->count + 1) * size; void **v;
    if (bad(ask(5, s->fd, P(&a), 0, 0))) return SQLITE_IOERR_SHMSIZE;
    if (a.w[6] < need) {
      if (!more) return s->may_write ? SQLITE_OK : SQLITE_READONLY;
      /* Real room on the disk now: later it would be a crash and not an error. */
      r = ask(285, s->fd, 0, 0, need);
      if (r == -95 || r == -38) r = ask(77, s->fd, need, 0, 0);
      if (bad(r)) return SQLITE_IOERR_SHMSIZE;
    }
    v = sqlite3_realloc(s->parts, (s->count + 1) * (int)sizeof *v);
    if (!v) return SQLITE_IOERR_NOMEM;
    s->parts = v;
    r = host.ask(9, 0, size, s->may_write ? 3 : 1, 1, s->fd, (i64)s->count * size);
    if (bad(r)) return SQLITE_IOERR_SHMMAP;
    s->parts[s->count++] = (void *)r;
  }
  *out = s->parts[part];
  return s->may_write ? SQLITE_OK : SQLITE_READONLY;
}
static int f_shared_lock(sqlite3_file *p, int from, int n, int how) {
  File *f = (File *)p; i64 r;
  if (!f->shared) return SQLITE_IOERR_SHMLOCK;
  r = lock_bytes(f->shared->fd, how & SQLITE_SHM_UNLOCK ? FREE : how & SQLITE_SHM_EXCLUSIVE ? WRITE : READ, ALL_AT + from, n);
  return bad(r) ? (r == E_AGAIN || r == E_ACCES ? SQLITE_BUSY : SQLITE_IOERR_SHMLOCK) : SQLITE_OK;
}
long _InterlockedOr(long volatile *, long);
#pragma intrinsic(_InterlockedOr)
static void f_barrier(sqlite3_file *p) { long volatile x = 0; _InterlockedOr(&x, 0); }
static int f_unmap(sqlite3_file *p, int drop) {
  File *f = (File *)p;
  if (!f->shared) return SQLITE_OK;
  /* Only the last one may delete it. */
  if (drop && !bad(lock_bytes(f->shared->fd, WRITE, ALIVE, 1))) {
    char *name = sqlite3_mprintf("%s-shm", f->name);
    if (name) ask(87, P(name), 0, 0, 0);
    sqlite3_free(name);
  }
  shared_end(f->shared);
  f->shared = 0;
  return SQLITE_OK;
}

static const sqlite3_io_methods files = {2, f_close, f_read, f_write, f_cut, f_sync, f_size, f_lock, f_unlock, f_is_reserved,
  f_control, f_sector, f_traits, f_map, f_shared_lock, f_barrier, f_unmap};

/* ---- names ---- */

static int v_random(sqlite3_vfs *v, int n, char *to) {
  int have = 0;
  memset(to, 0, n);
  while (have < n) { i64 r = ask(318, P(to + have), n - have > 256 ? 256 : n - have, 0, 0); if (bad(r) || r == 0) break; have += (int)r; }
  return have;
}
static int temp_name(char *out) {
  static const char *places[] = {"/var/tmp", "/tmp", "."};
  const char *d = "."; unsigned char r[16]; int i;
  for (i = 0; i < 3; i++) if (!bad(ask(21, P(places[i]), 3, 0, 0))) { d = places[i]; break; }
  v_random(0, 16, (char *)r);
  sqlite3_snprintf(64, out, "%s/kin_%llx%llx", d, *(i64 *)r, *(i64 *)(r + 8));
  return SQLITE_OK;
}
static int v_open(sqlite3_vfs *v, const char *name, sqlite3_file *p, int how, int *got) {
  File *f = (File *)p; i64 flags, fd, mode = 0644; char t[4096];
  memset(f, 0, sizeof *f);
  f->fd = -1;
  if (!name) { temp_name(t); name = t; how |= SQLITE_OPEN_DELETEONCLOSE | SQLITE_OPEN_EXCLUSIVE | SQLITE_OPEN_CREATE; mode = 0600; }
  flags = how & SQLITE_OPEN_READWRITE ? 2 : 0;
  if (how & SQLITE_OPEN_CREATE) flags |= 0100;
  if (how & SQLITE_OPEN_EXCLUSIVE) flags |= 0200 | 0400000;
  if (how & SQLITE_OPEN_NOFOLLOW) flags |= 0400000;
  if (how & (SQLITE_OPEN_WAL | SQLITE_OPEN_MAIN_JOURNAL) && name != t) {
    /* A journal may be read by those who may read the database. */
    size_t n = strlen(name); About a;
    while (n && name[n] != '-') n--;
    if (n && n < sizeof t) { memcpy(t, name, n); t[n] = 0; if (!bad(ask(4, P(t), P(&a), 0, 0))) mode = a.w[3] & 0777; }
  }
  fd = open_file(name, flags, mode);
  if (bad(fd) && fd != E_ISDIR && how & SQLITE_OPEN_READWRITE && !(how & SQLITE_OPEN_EXCLUSIVE)) {
    fd = open_file(name, 0, 0);
    if (!bad(fd)) how = (how & ~(SQLITE_OPEN_READWRITE | SQLITE_OPEN_CREATE)) | SQLITE_OPEN_READONLY;
  }
  if (bad(fd)) return SQLITE_CANTOPEN;
  f->fd = fd;
  f->name = name == t ? 0 : name;
  /* -1: new, so its folder has to be kept at the first sync */
  f->level = how & (SQLITE_OPEN_MAIN_JOURNAL | SQLITE_OPEN_SUPER_JOURNAL | SQLITE_OPEN_WAL) ? -1 : 0;
  if (how & SQLITE_OPEN_DELETEONCLOSE) ask(87, P(name), 0, 0, 0);
  f->base.pMethods = &files;
  if (got) *got = how;
  return SQLITE_OK;
}
static int v_delete(sqlite3_vfs *v, const char *name, int keep) {
  i64 r = ask(87, P(name), 0, 0, 0);
  if (bad(r)) return r == E_NOENT ? SQLITE_IOERR_DELETE_NOENT : SQLITE_IOERR_DELETE;
  if (keep & 1) keep_folder(name);
  return SQLITE_OK;
}
static int v_access(sqlite3_vfs *v, const char *name, int what, int *out) {
  About a;
  if (what == SQLITE_ACCESS_EXISTS) *out = !bad(ask(4, P(name), P(&a), 0, 0)) && ((a.w[3] & 0170000) != 0100000 || a.w[6] > 0);
  else *out = !bad(ask(21, P(name), 6, 0, 0));
  return SQLITE_OK;
}
static int v_full(sqlite3_vfs *v, const char *name, int n, char *out) {
  int at = 0, i = 0; char t[4096]; i64 r;
  /* A link and its file are one database, with one journal. */
  i64 fd = open_file(name, 010000000, 0);
  if (!bad(fd)) {
    char own[40];
    sqlite3_snprintf(40, own, "/proc/self/fd/%d", (int)fd);
    r = ask(89, P(own), P(t), sizeof t - 1, 0);
    shut(fd);
    if (!bad(r) && r > 0 && t[0] == '/') { t[r] = 0; if (r >= n) return SQLITE_CANTOPEN; memcpy(out, t, r + 1); return SQLITE_OK; }
  }
  if (name[0] != '/') {
    r = ask(79, P(t), sizeof t, 0, 0);
    if (bad(r)) return SQLITE_CANTOPEN;
    at = (int)strlen(t);
    if (at >= n) return SQLITE_CANTOPEN;
    memcpy(out, t, at);
  }
  while (name[i]) {
    int e;
    while (name[i] == '/') i++;
    for (e = i; name[e] && name[e] != '/'; e++);
    if (e == i) break;
    if (e - i == 2 && name[i] == '.' && name[i + 1] == '.') { while (at > 0 && out[--at] != '/'); }
    else if (!(e - i == 1 && name[i] == '.')) {
      if (at + e - i + 2 > n) return SQLITE_CANTOPEN;
      if (at == 0 || out[at - 1] != '/') out[at++] = '/';
      memcpy(out + at, name + i, e - i);
      at += e - i;
    }
    i = e;
  }
  if (at == 0) out[at++] = '/';
  out[at] = 0;
  return SQLITE_OK;
}
static int v_sleep(sqlite3_vfs *v, int us) { i64 t[2]; t[0] = us / 1000000; t[1] = us % 1000000 * 1000; ask(35, P(t), 0, 0, 0); return us; }
static int v_now(sqlite3_vfs *v, i64 *out) {
  i64 t[2] = {0, 0};
  ask(228, 0, P(t), 0, 0);
  *out = 210866760000000 + t[0] * 1000 + t[1] / 1000000;
  return SQLITE_OK;
}
static int v_day(sqlite3_vfs *v, double *out) { i64 t; v_now(v, &t); *out = t / 86400000.0; return SQLITE_OK; }
static int v_error(sqlite3_vfs *v, int n, char *out) { return 0; }
static sqlite3_vfs linux_ = {2, sizeof(File), 4096, 0, "linux", 0, v_open, v_delete, v_access, v_full, 0, 0, 0, 0,
  v_random, v_sleep, v_day, v_error, v_now};

/* ---- memory: 16 bytes before each block have its size ---- */

static void *m_get(int n) { i64 *p = host.get((i64)n + 16); if (!p) return 0; p[0] = n; return p + 2; }
static void m_drop(void *p) { if (p) host.drop((i64 *)p - 2); }
static int m_size(void *p) { return p ? (int)((i64 *)p)[-2] : 0; }
static void *m_again(void *p, int n) {
  void *q = m_get(n); int old = m_size(p);
  if (q) { memcpy(q, p, old < n ? old : n); m_drop(p); }
  return q;
}
static int m_round(int n) { return (n + 15) & ~15; }
static int m_begin(void *x) { return SQLITE_OK; }
static void m_end(void *x) {}

/* ---- one at a time ---- */

/* 0 free, 1 taken, 2 taken and somebody waits. The same thread may take it again. */
struct sqlite3_mutex { long volatile state; int again, count, still; i64 volatile owner; };
static sqlite3_mutex own[12];
long _InterlockedCompareExchange(long volatile *, long, long);
long _InterlockedExchange(long volatile *, long);
void _mm_pause(void);
#pragma intrinsic(_InterlockedCompareExchange, _InterlockedExchange, _mm_pause)
static sqlite3_mutex *x_new(int kind) {
  sqlite3_mutex *m;
  if (kind >= 2) { m = &own[kind - 2]; m->still = 1; return m; }
  /* `sqlite3_malloc` would begin all anew, which waits for this. */
  m = host.get(sizeof *m);
  if (m) { memset(m, 0, sizeof *m); m->again = kind == SQLITE_MUTEX_RECURSIVE; }
  return m;
}
static void x_drop(sqlite3_mutex *m) { if (!m->still) host.drop(m); }
static int x_try(sqlite3_mutex *m) {
  i64 me = host.me();
  if (m->again && m->owner == me) { m->count++; return SQLITE_OK; }
  if (_InterlockedCompareExchange(&m->state, 1, 0)) return SQLITE_BUSY;
  m->owner = me; m->count = 1;
  return SQLITE_OK;
}
static void x_take(sqlite3_mutex *m) {
  int i;
  for (i = 0; i < 60; i++) { if (x_try(m) == SQLITE_OK) return; _mm_pause(); }
  while (_InterlockedExchange(&m->state, 2)) host.ask(202, P(&m->state), 128, 2, 0, 0, 0);
  m->owner = host.me(); m->count = 1;
}
static void x_leave(sqlite3_mutex *m) {
  if (--m->count) return;
  m->owner = 0;
  if (_InterlockedExchange(&m->state, 0) == 2) host.ask(202, P(&m->state), 129, 1, 0, 0, 0);
}
static int x_begin(void) { return SQLITE_OK; }

int sqlite3_os_init(void) { return sqlite3_vfs_register(&linux_, 1); }
int sqlite3_os_end(void) { return SQLITE_OK; }

/* ---- what Kinetica calls ---- */

typedef struct { const char *name; void *at; } Entry;
#define F(x) {#x, (void *)x}
static const Entry entries[] = {
  F(sqlite3_limit), F(sqlite3_open), F(sqlite3_close_v2), F(sqlite3_errmsg), F(sqlite3_prepare_v2), F(sqlite3_bind_text),
  F(sqlite3_bind_parameter_count), F(sqlite3_step), F(sqlite3_finalize), F(sqlite3_column_count), F(sqlite3_column_name),
  F(sqlite3_column_decltype), F(sqlite3_column_type), F(sqlite3_column_text), F(sqlite3_column_bytes), F(sqlite3_column_double),
  F(sqlite3_last_insert_rowid), F(sqlite3_total_changes), F(sqlite3_busy_timeout), {0, 0}};

__declspec(dllexport) const Entry *kin_sqlite(const Host *h) {
  static sqlite3_mem_methods memory = {m_get, m_drop, m_again, m_size, m_round, m_begin, m_end, 0};
  static sqlite3_mutex_methods locks = {x_begin, x_begin, x_new, x_drop, x_take, x_try, x_leave, 0, 0};
  host = *h;
  sqlite3_config(SQLITE_CONFIG_MALLOC, &memory);
  sqlite3_config(SQLITE_CONFIG_MUTEX, &locks);
  sqlite3_initialize();
  return entries;
}
