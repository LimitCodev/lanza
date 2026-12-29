//! The words lanza shows: English, or Spanish when the locale is Spanish (`LC_ALL`, then `LC_MESSAGES`, then `LANG`).
//! A new language is one more `Msg` and one more arm in `for_locale`.

use std::sync::LazyLock;

pub struct Msg {
    pub search: &'static str,
    /// In place of `search` where a password is typed.
    pub password: &'static str,
    pub no_results: &'static str,
    /// The mode tabs: apps, commands, windows.
    pub tabs: [&'static str; 3],
    pub help: &'static str,
    pub unknown_arg: &'static str,
    pub see_help: &'static str,
    pub font_needs_path: &'static str,
    pub font_missing: &'static str,
    pub no_font: &'static str,
    pub empty_exec: &'static str,
    pub no_keyboard: &'static str,
    pub no_xrender: &'static str,
    pub no_backend: &'static str,
    pub using_cpu: &'static str,
    pub no_lines: &'static str,
    pub only_text: &'static str,
    pub no_terminal: &'static str,
    pub no_directory: &'static str,
    pub no_windows: &'static str,
    pub no_compositor: &'static str,
}

pub static EN: Msg = Msg {
    search: "search…",
    password: "password…",
    no_results: "no results",
    tabs: ["apps", "commands", "windows"],
    help: "lanza: an application launcher for X11 and Wayland

usage: lanza [apps|commands|windows] [--font PATH]
       lanza dmenu [-p prompt] < lines    prints the line picked
       lanza dmenu -P [-p prompt]         prints what is typed, a password: it shows as dots

keys: type to filter · ↑↓ Ctrl+j/k move · Enter open · Ctrl+Enter in a terminal
      Shift+Enter runs what was typed (commands, dmenu) · Tab next mode · Esc close

environment: LANZA_FONT=path · LANZA_SCALE=1.5 (default: the monitor's or Xft.dpi/96)
             LANZA_BACKEND=wayland|xrender|cpu · LANG=es_* for Spanish · TERMINAL=foot",
    unknown_arg: "unknown argument",
    see_help: "see lanza --help",
    font_needs_path: "--font needs a path",
    font_missing: "font not found",
    no_font: "no monospace font found (JetBrains Mono, DejaVu Sans Mono, Noto Sans Mono, Liberation Mono); \
              give one with --font PATH or LANZA_FONT",
    empty_exec: "empty Exec",
    no_keyboard: "could not grab the keyboard (another program holds it)",
    no_xrender: "XRender unavailable",
    no_backend: "no such backend",
    using_cpu: "using cpu",
    no_lines: "dmenu reads its lines from stdin, and stdin is a terminal; try: ls | lanza dmenu",
    only_text: "lanza prints the text of the one line picked, and cannot do what this asks for",
    no_terminal: "no terminal found: set TERMINAL",
    no_directory: "no such directory",
    no_windows: "this compositor does not tell which windows are open",
    no_compositor: "no Wayland compositor at WAYLAND_DISPLAY",
};

pub static ES: Msg = Msg {
    search: "buscar…",
    password: "contraseña…",
    no_results: "sin resultados",
    tabs: ["apps", "comandos", "ventanas"],
    help: "lanza: lanzador de apps para X11 y Wayland

uso: lanza [apps|comandos|ventanas] [--font RUTA]
     lanza dmenu [-p texto] < lineas    imprime la linea elegida
     lanza dmenu -P [-p texto]          imprime lo que se escribe, una contraseña: se ve como puntos

teclas: escribir filtra · ↑↓ Ctrl+j/k mover · Enter abrir · Ctrl+Enter en terminal
        Shift+Enter ejecuta lo escrito (comandos, dmenu) · Tab cambia de modo · Esc cierra

entorno: LANZA_FONT=ruta · LANZA_SCALE=1.5 (si no, la del monitor o Xft.dpi/96)
         LANZA_BACKEND=wayland|xrender|cpu · LANG=en_* para inglés · TERMINAL=foot",
    unknown_arg: "argumento desconocido",
    see_help: "ver lanza --help",
    font_needs_path: "--font necesita una ruta",
    font_missing: "no existe la fuente",
    no_font: "no se encontró ninguna fuente monoespaciada (JetBrains Mono, DejaVu Sans Mono, Noto Sans Mono, \
              Liberation Mono); indica una con --font RUTA o LANZA_FONT",
    empty_exec: "Exec vacío",
    no_keyboard: "no se pudo tomar el teclado (otro programa lo tiene)",
    no_xrender: "XRender no disponible",
    no_backend: "no existe ese backend",
    using_cpu: "uso cpu",
    no_lines: "dmenu lee las líneas de la entrada estándar, y es una terminal; prueba: ls | lanza dmenu",
    only_text: "lanza imprime el texto de la única línea elegida, y no puede hacer lo que esto pide",
    no_terminal: "no se encontró ninguna terminal: define TERMINAL",
    no_directory: "no existe la carpeta",
    no_windows: "este compositor no dice qué ventanas hay abiertas",
    no_compositor: "no hay un compositor de Wayland en WAYLAND_DISPLAY",
};

pub fn for_locale(loc: &str) -> &'static Msg {
    if loc == "es" || loc.starts_with("es_") || loc.starts_with("es.") || loc.starts_with("es@") { &ES } else { &EN }
}

/// The messages for this process's locale, read once.
pub fn get() -> &'static Msg {
    static M: LazyLock<&'static Msg> = LazyLock::new(|| for_locale(&lsinstalled::locale::locale()));
    *M
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spanish_only_for_spanish_locales() {
        for l in ["es", "es_PE.UTF-8", "es_ES@euro", "es.UTF-8"] {
            assert_eq!(for_locale(l).search, ES.search, "{l}");
        }
        for l in ["", "C", "POSIX", "en_US.UTF-8", "est_EE", "eu_ES"] {
            assert_eq!(for_locale(l).search, EN.search, "{l}");
        }
    }
}
