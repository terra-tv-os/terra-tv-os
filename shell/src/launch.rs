//! Starting apps, and getting back home from them.

use crate::catalog::{data_dir, App, Kind, Res};
use std::path::{Path, PathBuf};
use std::process::Command;

const SCOPE: &str = "terra-app.scope";
const WEBNAV: &str = "/usr/share/terra/webnav.xpi";
/// terra-input leaves the gamepad alone while this file exists.
const RAW_GAMEPAD: &str = "/run/terra/raw-gamepad";

pub fn runtime_dir() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR").unwrap_or_else(|| "/tmp".into()).into()
}

fn current_file() -> PathBuf {
    runtime_dir().join("terra-app")
}

/// Exists once Home was pressed in an app, so closing it early is not mistaken for a crash.
fn closed_file() -> PathBuf {
    runtime_dir().join("terra-app-closed")
}

fn prefs(app: &App) -> String {
    let mut p = include_str!("../web-prefs.js").to_string();
    // Scope 1 is the profile (arrow-key navigation), 8 is the system folder (uBlock Origin).
    p += &format!("user_pref(\"extensions.enabledScopes\", {});\n", if app.adblock { 9 } else { 1 });
    if !app.user_agent.is_empty() {
        let ua = serde_json::to_string(&app.user_agent).unwrap();
        p += &format!("user_pref(\"general.useragent.override\", {ua});\n");
    }
    p
}

fn arguments(app: &App, profile: &Path) -> Vec<String> {
    match app.kind {
        Kind::Web => vec![
            "firefox-esr".into(),
            "--no-remote".into(),
            "--profile".into(),
            profile.to_string_lossy().into(),
            "--kiosk".into(),
            app.url.clone(),
        ],
        _ => ["flatpak", "run", "--user", &app.id].map(String::from).to_vec(),
    }
}

fn prepare_profile(app: &App, profile: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(profile.join("extensions"))?;
    std::fs::write(profile.join("user.js"), prefs(app))?;
    if Path::new(WEBNAV).exists() {
        std::fs::copy(WEBNAV, profile.join("extensions/webnav@terra-tv-os.xpi"))?;
    }
    Ok(())
}

/// Runs an app and returns when it has closed. Only one runs at a time, to spare old machines.
pub fn run_app(app: &App) -> Res<()> {
    let profile = data_dir().join("web").join(&app.id);
    if app.kind == Kind::Web {
        prepare_profile(app, &profile).map_err(|e| format!("{}: {e}", app.name))?;
    }
    if app.gamepad {
        let _ = std::fs::write(RAW_GAMEPAD, "");
    }
    let args = arguments(app, &profile);
    let result = run_tool(&app.id, &args.iter().map(String::as_str).collect::<Vec<_>>());
    let _ = std::fs::remove_file(RAW_GAMEPAD);
    result
}

/// Runs any full-screen program so that the Home button can close it.
pub fn run_tool(id: &str, args: &[&str]) -> Res<()> {
    let _ = std::fs::remove_file(closed_file());
    let _ = std::fs::write(current_file(), id);
    // Every app starts full screen, so the on-screen keyboard has to start hidden for its toggle to match.
    let _ = crate::system::run("pkill", &["-USR1", "wvkbd-mobintl"]);
    let started = std::time::Instant::now();
    // A scope gathers every process of the app, so going home can stop all of them at once.
    let status = Command::new("systemd-run")
        .args(["--user", "--scope", "--collect", "--quiet", "--unit", SCOPE, "--"])
        .args(args)
        .env("MOZ_ENABLE_WAYLAND", "1")
        .status();
    let _ = std::fs::remove_file(current_file());
    let closed = std::fs::remove_file(closed_file()).is_ok();
    match status {
        Err(e) => Err(format!("Could not start: {e}")),
        Ok(s) if !s.success() && !closed && started.elapsed().as_secs() < 5 => Err(format!("It closed right away ({s}).")),
        Ok(_) => Ok(()),
    }
}

#[cfg(unix)]
fn home_socket() -> PathBuf {
    runtime_dir().join("terra-home")
}

/// Calls `f` each time the Home button is pressed while no app is open.
#[cfg(unix)]
pub fn on_home(f: impl Fn() + Send + 'static) {
    let _ = std::fs::remove_file(home_socket());
    match std::os::unix::net::UnixDatagram::bind(home_socket()) {
        Err(e) => eprintln!("Home button: {e}"),
        Ok(socket) => drop(std::thread::spawn(move || {
            while socket.recv(&mut [0; 1]).is_ok() {
                f();
            }
        })),
    }
}

/// Home button: close the running app; the interface is right behind it.
pub fn go_home() {
    use crate::system::run;
    if let Ok(id) = std::fs::read_to_string(current_file()) {
        let _ = std::fs::write(closed_file(), "");
        let _ = run("flatpak", &["kill", &id]); // flatpak apps live in a scope of their own
        let _ = run("systemctl", &["--user", "stop", SCOPE]);
        return;
    }
    #[cfg(unix)]
    let _ = std::os::unix::net::UnixDatagram::unbound().and_then(|s| s.send_to(b"h", home_socket()));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launch_arguments() {
        let mut app = crate::catalog::parse_manifest(
            r#"{"apps":[{"id":"a.b","name":"A","type":"web","url":"https://a.b/;reboot","user_agent":"x\"); evil(\""}]}"#,
            "o/r",
        )
        .unwrap()
        .remove(0);
        let args = arguments(&app, Path::new("/p"));
        assert_eq!(args, ["firefox-esr", "--no-remote", "--profile", "/p", "--kiosk", "https://a.b/;reboot"]);
        assert!(prefs(&app).contains(r#"override", "x\"); evil(\"");"#), "user agent stays inside its string");
        assert!(prefs(&app).contains("enabledScopes\", 9"));
        app.adblock = false;
        assert!(prefs(&app).contains("enabledScopes\", 1"));
        app.kind = Kind::Flathub;
        assert_eq!(arguments(&app, Path::new("/p")), ["flatpak", "run", "--user", "a.b"]);
    }
}
