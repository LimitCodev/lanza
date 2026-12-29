//! What the command line asks for.

use crate::{msg::Msg, state::Mode};

#[derive(Debug, PartialEq)]
pub enum Asked {
    Help,
    Version,
    /// `secret`: a password is typed, and no list is shown.
    Open {
        mode: Mode,
        prompt: Option<String>,
        secret: bool,
        font: Option<String>,
    },
}

/// Reads the arguments, the first of which is the name the program was started by: scripts call `dmenu`, which may be a link.
pub fn parse(mut args: impl Iterator<Item = String>, m: &Msg) -> Result<Asked, String> {
    let dmenu = args.next().is_some_and(|name| name.rsplit('/').next() == Some("dmenu"));
    let mut mode = if dmenu { Mode::Dmenu } else { Mode::Apps };
    let (mut prompt, mut secret, mut font) = (None, false, None);
    while let Some(a) = args.next() {
        match a.as_str() {
            "dmenu" | "-dmenu" => mode = Mode::Dmenu,
            "-p" => prompt = args.next(),
            "--font" | "--fuente" => font = Some(args.next().ok_or(m.font_needs_path)?),
            "-h" | "--help" => return Ok(Asked::Help),
            "-V" | "--version" => return Ok(Asked::Version),
            "-P" | "-password" | "--password" if mode == Mode::Dmenu => secret = true,
            // rofi's `-format s` is the text of the line, as always. Any other, and what follows, would give the script that waits
            // for a number or for several lines something else.
            "-format" if mode == Mode::Dmenu && args.next().as_deref() == Some("s") => {}
            "-format" | "-multi-select" | "-dump" | "-ix" if mode == Mode::Dmenu => {
                return Err(format!("{}: {a}", m.only_text));
            }
            // dmenu's other flags (-i, -l 10, -fn …) are accepted and ignored, so scripts written for it run.
            _ if mode == Mode::Dmenu => {}
            "apps" | "drun" => mode = Mode::Apps,
            "commands" | "comandos" | "run" => mode = Mode::Cmds,
            "windows" | "ventanas" | "window" => mode = Mode::Wins,
            _ => return Err(format!("{}: {a} ({})", m.unknown_arg, m.see_help)),
        }
    }
    Ok(Asked::Open { mode, prompt, secret, font })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::msg::EN;

    fn asked(line: &str) -> Result<Asked, String> {
        parse(["/usr/bin/lanza"].into_iter().chain(line.split_whitespace()).map(str::to_owned), &EN)
    }

    fn open(mode: Mode, prompt: Option<&str>) -> Asked {
        Asked::Open { mode, prompt: prompt.map(str::to_owned), secret: false, font: None }
    }

    #[test]
    fn what_would_not_be_the_text_is_refused() {
        for o in ["-format i", "-format", "-i -format d -p x", "-multi-select", "-dump", "-ix"] {
            let e = asked(&format!("dmenu {o}")).unwrap_err();
            assert!(e.starts_with(EN.only_text), "{o}: {e}");
        }
        assert_eq!(asked("-dmenu -format s -p pick"), Ok(open(Mode::Dmenu, Some("pick"))));
    }

    #[test]
    fn what_dmenu_has_and_lanza_does_not_is_ignored() {
        assert_eq!(asked("dmenu -i -l 10 -fn mono -p run"), Ok(open(Mode::Dmenu, Some("run"))));
        assert_eq!(asked("dmenu -mesg windows"), Ok(open(Mode::Dmenu, None)), "a value is no mode");
        assert_eq!(asked("commands"), Ok(open(Mode::Cmds, None)));
        assert!(asked("-l 10").is_err() && asked("apps -format i").is_err());
    }

    #[test]
    fn a_password_is_asked_for_in_dmenu_only() {
        for o in ["-P", "-password", "-i -P -l 3"] {
            assert!(matches!(asked(&format!("dmenu {o}")), Ok(Asked::Open { secret: true, .. })), "{o}");
        }
        assert!(asked("-P").is_err());
    }

    #[test]
    fn a_link_called_dmenu_is_dmenu() {
        let mode = |name: &str| match parse(name.split(' ').map(str::to_owned), &EN) {
            Ok(Asked::Open { mode, .. }) => mode,
            other => panic!("{name}: {other:?}"),
        };
        assert_eq!(["dmenu", "/usr/bin/dmenu", "dmenu -l 10"].map(mode), [Mode::Dmenu; 3]);
        assert_eq!(["lanza", "/opt/dmenu/lanza", "dmenu_run", ""].map(mode), [Mode::Apps; 4]);
    }
}
