// enter: from the Return key to the picked program running, for a launcher and for a terminal alike.
// Usage:
//   enter press <file>   sends Return through XTest, then waits until <file> holds a time; prints the ms between
//   enter stamp          what the launcher or the shell runs: writes CLOCK_MONOTONIC to $ENTER_STAMP and exits
// Both read the same clock, so the number is key event to exec of the picked program, whatever ran in between.
// Build: cc -O2 -Wall -Wextra -o target/enter bench/enter.c -lX11 -lXtst
#define _GNU_SOURCE
#include <X11/Xlib.h>
#include <X11/extensions/XTest.h>
#include <X11/keysym.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

static double now_ms(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return t.tv_sec * 1e3 + t.tv_nsec / 1e6;
}

static int stamp(void) {
    const char *f = getenv("ENTER_STAMP");
    if (!f) return 2;
    double t = now_ms();
    char tmp[4096];
    snprintf(tmp, sizeof tmp, "%s.tmp", f);
    FILE *x = fopen(tmp, "w");
    if (!x) return 1;
    fprintf(x, "%.3f\n", t);
    fclose(x);
    return rename(tmp, f) != 0;
}

static int press(const char *f) {
    Display *d = XOpenDisplay(NULL);
    if (!d) {
        fprintf(stderr, "enter: no X display\n");
        return 1;
    }
    unlink(f);
    KeyCode k = XKeysymToKeycode(d, XK_Return);
    double t0 = now_ms();
    XTestFakeKeyEvent(d, k, True, 0);
    XTestFakeKeyEvent(d, k, False, 0);
    XFlush(d);
    while (now_ms() - t0 < 5000) {
        FILE *x = fopen(f, "r");
        double t1;
        if (x && fscanf(x, "%lf", &t1) == 1) {
            fclose(x);
            printf("%.2f\n", t1 - t0);
            return 0;
        }
        if (x) fclose(x);
        usleep(100);
    }
    fprintf(stderr, "enter: %s never appeared\n", f);
    return 1;
}

int main(int argc, char **argv) {
    if (argc == 2 && !strcmp(argv[1], "stamp")) return stamp();
    if (argc == 3 && !strcmp(argv[1], "press")) return press(argv[2]);
    // Called by another name (a symlink "stamp" on PATH) it stamps, so a shell or launcher can run it bare.
    if (strstr(argv[0], "stamp")) return stamp();
    fprintf(stderr, "usage: enter press <file> | enter stamp\n");
    return 2;
}
