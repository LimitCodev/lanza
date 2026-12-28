//! The places from which something runs, or opens a door, without being asked for: what each is, and its files.

/// What the files of a place are for.
pub struct Place {
    /// Kept in a state, which must read the same for a later version: never changed.
    pub tag: &'static str,
    /// What to say of one.
    pub says: &'static str,
    /// What its lines are, when their number says something.
    pub lines: &'static str,
    /// Whether a file that cannot be run is passed over.
    pub runs: bool,
    /// Its files, between spaces. `~` is the home directory and `$RUN` this user's in `/run`; `*` is any text in one name.
    pub files: &'static str,
}

const fn place(tag: &'static str, says: &'static str, lines: &'static str, files: &'static str) -> Place {
    Place { tag, says, lines, runs: false, files }
}

const fn runs(tag: &'static str, says: &'static str, files: &'static str) -> Place {
    Place { tag, says, lines: "", runs: true, files }
}

/// Where systemd looks for units that no package put in its own directory. What it makes by itself at each start
/// (`/run/systemd/generator`) is left out: it is written again every time.
pub const UNITS: &str = "/etc/systemd/system /etc/systemd/user /etc/systemd/system.control /usr/local/lib/systemd/system \
    /usr/local/lib/systemd/user /run/systemd/system $RUN/systemd/user ~/.config/systemd/user ~/.config/systemd/user.control \
    ~/.local/share/systemd/user";

pub const PLACES: &[Place] = &[
    place(
        "cron",
        "run by cron",
        "jobs",
        "/etc/crontab /etc/anacrontab /etc/cron.d/* /etc/crontabs/* /var/spool/cron/* /var/spool/cron/crontabs/* /var/spool/cron/tabs/*",
    ),
    runs(
        "cron.d",
        "run by cron",
        "/etc/cron.hourly/* /etc/cron.daily/* /etc/cron.weekly/* /etc/cron.monthly/* /etc/periodic/*/*",
    ),
    place(
        "timer",
        "set by systemd-run, until the next boot",
        "",
        "/run/systemd/transient/*.timer /run/systemd/transient/*.path /run/systemd/transient/*.socket \
         $RUN/systemd/transient/*.timer $RUN/systemd/transient/*.path $RUN/systemd/transient/*.socket",
    ),
    place("linger", "the services of this user start at boot, without a login", "", "/var/lib/systemd/linger/*"),
    place("desktop", "starts with the desktop", "", "~/.config/autostart/*.desktop /etc/xdg/autostart/*.desktop"),
    place(
        "shell",
        "read when a shell starts",
        "lines",
        "~/.bashrc ~/.bashrc.d/* ~/.bash_profile ~/.bash_login ~/.profile ~/.zshenv ~/.zprofile ~/.zshrc ~/.zlogin ~/.config/zsh/.zshrc \
         ~/.config/fish/config.fish ~/.config/fish/conf.d/* ~/.config/environment.d/* /etc/profile /etc/profile.d/* \
         /etc/bash.bashrc /etc/bashrc /etc/bash/bashrc /etc/zsh/* /etc/zshenv /etc/zshrc /etc/zprofile /etc/zlogin \
         /etc/fish/config.fish /etc/fish/conf.d/* /etc/environment /etc/environment.d/*",
    ),
    place("loader", "loaded into every program that starts", "lines", "/etc/ld.so.preload"),
    place("libraries", "says where programs find their libraries", "lines", "/etc/ld.so.conf /etc/ld.so.conf.d/*"),
    place(
        "root",
        "says who can become root",
        "lines",
        "/etc/sudoers /etc/sudoers.d/* /etc/sudo.conf /etc/doas.conf /etc/doas.d/* /etc/polkit-1/rules.d/*.rules",
    ),
    place("keys", "can log in as this user over ssh", "keys", "~/.ssh/authorized_keys ~/.ssh/authorized_keys2"),
    place(
        "ssh",
        "read when someone logs in over ssh",
        "lines",
        "~/.ssh/rc /etc/ssh/sshrc /etc/ssh/sshd_config /etc/ssh/sshd_config.d/*",
    ),
    place("login", "read when someone logs in", "lines", "/etc/pam.d/* /etc/nsswitch.conf"),
    runs("motd", "run as root when someone logs in", "/etc/update-motd.d/*"),
    place("agent", "read by a coding agent: what it runs by itself, and may do without asking", "", AGENTS),
    place(
        "session",
        "read when the graphical session starts",
        "lines",
        "~/.xinitrc ~/.xprofile ~/.xsession ~/.xsessionrc ~/.config/i3/config ~/.i3/config /etc/i3/config ~/.config/sway/config \
         ~/.config/hypr/*.conf ~/.config/openbox/autostart ~/.config/bspwm/bspwmrc ~/.config/plasma-workspace/env/* \
         /etc/X11/xinit/xinitrc.d/* /etc/X11/Xsession.d/*",
    ),
    place(
        "system",
        "read when the system starts",
        "lines",
        "/etc/sysctl.conf /etc/sysctl.d/* /etc/modules /etc/modules-load.d/* /etc/modprobe.d/* /etc/udev/rules.d/* /etc/binfmt.d/*",
    ),
    runs(
        "boot",
        "run when the system starts",
        "/etc/rc.local /etc/rc.d/rc.local /etc/local.d/* /etc/systemd/system-generators/* /etc/systemd/user-generators/*",
    ),
    runs(
        "network",
        "run as root when the network changes",
        "/etc/NetworkManager/dispatcher.d/* /etc/NetworkManager/dispatcher.d/pre-up.d/* \
         /etc/NetworkManager/dispatcher.d/pre-down.d/* /etc/NetworkManager/dispatcher.d/no-wait.d/* /etc/networkd-dispatcher/*/*",
    ),
    place(
        "container",
        "a container that systemd can start",
        "lines",
        "/etc/containers/systemd/* /etc/containers/systemd/*/* /etc/containers/systemd/users/*/* ~/.config/containers/systemd/* \
         ~/.config/containers/systemd/*/*",
    ),
    place(
        "packages",
        "read by the package manager, which runs as root",
        "lines",
        "/etc/pacman.d/hooks/*.hook /etc/apt/apt.conf.d/* /etc/dpkg/dpkg.cfg.d/*",
    ),
    place(
        "sources",
        "says where packages come from",
        "lines",
        "/etc/apt/sources.list /etc/apt/sources.list.d/* /etc/yum.repos.d/* /etc/zypp/repos.d/* /etc/pacman.conf /etc/apk/repositories",
    ),
    place(
        "signers",
        "trusted to sign packages",
        "",
        "/etc/apt/trusted.gpg.d/* /etc/apt/keyrings/* /usr/share/keyrings/* /etc/apk/keys/*",
    ),
    place(
        "sites",
        "trusted to vouch for any web site",
        "",
        "/usr/local/share/ca-certificates/*.crt /usr/local/share/ca-certificates/*/*.crt /etc/pki/ca-trust/source/anchors/* /etc/ca-certificates/trust-source/anchors/*",
    ),
    place("git", "read by every git command", "lines", "~/.gitconfig ~/.config/git/config /etc/gitconfig"),
    place("hosts", "says where names of machines lead", "lines", "/etc/hosts"),
];

/// The settings of coding agents, this user's and the system's.
pub const AGENTS: &str = "~/.claude.json ~/.claude/settings.json ~/.claude-*/settings.json ~/.claude-*/.claude.json \
    /etc/claude-code/*.json /etc/claude-code/managed-settings.d/*.json ~/.codex/config.toml ~/.codex/hooks.json \
    ~/.codex/rules/* ~/.codex/rules/*.rules /etc/codex/* ~/.gemini/settings.json ~/.gemini/policies/*.toml /etc/gemini-cli/*.json \
    ~/.copilot/settings.json ~/.copilot/mcp-config.json ~/.copilot/hooks/* ~/.copilot/hooks/*.json /etc/github-copilot/policy.d/*.json \
    ~/.cursor/hooks.json ~/.cursor/mcp.json /etc/cursor/hooks.json ~/.config/opencode/opencode.json \
    ~/.config/opencode/opencode.jsonc ~/.config/opencode/plugins/* ~/.config/opencode/plugin/* \
    ~/.config/opencode/plugins/*.js ~/.config/opencode/plugins/*.ts ~/.config/opencode/plugin/*.js ~/.config/opencode/plugin/*.ts \
    /etc/opencode/opencode.json \
    /etc/opencode/opencode.jsonc";

/// Links to what `OpenRC`, and runit, start.
pub const LINKS: &str = "/etc/runlevels/*/* /var/service/* /etc/service/*";

/// Groups that let their members do what others cannot, and what: by a container or the disk itself they are root.
pub const GROUPS: &[(&str, &str)] = &[
    ("docker", AS_ROOT),
    ("lxd", AS_ROOT),
    ("incus", AS_ROOT),
    ("libvirt", AS_ROOT),
    ("microk8s", AS_ROOT),
    ("disk", AS_ROOT),
    ("root", TO_ROOT),
    ("sudo", TO_ROOT),
    ("wheel", TO_ROOT),
    ("admin", TO_ROOT),
    ("shadow", "which can read the hashes of passwords"),
    ("adm", "which can read the logs of the system"),
    ("staff", "which can write to /usr/local on Debian"),
];
const AS_ROOT: &str = "which is as good as root";
const TO_ROOT: &str = "which can lead to root";

/// What counts in `.claude.json`, where Claude Code keeps counters and the history of each project as well. Other settings
/// of agents are told by all they say: which key runs something is theirs to change.
pub const KEYS: &[&str] = &[
    "hooks",
    "mcpServers",
    "env",
    "allowedTools",
    "enabledMcpjsonServers",
    "enableAllProjectMcpServers",
    "enabledPlugins",
    "statusLine",
    "apiKeyHelper",
];
