// keymaps FILE...: what every key of a keymap types, by libxkbcommon, to compare with lanza/examples/keytext.rs.
// One line for each file, layout and set of modifiers: the chars of the codes 9 to 255, in hexadecimal.
// Build: cc -O2 -Wall -Wextra -o target/keymaps lanza/tests/keymaps.c -lxkbcommon
#include <stdio.h>
#include <xkbcommon/xkbcommon.h>

// None, Shift, Caps Lock, both, AltGr with each, Num Lock, and with Shift and AltGr.
static const unsigned mods[] = {0, 1, 2, 3, 0x80, 0x81, 0x82, 0x10, 0x11, 0x90};

int main(int argc, char **argv) {
    struct xkb_context *ctx = xkb_context_new(XKB_CONTEXT_NO_FLAGS);
    for (int i = 1; i < argc; i++) {
        FILE *f = fopen(argv[i], "r");
        struct xkb_keymap *map =
            f ? xkb_keymap_new_from_file(ctx, f, XKB_KEYMAP_FORMAT_TEXT_V1, XKB_KEYMAP_COMPILE_NO_FLAGS) : NULL;
        if (!map) return fprintf(stderr, "keymaps: %s\n", argv[i]), 1;
        fclose(f);
        struct xkb_state *state = xkb_state_new(map);
        for (unsigned g = 0; g < xkb_keymap_num_layouts(map); g++)
            for (unsigned m = 0; m < sizeof mods / sizeof *mods; m++) {
                printf("%s %u %x", argv[i], g, mods[m]);
                xkb_state_update_mask(state, mods[m], 0, 0, 0, 0, g);
                for (unsigned code = 9; code < 256; code++) {
                    unsigned c = xkb_keysym_to_utf32(xkb_state_key_get_one_sym(state, code));
                    printf(" %x", c < 0x20 || (c >= 0x7f && c < 0xa0) ? 0 : c);
                }
                printf("\n");
            }
        xkb_state_unref(state);
        xkb_keymap_unref(map);
    }
    xkb_context_unref(ctx);
}
