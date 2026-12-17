//! The words lanza shows: English, or Spanish when the locale is Spanish (`LC_ALL`, then `LC_MESSAGES`, then `LANG`).
//! A new language is one more `Msg` and one more arm in `for_locale`.

use std::sync::LazyLock;

pub struct Msg {
    pub search: &'static str,
    pub no_results: &'static str,
    /// The mode tabs: apps, commands, windows.
    pub tabs: [&'static str; 3],
    pub help: &'static str,
    pub unknown_arg: &'static str,
    pub see_help: &'static str,
    pub font_needs_path: &'static str,
    pub font_missing: &'static str,
    pub no_font: &'static str,
    pub loader_failed: &'static str,
    pub empty_exec: &'static str,
    pub no_keyboard: &'static str,
    pub no_shm: &'static str,
    pub no_xrender: &'static str,
    pub no_backend: &'static str,
    pub using_cpu: &'static str,
}

pub static EN: Msg = Msg {
    search: "search…",
    no_results: "no results",
    tabs: ["apps", "commands", "windows"],
    help: "lanza: an application launcher for X11

usage: lanza [apps|commands|windows] [--font PATH]
       lanza dmenu [-p prompt] < lines    prints the line picked
       lanza query [-a] [--json] [words]  what is installed, package, version (no window); exit 1 if nothing

keys: type to filter · ↑↓ Ctrl+j/k move · Enter open · Ctrl+Enter in a terminal
      Shift+Enter runs what was typed (commands, dmenu) · Tab next mode · Esc close

environment: LANZA_FONT=path · LANZA_SCALE=1.5 (default Xft.dpi/96)
             LANZA_BACKEND=cpu|shm|xrender · LANG=es_* for Spanish",
    unknown_arg: "unknown argument",
    see_help: "see lanza --help",
    font_needs_path: "--font needs a path",
    font_missing: "font not found",
    no_font: "no monospace font found (JetBrains Mono, DejaVu Sans Mono, Noto Sans Mono, Liberation Mono); \
              give one with --font PATH or LANZA_FONT",
    loader_failed: "the thread reading the list failed",
    empty_exec: "empty Exec",
    no_keyboard: "could not grab the keyboard (another program holds it)",
    no_shm: "the X server has no MIT-SHM",
    no_xrender: "XRender unavailable",
    no_backend: "no such backend",
    using_cpu: "using cpu",
};

pub static ES: Msg = Msg {
    search: "buscar…",
    no_results: "sin resultados",
    tabs: ["apps", "comandos", "ventanas"],
    help: "lanza: lanzador de apps para X11

uso: lanza [apps|comandos|ventanas] [--font RUTA]
     lanza dmenu [-p texto] < lineas    imprime la linea elegida
     lanza query [-a] [--json] [pal.]   lo instalado, paquete, versión (sin ventana); sale con 1 si no hay nada

teclas: escribir filtra · ↑↓ Ctrl+j/k mover · Enter abrir · Ctrl+Enter en terminal
        Shift+Enter ejecuta lo escrito (comandos, dmenu) · Tab cambia de modo · Esc cierra

entorno: LANZA_FONT=ruta · LANZA_SCALE=1.5 (si no, Xft.dpi/96)
         LANZA_BACKEND=cpu|shm|xrender · LANG=en_* para inglés",
    unknown_arg: "argumento desconocido",
    see_help: "ver lanza --help",
    font_needs_path: "--font necesita una ruta",
    font_missing: "no existe la fuente",
    no_font: "no se encontró ninguna fuente monoespaciada (JetBrains Mono, DejaVu Sans Mono, Noto Sans Mono, \
              Liberation Mono); indica una con --font RUTA o LANZA_FONT",
    loader_failed: "el hilo que lee la lista falló",
    empty_exec: "Exec vacío",
    no_keyboard: "no se pudo tomar el teclado (otro programa lo tiene)",
    no_shm: "el servidor X no da MIT-SHM",
    no_xrender: "XRender no disponible",
    no_backend: "no existe ese backend",
    using_cpu: "uso cpu",
};

/// The locale for messages, as the first of `LC_ALL`, `LC_MESSAGES`, `LANG` that is set: `es_PE.UTF-8`, `C`, or empty.
pub fn locale() -> String {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty()))
        .unwrap_or_default()
}

pub fn for_locale(loc: &str) -> &'static Msg {
    if loc == "es" || loc.starts_with("es_") || loc.starts_with("es.") || loc.starts_with("es@") { &ES } else { &EN }
}

/// The messages for this process's locale, read once.
pub fn get() -> &'static Msg {
    static M: LazyLock<&'static Msg> = LazyLock::new(|| for_locale(&locale()));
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
