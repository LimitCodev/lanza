// measure: starts a launcher and measures the time until its window maps, its memory and its CPU time.
// Usage: measure <ms_open> <cmd> [args...]
// Prints: map_ms ready_ms rss_kb hwm_kb cpu_ms_startup cpu_ms_per_s_idle threads children
//   map_ms             from fork to the first MapNotify on the root window
//   ready_ms           from fork to the last drawing on its windows before 200 ms without any (XDamage)
//   rss_kb             resident memory of the process and its direct children, 300 ms after mapping
//   cpu_ms_per_s_idle  CPU time per second while left open for <ms_open> ms (0 if <ms_open> <= 300)
// Build: cc -O2 -Wall -Wextra -o target/measure bench/measure.c -lX11 -lXdamage
#define _GNU_SOURCE
#include <X11/Xlib.h>
#include <X11/extensions/Xdamage.h>
#include <dirent.h>
#include <poll.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

static long ticks;

static double now_ms(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return t.tv_sec * 1e3 + t.tv_nsec / 1e6;
}

// utime + stime of the process, all threads.
static double cpu_ms(pid_t p) {
    char f[64], b[1024];
    snprintf(f, sizeof f, "/proc/%d/stat", p);
    FILE *x = fopen(f, "r");
    if (!x) return -1;
    char *ok = fgets(b, sizeof b, x);
    fclose(x);
    if (!ok) return -1;
    unsigned long u, s;
    sscanf(strrchr(b, ')') + 2, "%*c %*d %*d %*d %*d %*d %*u %*u %*u %*u %*u %lu %lu", &u, &s);
    return (u + s) * 1000.0 / ticks;
}

// A numeric field of /proc/PID/status, such as "VmRSS"; -1 if missing.
static long status_field(pid_t p, const char *k) {
    char f[64], l[256];
    snprintf(f, sizeof f, "/proc/%d/status", p);
    FILE *x = fopen(f, "r");
    if (!x) return -1;
    long v = -1;
    while (fgets(l, sizeof l, x)) {
        if (!strncmp(l, k, strlen(k)) && l[strlen(k)] == ':') {
            v = atol(l + strlen(k) + 1);
            break;
        }
    }
    fclose(x);
    return v;
}

// Counts the direct children of p and adds their RSS to *rss.
static int children(pid_t p, long *rss) {
    int n = 0;
    DIR *d = opendir("/proc");
    if (!d) return 0;
    struct dirent *e;
    char f[300], b[512];
    while ((e = readdir(d))) {
        if (e->d_name[0] < '0' || e->d_name[0] > '9') continue;
        snprintf(f, sizeof f, "/proc/%s/stat", e->d_name);
        FILE *x = fopen(f, "r");
        if (!x) continue;
        int pp = 0;
        if (fgets(b, sizeof b, x)) sscanf(strrchr(b, ')') + 2, "%*c %d", &pp);
        fclose(x);
        if (pp == p) {
            n++;
            *rss += status_field(atoi(e->d_name), "VmRSS");
        }
    }
    closedir(d);
    return n;
}

int main(int argc, char **argv) {
    if (argc < 3) {
        fprintf(stderr, "usage: measure <ms_open> <cmd> [args...]\n");
        return 2;
    }
    ticks = sysconf(_SC_CLK_TCK);
    int open_ms = atoi(argv[1]);
    Display *d = XOpenDisplay(NULL);
    if (!d) {
        fprintf(stderr, "measure: no X display\n");
        return 1;
    }
    int dmg_ev, dmg_err;
    if (!XDamageQueryExtension(d, &dmg_ev, &dmg_err)) {
        fprintf(stderr, "measure: no DAMAGE extension\n");
        return 1;
    }
    XSelectInput(d, DefaultRootWindow(d), SubstructureNotifyMask);
    XSync(d, True);

    double t0 = now_ms();
    pid_t p = fork();
    if (!p) {
        setsid();
        if (!freopen("/dev/null", "w", stdout)) _exit(126);
        execvp(argv[2], argv + 2);
        _exit(127);
    }
    // Damage is watched from creation, so a window that draws right after mapping is not missed.
    double map_ms = -1, ready_ms = -1, last = -1;
    while (now_ms() - t0 < 5000) {
        while (XPending(d)) {
            XEvent e;
            XNextEvent(d, &e);
            if (e.type == CreateNotify) XDamageCreate(d, e.xcreatewindow.window, XDamageReportRawRectangles);
            if (e.type == MapNotify && map_ms < 0) map_ms = now_ms() - t0;
            if (e.type == dmg_ev + XDamageNotify) last = now_ms();
        }
        if (map_ms >= 0 && now_ms() - (last > 0 ? last : t0 + map_ms) > 200) break;
        int st;
        if (map_ms < 0 && waitpid(p, &st, WNOHANG) == p) {
            fprintf(stderr, "measure: exited before showing a window (%d)\n", WEXITSTATUS(st));
            return 1;
        }
        struct pollfd q = {ConnectionNumber(d), POLLIN, 0};
        poll(&q, 1, 1);
    }
    if (last > 0) ready_ms = last - t0;
    usleep(100000);  // with the 200 ms of quiet above: 300 ms after the last drawing
    double startup = cpu_ms(p);
    long rss = status_field(p, "VmRSS"), hwm = status_field(p, "VmHWM"), threads = status_field(p, "Threads");
    int kids = children(p, &rss);
    double idle = 0;
    if (open_ms > 300) {
        usleep((open_ms - 300) * 1000);
        idle = (cpu_ms(p) - startup) * 1000.0 / (open_ms - 300);
    }
    kill(-p, SIGTERM);
    usleep(100000);
    kill(-p, SIGKILL);
    waitpid(p, NULL, 0);
    printf("%.1f %.1f %ld %ld %.0f %.1f %ld %d\n", map_ms, ready_ms, rss, hwm, startup, idle, threads, kids);
    return map_ms < 0;
}
