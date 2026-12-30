//! Talking to the rest of the system through its own command line tools.

use crate::catalog::Res;
use std::process::{Command, Stdio};

/// Runs a program (never through a shell) and returns its output, or its error text.
pub fn run(program: &str, args: &[&str]) -> Res<String> {
    let out = Command::new(program)
        .args(args)
        .env("LC_ALL", "C.UTF-8")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("{program}: {e}"))?;
    if out.status.success() {
        return Ok(String::from_utf8_lossy(&out.stdout).into_owned());
    }
    let err = String::from_utf8_lossy(&out.stderr);
    let last = err.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("failed");
    Err(format!("{program}: {last}"))
}

/// Splits one line of `nmcli -t`, where ':' separates and '\' escapes.
fn nmcli_fields(line: &str) -> Vec<String> {
    let mut fields = vec![String::new()];
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => fields.last_mut().unwrap().extend(chars.next()),
            ':' => fields.push(String::new()),
            c => fields.last_mut().unwrap().push(c),
        }
    }
    fields
}

pub struct Wifi {
    pub ssid: String,
    pub signal: String,
    pub secured: bool,
    pub connected: bool,
}

pub fn wifi_list() -> Res<Vec<Wifi>> {
    let out = run("nmcli", &["-t", "-f", "IN-USE,SSID,SIGNAL,SECURITY", "device", "wifi", "list", "--rescan", "yes"])?;
    let mut list: Vec<Wifi> = Vec::new();
    for f in out.lines().map(nmcli_fields) {
        if f.len() == 4 && !f[1].is_empty() && !list.iter().any(|w| w.ssid == f[1]) {
            list.push(Wifi { connected: f[0] == "*", ssid: f[1].clone(), signal: f[2].clone(), secured: !f[3].is_empty() });
        }
    }
    Ok(list)
}

pub fn wifi_connect(ssid: &str, password: &str) -> Res<()> {
    // A saved connection with an old password would win over the new one.
    if !password.is_empty() {
        let _ = run("nmcli", &["connection", "delete", "id", ssid]);
    }
    let mut args = vec!["device", "wifi", "connect", ssid];
    if !password.is_empty() {
        args.extend(["password", password]);
    }
    run("nmcli", &args).map(drop)
}

/// Name of the active network, or None when offline.
pub fn network() -> Option<String> {
    let out = run("nmcli", &["-t", "-f", "TYPE,NAME", "connection", "show", "--active"]).ok()?;
    out.lines().map(nmcli_fields).find(|f| f.len() == 2 && (f[0].contains("wireless") || f[0].contains("ethernet"))).map(|f| f[1].clone())
}

pub struct Output {
    pub label: String,
    pub card: String,
    pub profile: String,
    pub active: bool,
}

/// Every place sound can go (speakers, HDMI, ...).
pub fn sound_outputs() -> Res<Vec<Output>> {
    parse_cards(&run("pactl", &["-f", "json", "list", "cards"])?)
}

fn parse_cards(json: &str) -> Res<Vec<Output>> {
    let cards: serde_json::Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let mut list: Vec<Output> = Vec::new();
    for card in cards.as_array().into_iter().flatten() {
        for (name, p) in card["profiles"].as_object().into_iter().flatten() {
            if p["sinks"].as_u64() == Some(0) || p["available"] == false || name == "pro-audio" || name.contains("surround") {
                continue;
            }
            let card_name = card["name"].as_str().unwrap_or("");
            let active = card["active_profile"] == **name;
            let output = |profile: &str| profile.split("+input:").next().map(str::to_owned);
            // The same output is listed again for each microphone: one tile, and keep a microphone on.
            match list.iter_mut().find(|o| o.card == card_name && output(&o.profile) == output(name)) {
                Some(o) if o.active => {}
                Some(o) => (o.profile, o.active) = (name.clone(), active),
                None => list.push(Output {
                    label: p["description"].as_str().unwrap_or(name).into(),
                    card: card_name.into(),
                    profile: name.clone(),
                    active,
                }),
            }
        }
    }
    Ok(list)
}

pub fn set_output(card: &str, profile: &str) -> Res<()> {
    run("pactl", &["set-card-profile", card, profile]).map(drop)
}

pub fn volume(change: &str) -> Res<String> {
    match change {
        "mute" => run("wpctl", &["set-mute", "@DEFAULT_AUDIO_SINK@", "toggle"])?,
        "" => String::new(),
        step => run("wpctl", &["set-volume", "-l", "1.0", "@DEFAULT_AUDIO_SINK@", step])?,
    };
    run("wpctl", &["get-volume", "@DEFAULT_AUDIO_SINK@"]).map(|s| s.trim().into())
}

pub fn firewall_on() -> bool {
    std::fs::read_to_string("/etc/ufw/ufw.conf").is_ok_and(|c| c.lines().any(|l| l.trim() == "ENABLED=yes"))
        && run("systemctl", &["is-active", "ufw"]).is_ok()
}

pub fn is_live() -> bool {
    std::path::Path::new("/run/live/medium").exists()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_tool_output() {
        assert_eq!(nmcli_fields(r"*:My\:Wifi\\:80:WPA2"), ["*", r"My:Wifi\", "80", "WPA2"]);
        let cards = r#"[{"name":"c","active_profile":"output:a+input:m","profiles":{
            "off":{"sinks":0,"available":true},"output:hdmi":{"description":"HDMI","sinks":1,"available":true},
            "output:a":{"description":"Speakers","sinks":1},"output:a+input:m":{"description":"Duplex","sinks":1},
            "output:a+input:n":{"sinks":1},"output:surround":{"sinks":1},"output:hdmi2":{"sinks":1,"available":false}}}]"#;
        let out = parse_cards(cards).unwrap();
        let seen: Vec<_> = out.iter().map(|o| (o.label.as_str(), o.profile.as_str(), o.active)).collect();
        assert_eq!(seen, [("Speakers", "output:a+input:m", true), ("HDMI", "output:hdmi", false)]);
    }
}
