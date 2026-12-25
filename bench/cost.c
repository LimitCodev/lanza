// What one run of a command costs the machine, as the kernel counts it: wall time, CPU time in user and kernel mode,
// page faults. Commands take turns, so a busy moment falls on all of them alike, and the median of each is printed. The
// caches stay warm: this measures the program, not the disk.
// Usage: cost ROUNDS 'command one' 'command two' ...   (split at spaces, output to /dev/null)
// A command may start with NAME=value: two versions of a program need a cache each (XDG_CACHE_HOME=...), or each would
// make the other's again.
#define _GNU_SOURCE
#include <fcntl.h>
#include <spawn.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/resource.h>
#include <sys/wait.h>
#include <time.h>

enum { WALL, CPU, FAULTS, KINDS };
extern char **environ;

static int by_value(const void *a, const void *b) {
    double d = *(const double *)a - *(const double *)b;
    return (d > 0) - (d < 0);
}

static double us(struct timeval t) { return (double)t.tv_sec * 1e6 + (double)t.tv_usec; }

int main(int argc, char **argv) {
    int rounds = argc > 2 ? atoi(argv[1]) : 0, n = argc - 2;
    if (rounds < 1) {
        fprintf(stderr, "usage: cost ROUNDS 'command' ...\n");
        return 2;
    }
    double *v = malloc(sizeof(double) * (size_t)(n * KINDS * rounds));
    char *(*args)[64] = calloc((size_t)n, sizeof *args);
    char ***envs = calloc((size_t)n, sizeof *envs);
    int own = 0;
    while (environ[own]) own++;
    if (!v || !args || !envs) return 1;
    for (int c = 0; c < n; c++) {
        char *s = strdup(argv[c + 2]);
        int k = 0, more = 0;
        // The new names go first: the first of two counts.
        char *set[8];
        for (char *w = strtok(s, " "); w && k < 63; w = strtok(NULL, " ")) {
            if (!k && more < 8 && strchr(w, '=')) set[more++] = w;
            else args[c][k++] = w;
        }
        envs[c] = calloc((size_t)(own + more + 1), sizeof(char *));
        if (!k || !envs[c]) return 1;
        memcpy(envs[c], set, sizeof(char *) * (size_t)more);
        memcpy(envs[c] + more, environ, sizeof(char *) * (size_t)own);
    }
    posix_spawn_file_actions_t quiet;
    posix_spawn_file_actions_init(&quiet);
    posix_spawn_file_actions_addopen(&quiet, 1, "/dev/null", O_WRONLY, 0);
    for (int r = -3; r < rounds; r++) { // the first three warm the caches
        for (int i = 0; i < n; i++) {
            int c = r & 1 ? n - 1 - i : i, status;
            pid_t pid;
            struct timespec a, b;
            struct rusage u;
            clock_gettime(CLOCK_MONOTONIC, &a);
            if (posix_spawnp(&pid, args[c][0], &quiet, NULL, args[c], envs[c])) {
                perror(args[c][0]);
                return 1;
            }
            wait4(pid, &status, 0, &u);
            clock_gettime(CLOCK_MONOTONIC, &b);
            if (r < 0) continue;
            double got[KINDS] = {(double)(b.tv_sec - a.tv_sec) * 1e6 + (double)(b.tv_nsec - a.tv_nsec) / 1e3,
                                 us(u.ru_utime) + us(u.ru_stime), (double)u.ru_minflt};
            for (int k = 0; k < KINDS; k++) v[(c * KINDS + k) * rounds + r] = got[k];
        }
    }
    printf("%8s %8s %8s\n", "wall us", "CPU us", "faults");
    for (int c = 0; c < n; c++) {
        for (int k = 0; k < KINDS; k++) {
            double *x = v + (c * KINDS + k) * rounds;
            qsort(x, (size_t)rounds, sizeof *x, by_value);
            printf("%8.0f ", x[rounds / 2]);
        }
        printf(" %s\n", argv[c + 2]);
    }
    return 0;
}
