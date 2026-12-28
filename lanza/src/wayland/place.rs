//! Where the compositor is, and that one lanza is open on it.

use crate::screen::Res;
use rustix::{
    fs::{FlockOperation, flock},
    io::Errno,
};
use std::{
    fs::File,
    os::unix::net::UnixStream,
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

/// The connection that the environment tells of; `None` without a compositor.
pub fn connect(dir: Option<String>, display: Option<String>) -> Option<UnixStream> {
    UnixStream::connect(socket(dir, display)?).ok()
}

/// `WAYLAND_DISPLAY` is a whole path or a name in `XDG_RUNTIME_DIR`. Never one in the directory lanza was started from: whoever
/// writes there would read what is typed.
fn socket(dir: Option<String>, display: Option<String>) -> Option<PathBuf> {
    let display = PathBuf::from(display?);
    let path = if display.is_absolute() { display } else { PathBuf::from(dir?).join(display) };
    path.is_absolute().then_some(path)
}

/// One lanza for each compositor, as the keyboard grab makes it on X11: a key binding works here with lanza open, and a second one
/// would hide the first. It lasts as long as the file given; without a directory for it there is none.
pub fn alone(dir: Option<&str>, display: Option<&str>) -> Res<Option<File>> {
    let (Some(dir), Some(name)) = (dir, display.and_then(|d| Path::new(d).file_name())) else {
        return Ok(None);
    };
    let path = Path::new(dir).join(format!("lanza-{}.lock", name.display()));
    let Some(f) = path.is_absolute().then(|| File::create(path).ok()).flatten() else { return Ok(None) };
    // The one before may be on its way out, as in `lanza dmenu | lanza dmenu`.
    for _ in 0..20 {
        match flock(&f, FlockOperation::NonBlockingLockExclusive) {
            Err(Errno::WOULDBLOCK) => thread::sleep(Duration::from_millis(10)),
            _ => return Ok(Some(f)),
        }
    }
    Err(crate::msg::get().no_keyboard.into())
}

#[cfg(test)]
mod tests {
    #[test]
    fn one_for_each_compositor() {
        let dir = std::env::temp_dir().join(format!("lanza-alone-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let ask = |d: &str| super::alone(dir.to_str(), Some(d));
        let first = ask("wayland-0").unwrap();
        assert!(first.is_some() && ask("wayland-0").is_err() && ask("/x/wayland-1").unwrap().is_some());
        drop(first);
        assert!(ask("wayland-0").unwrap().is_some());
        assert!(super::alone(None, Some("wayland-0")).unwrap().is_none());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_compositor_is_never_looked_for_in_this_directory() {
        let at = |dir: Option<&str>, display: Option<&str>| {
            super::socket(dir.map(Into::into), display.map(Into::into)).map(|p| p.display().to_string())
        };
        assert_eq!(at(Some("/run/user/1"), Some("wayland-0")).as_deref(), Some("/run/user/1/wayland-0"));
        assert_eq!(at(None, Some("/tmp/w")).as_deref(), Some("/tmp/w"));
        for (dir, display) in [(None, Some("wayland-0")), (Some("run"), Some("wayland-0")), (Some("/run"), None)] {
            assert_eq!(at(dir, display), None);
        }
    }
}
