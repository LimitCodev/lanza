// first LIST PROCESSES AHEAD: reads and hashes each file of LIST ("package<TAB>path", grouped) once, the next AHEAD of the package asked for before.
#define _GNU_SOURCE
#include <fcntl.h>
#include <openssl/evp.h>
#include <stdatomic.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>
static double now(void) { struct timespec t; clock_gettime(CLOCK_MONOTONIC, &t); return t.tv_sec + t.tv_nsec / 1e9; }
static char *file[400000]; static int from[9000], files, packs; static char b[256 << 10];
int main(int n, char **v) {
    FILE *f = fopen(v[1], "r"); char *l = 0, last[300] = ""; size_t z = 0; ssize_t m; int P = atoi(v[2]), D = atoi(v[3]);
    while ((m = getline(&l, &z, f)) > 0) { l[m-1] = 0; char *t = strchr(l, '\t'); *t++ = 0;
        if (strcmp(l, last)) { from[packs++] = files; strcpy(last, l); } file[files++] = strdup(t); }
    from[packs] = files; atomic_int *next = mmap(0, 4096, 3, MAP_SHARED | MAP_ANONYMOUS, -1, 0); atomic_long *bytes = (void *)(next + 2); double s = now();
    for (int i = 0; i < P; i++) if (!fork()) { EVP_MD_CTX *c = EVP_MD_CTX_new(); int p;
        while ((p = atomic_fetch_add(next, 1)) < packs) for (int i = from[p], asked = i; i < from[p + 1]; i++) {
            for (; D && asked < from[p + 1] && asked <= i + D; asked++) { int g = open(file[asked], O_RDONLY | O_NOFOLLOW | O_NONBLOCK); if (g >= 0) { posix_fadvise(g, 0, 1 << 20, POSIX_FADV_WILLNEED); close(g); } }
            int g = open(file[i], O_RDONLY | O_NOFOLLOW | O_NONBLOCK); if (g < 0) continue; ssize_t r; unsigned char d[64]; EVP_DigestInit_ex(c, EVP_sha256(), 0);
            while ((r = read(g, b, sizeof b)) > 0) { EVP_DigestUpdate(c, b, r); atomic_fetch_add(bytes, r); } EVP_DigestFinal_ex(c, d, 0); close(g); }
        _exit(0); }
    while (wait(0) > 0); s = now() - s; printf("%d %d %d %.1f %.3f\n", P, D, files, atomic_load(bytes) / 1e6, s);
}
