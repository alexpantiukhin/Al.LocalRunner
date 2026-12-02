//! How the OS starts a role of this node: a systemd system unit, a systemd user unit, a Windows
//! service, or by hand. `upgrade` restarts a role the way it was started, so the service
//! manager keeps owning it.

use super::autostart::unit_for_argv;
use super::Os;

/// What starts a role.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LaunchMode {
    /// An enabled systemd unit of the system manager (restarted with administrator rights).
    SystemUnit(String),
    /// A systemd unit of the user manager (`autostart on`).
    UserUnit(String),
    /// A Windows service.
    WindowsService(String),
    /// No unit: a process started by hand or by `up`.
    Manual,
}

/// Questions about the service managers of this machine.
pub trait ServiceProbe {
    /// Whether the system manager has `unit` enabled.
    fn system_unit_enabled(&self, unit: &str) -> bool;
    /// Whether the unit file of the user manager exists.
    fn user_unit_exists(&self, unit: &str) -> bool;
    /// Whether the Windows service `name` is installed.
    fn windows_service_exists(&self, name: &str) -> bool;
    /// The pid the manager reports for the unit, when it runs.
    fn main_pid(&self, mode: &LaunchMode) -> Option<u32>;
}

/// The runner name that `argv` (`runner run --name N`) starts.
fn runner_name(argv: &[String]) -> Option<&str> {
    if argv.first().map(String::as_str) != Some("runner") {
        return None;
    }
    argv.iter()
        .position(|a| a == "--name")
        .and_then(|i| argv.get(i + 1))
        .map(String::as_str)
}

/// How the role that `argv` (`hub run ...`, `runner run [--name N] ...`) is started on `os`: an
/// enabled system unit wins over a user unit; macOS keeps its own launchd path.
pub fn launch_mode(os: Os, argv: &[String], probe: &dyn ServiceProbe) -> LaunchMode {
    match os {
        Os::Linux => {
            let Some(unit) = unit_for_argv(argv) else {
                return LaunchMode::Manual;
            };
            if probe.system_unit_enabled(&unit) {
                LaunchMode::SystemUnit(unit)
            } else if probe.user_unit_exists(&unit) {
                LaunchMode::UserUnit(unit)
            } else {
                LaunchMode::Manual
            }
        }
        Os::Windows => {
            let service = runner_name(argv)
                .map(|n| super::runner_service::service_name(Os::Windows, n));
            match service {
                Some(name) if probe.windows_service_exists(&name) => {
                    LaunchMode::WindowsService(name)
                }
                _ => LaunchMode::Manual,
            }
        }
        Os::MacOs => LaunchMode::Manual,
    }
}

/// The text a started role is reported with: its pid, or the unit that owns it when the
/// manager does not give a pid (a pid of 0 is never printed).
pub fn started_line(argv: &[String], pid: u32) -> String {
    let role = argv.iter().take(2).cloned().collect::<Vec<_>>().join(" ");
    match pid {
        0 => match unit_for_argv(argv) {
            Some(unit) => format!("{role}: started (systemd unit {unit})"),
            None => format!("{role}: started (by its service manager)"),
        },
        pid => format!("{role}: started (pid {pid})"),
    }
}

/// How `sudo` is used to restart a system unit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Restart {
    /// Run this command as it is.
    Run(Vec<String>),
    /// Nothing can be run here; the human runs this command.
    ByHand(String),
}

/// The command that restarts the system unit `unit`: as it is for root, through `sudo` with a
/// terminal (it may ask for a password), through `sudo -n` when `passwordless` (sudoers lets
/// this very command run), otherwise the exact command for a human.
pub fn system_restart(
    unit: &str,
    is_root: bool,
    has_terminal: bool,
    passwordless: impl FnOnce(&[String]) -> bool,
) -> Restart {
    let base = ["systemctl".to_string(), "restart".to_string(), unit.to_string()];
    if is_root {
        return Restart::Run(base.to_vec());
    }
    if has_terminal {
        let mut argv = vec!["sudo".to_string()];
        argv.extend(base);
        return Restart::Run(argv);
    }
    let probe: Vec<String> = ["sudo", "-n", "-l"]
        .into_iter()
        .map(String::from)
        .chain(base.iter().cloned())
        .collect();
    if passwordless(&probe) {
        let mut argv: Vec<String> = ["sudo", "-n"].into_iter().map(String::from).collect();
        argv.extend(base);
        return Restart::Run(argv);
    }
    Restart::ByHand(format!("sudo {}", base.join(" ")))
}
