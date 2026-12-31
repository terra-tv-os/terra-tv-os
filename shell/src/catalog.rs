//! Apps, where they come from, and installing them.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::system::run;

pub type Res<T> = Result<T, String>;

const DEFAULT_APPS: &str = include_str!("../default-apps.json");
pub const OFFICIAL: &str = "terra-tv-os/apps";
pub const FLATHUB: &str = "flathub";
const MAX_JSON: u64 = 4 * 1024 * 1024;
const MAX_ICON: u64 = 2 * 1024 * 1024;

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Web,
    Flathub,
    Native,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct App {
    pub id: String,
    pub name: String,
    #[serde(rename = "type")]
    pub kind: Kind,
    #[serde(default)]
    pub summary: String,
    #[serde(default = "default_category")]
    pub category: String,
    #[serde(default)]
    pub color: String,
    #[serde(default)]
    pub icon: String,
    /// Web apps: the page to open.
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub user_agent: String,
    #[serde(default = "yes")]
    pub adblock: bool,
    /// Native apps: name of the .flatpak file in the latest GitHub release.
    #[serde(default)]
    pub asset: String,
    /// The app reads the gamepad itself, so Terra must not turn it into keys.
    #[serde(default)]
    pub gamepad: bool,

    // Filled in by Terra, never trusted from terra.json.
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub permissions: Vec<String>,
}

fn default_category() -> String {
    "Apps".into()
}
fn yes() -> bool {
    true
}

#[derive(Deserialize)]
struct Manifest {
    apps: Vec<App>,
}

/// App IDs become directory names and command arguments, so keep them boring.
fn valid_id(id: &str) -> bool {
    id.len() <= 128
        && id.split('.').count() >= 2
        && id.split('.').all(|part| {
            !part.is_empty()
                && !part.starts_with('-')
                && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        })
}

fn valid_https(url: &str) -> bool {
    url.strip_prefix("https://").is_some_and(|rest| {
        rest.starts_with(|c: char| c.is_ascii_alphanumeric())
            && !url.chars().any(|c| c.is_whitespace() || c.is_control())
    })
}

fn check(app: &App) -> Res<()> {
    if !valid_id(&app.id) {
        return Err(format!("\"{}\" is not a valid app id", app.id));
    }
    let bad = |what: &str| Err(format!("{}: {what}", app.id));
    let printable = |s: &str| !s.chars().any(char::is_control);
    if app.name.trim().is_empty() || app.name.len() > 80 || !printable(&app.name) {
        return bad("bad name");
    }
    if app.category.len() > 40 || !printable(&app.category) || app.summary.len() > 500 {
        return bad("category or summary too long");
    }
    if !app.icon.is_empty() && !valid_https(&app.icon) {
        return bad("icon must be an https address");
    }
    if !printable(&app.user_agent) {
        return bad("bad user_agent");
    }
    match app.kind {
        Kind::Web if !valid_https(&app.url) => bad("url must be an https address"),
        Kind::Native if !app.asset.ends_with(".flatpak") => bad("asset must be a .flatpak file"),
        _ => Ok(()),
    }
}

pub fn parse_manifest(text: &str, source: &str) -> Res<Vec<App>> {
    let manifest: Manifest =
        serde_json::from_str(text).map_err(|e| format!("{source}: terra.json: {e}"))?;
    let mut apps: Vec<App> = Vec::new();
    for mut app in manifest.apps {
        check(&app).map_err(|e| format!("{source}: {e}"))?;
        if apps.iter().any(|a| a.id == app.id) {
            return Err(format!("{source}: {} is listed twice", app.id));
        }
        app.source = source.into();
        app.version.clear();
        app.permissions.clear();
        apps.push(app);
    }
    Ok(apps)
}

/// Accepts "owner", "owner/repo" or a github.com link; returns "owner" or "owner/repo".
pub fn parse_source(input: &str) -> Res<String> {
    let s = input.trim();
    let s = s.strip_prefix("https://").or_else(|| s.strip_prefix("http://")).unwrap_or(s);
    let s = s.strip_prefix("www.").unwrap_or(s);
    let mut parts: Vec<&str> = s.split('/').filter(|p| !p.is_empty()).collect();
    if parts.first().is_some_and(|p| p.eq_ignore_ascii_case("github.com")) {
        parts.remove(0);
        // github.com/orgs/NAME/repositories is what the address bar shows for an org.
        if parts.first() == Some(&"orgs") {
            parts = parts.into_iter().skip(1).take(1).collect();
        }
        parts.truncate(2);
    }
    let owner_ok = |o: &str| {
        o.len() <= 39 && !o.starts_with('-') && o.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
    };
    let repo_ok = |r: &str| {
        r.len() <= 100
            && r != "."
            && r != ".."
            && r.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
    };
    match parts[..] {
        [owner] if owner_ok(owner) => Ok(owner.to_lowercase()),
        [owner, repo] if owner_ok(owner) && repo_ok(repo.trim_end_matches(".git")) => {
            Ok(format!("{owner}/{}", repo.trim_end_matches(".git")).to_lowercase())
        }
        _ => Err("Type a GitHub name like owner/repo, or just the owner.".into()),
    }
}

// ---------- network ----------

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .https_only(true)
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        .user_agent("terra-tv-os")
        .build()
        .into()
}

fn net_error(url: &str, e: ureq::Error) -> String {
    match e {
        ureq::Error::StatusCode(404) => format!("Not found: {url}"),
        ureq::Error::StatusCode(403 | 429) if url.contains("api.github.com") => {
            "GitHub's hourly limit was reached. Try again in an hour.".into()
        }
        e => format!("Could not reach {}: {e}", url.split('/').nth(2).unwrap_or(url)),
    }
}

fn get(url: &str) -> Res<String> {
    let mut r = agent().get(url).call().map_err(|e| net_error(url, e))?;
    r.body_mut().with_config().limit(MAX_JSON).read_to_string().map_err(|e| net_error(url, e))
}

fn get_json(url: &str) -> Res<serde_json::Value> {
    serde_json::from_str(&get(url)?).map_err(|e| format!("{url}: {e}"))
}

fn fetch_repo(repo: &str) -> Res<Vec<App>> {
    let text = get(&format!("https://raw.githubusercontent.com/{repo}/HEAD/terra.json")).map_err(|e| {
        if e.starts_with("Not found") {
            format!("github.com/{repo} does not exist or has no terra.json file.")
        } else {
            e
        }
    })?;
    parse_manifest(&text, repo)
}

/// All apps offered by a source. For an owner: every public repo with the topic `terra-app`.
pub fn fetch_source(source: &str) -> Res<Vec<App>> {
    if source.contains('/') {
        return fetch_repo(source);
    }
    let mut apps = Vec::new();
    let mut found = false;
    // shortcut: first 1000 repos of an owner, raise if anyone ever has more
    for page in 1..=10 {
        let url = format!("https://api.github.com/users/{source}/repos?per_page=100&page={page}");
        let json = get_json(&url)?;
        let repos = json.as_array().ok_or("GitHub sent an unexpected answer")?;
        for repo in repos {
            let tagged = repo["topics"].as_array().is_some_and(|t| t.iter().any(|t| t == "terra-app"));
            let Some(name) = repo["full_name"].as_str().filter(|_| tagged) else { continue };
            found = true;
            match fetch_repo(&name.to_lowercase()) {
                Ok(list) => apps.extend(list),
                Err(e) => eprintln!("skipped {name}: {e}"), // one broken repo must not hide the others
            }
        }
        if repos.len() < 100 {
            break;
        }
    }
    if !found {
        return Err(format!("{source} has no public repos with the topic \"terra-app\"."));
    }
    Ok(apps)
}

fn flathub_hits(json: serde_json::Value) -> Vec<App> {
    let text = |v: &serde_json::Value| v.as_str().unwrap_or("").to_string();
    json["hits"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|h| App {
            id: text(&h["app_id"]),
            name: text(&h["name"]),
            kind: Kind::Flathub,
            summary: text(&h["summary"]),
            category: if text(&h["main_categories"]) == "game" { "Games".into() } else { default_category() },
            color: "#20242c".into(),
            icon: text(&h["icon"]),
            url: String::new(),
            user_agent: String::new(),
            adblock: true,
            asset: String::new(),
            gamepad: text(&h["main_categories"]) == "game",
            source: FLATHUB.into(),
            version: String::new(),
            permissions: vec![],
        })
        .filter(|a| check(a).is_ok())
        .collect()
}

/// `list` is an API path such as "popular" or "category/game".
pub fn flathub_collection(list: &str) -> Res<Vec<App>> {
    Ok(flathub_hits(get_json(&format!(
        "https://flathub.org/api/v2/collection/{list}?page=1&per_page=40"
    ))?))
}

pub fn flathub_search(query: &str) -> Res<Vec<App>> {
    let url = "https://flathub.org/api/v2/search?hits_per_page=40";
    let body = serde_json::json!({ "query": query }).to_string();
    let mut r = agent()
        .post(url)
        .header("content-type", "application/json")
        .send(body)
        .map_err(|e| net_error(url, e))?;
    let text =
        r.body_mut().with_config().limit(MAX_JSON).read_to_string().map_err(|e| net_error(url, e))?;
    Ok(flathub_hits(serde_json::from_str(&text).map_err(|e| e.to_string())?))
}

/// Local path of an app's icon, downloading it on first use.
pub fn icon_path(app: &App) -> Option<PathBuf> {
    if app.icon.is_empty() {
        let file = format!("{}.svg", app.id);
        return ["/usr/share/terra/icons", concat!(env!("CARGO_MANIFEST_DIR"), "/icons")]
            .iter()
            .map(|d| Path::new(d).join(&file))
            .find(|p| p.exists());
    }
    let ext = [".svg", ".jpg", ".jpeg"].into_iter().find(|e| app.icon.ends_with(e)).unwrap_or(".png");
    let path = data_dir().join("icons").join(format!("{}{ext}", hex(&Sha256::digest(&app.icon))));
    if !path.exists() {
        std::fs::create_dir_all(path.parent()?).ok()?;
        let mut r = agent().get(&app.icon).call().ok()?;
        let bytes = r.body_mut().with_config().limit(MAX_ICON).read_to_vec().ok()?;
        write_atomic(&path, &bytes).ok()?;
    }
    Some(path)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

// ---------- state on disk ----------

#[derive(Serialize, Deserialize, Clone, Default)]
pub struct State {
    pub sources: Vec<String>,
    pub installed: Vec<App>,
}

pub fn data_dir() -> PathBuf {
    let var = |v: &str| std::env::var_os(v).map(PathBuf::from);
    var("TERRA_DATA")
        .or_else(|| var("XDG_DATA_HOME").map(|d| d.join("terra")))
        .or_else(|| var("HOME").or_else(|| var("USERPROFILE")).map(|d| d.join(".local/share/terra")))
        .unwrap_or_else(|| ".".into())
}

pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension(format!("tmp{}", std::process::id()));
    let mut f = std::fs::File::create(&tmp)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    std::fs::rename(tmp, path)
}

impl State {
    pub fn load() -> State {
        let path = data_dir().join("state.json");
        match std::fs::read(&path) {
            Ok(bytes) => match serde_json::from_slice(&bytes) {
                Ok(state) => return state,
                Err(e) => {
                    eprintln!("{}: {e}; starting fresh", path.display());
                    let _ = std::fs::rename(&path, path.with_extension("broken"));
                }
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => eprintln!("{}: {e}", path.display()),
        }
        State {
            sources: vec![],
            installed: parse_manifest(DEFAULT_APPS, OFFICIAL).expect("default-apps.json is valid"),
        }
    }

    pub fn save(&self) -> Res<()> {
        let dir = data_dir();
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let json = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        write_atomic(&dir.join("state.json"), &json).map_err(|e| format!("Could not save: {e}"))
    }

    pub fn get(&self, id: &str) -> Option<&App> {
        self.installed.iter().find(|a| a.id == id)
    }

    /// One source must not be able to replace an app that came from another.
    pub fn can_install(&self, app: &App) -> Res<()> {
        match self.get(&app.id) {
            Some(old) if old.source != app.source => Err(format!(
                "{} is already installed from {}. Remove it first.",
                app.name, old.source
            )),
            _ => Ok(()),
        }
    }

    /// Moves an app past its neighbour in the same row.
    pub fn shift(&mut self, id: &str, step: isize) {
        let Some(app) = self.get(id) else { return };
        let row: Vec<usize> = (0..self.installed.len()).filter(|i| self.installed[*i].category == app.category).collect();
        let at = row.iter().position(|i| self.installed[*i].id == id);
        if let Some((from, to)) = at.and_then(|at| Some((row[at], *row.get(at.checked_add_signed(step)?)?))) {
            self.installed.swap(from, to);
        }
    }

    pub fn put(&mut self, app: App) {
        match self.installed.iter_mut().find(|a| a.id == app.id) {
            Some(old) => *old = app,
            None => self.installed.push(app),
        }
    }
}

// ---------- installing ----------

/// An app that is ready to install, with everything the user should see first.
#[derive(Clone)]
pub struct Prepared {
    pub app: App,
    bundle: Option<PathBuf>,
}

/// Looks up permissions; for native apps also downloads and verifies the file. Installs nothing.
pub fn prepare(app: &App) -> Res<Prepared> {
    let mut app = app.clone();
    check(&app)?;
    let mut bundle = None;
    match app.kind {
        Kind::Web => {}
        Kind::Flathub => {
            add_flathub()?;
            let meta = run("flatpak", &["remote-info", "--user", "--show-metadata", "flathub", &app.id])?;
            app.permissions = permissions(&meta);
        }
        Kind::Native => {
            let (tag, url, digest) = latest_release(&app)?;
            let file = download(&url, &digest)?;
            let meta = inspect_bundle(&file, &app.id).inspect_err(|_| {
                let _ = std::fs::remove_file(&file);
            })?;
            app.permissions = permissions(&meta);
            app.version = tag;
            bundle = Some(file);
        }
    }
    Ok(Prepared { app, bundle })
}

pub fn install(p: &Prepared) -> Res<()> {
    match (&p.app.kind, &p.bundle) {
        (Kind::Web, _) => Ok(()),
        (Kind::Flathub, _) => {
            run("flatpak", &["install", "--user", "-y", "--noninteractive", "--or-update", "flathub", &p.app.id])
                .map(drop)
        }
        (Kind::Native, Some(file)) => {
            add_flathub()?; // runtimes come from Flathub
            let r = run(
                "flatpak",
                &["install", "--user", "-y", "--noninteractive", "--or-update", "--bundle", &file.to_string_lossy()],
            );
            let _ = std::fs::remove_file(file);
            r.map(drop)
        }
        (Kind::Native, None) => Err("nothing was downloaded".into()),
    }
}

pub fn uninstall(app: &App) -> Res<()> {
    match app.kind {
        Kind::Web => {
            let profile = data_dir().join("web").join(&app.id);
            match std::fs::remove_dir_all(profile) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
                _ => Ok(()),
            }
        }
        _ => run("flatpak", &["uninstall", "--user", "-y", "--noninteractive", "--delete-data", &app.id]).map(drop),
    }
}

fn add_flathub() -> Res<()> {
    let url = "https://dl.flathub.org/repo/flathub.flatpakrepo";
    run("flatpak", &["remote-add", "--user", "--if-not-exists", "flathub", url]).map(drop)
}

fn latest_release(app: &App) -> Res<(String, String, String)> {
    let json = get_json(&format!("https://api.github.com/repos/{}/releases/latest", app.source))?;
    pick_asset(&json, &app.asset)
}

/// (tag, download url, sha256)
fn pick_asset(release: &serde_json::Value, asset: &str) -> Res<(String, String, String)> {
    let found = release["assets"]
        .as_array()
        .and_then(|a| a.iter().find(|a| a["name"] == asset))
        .ok_or_else(|| format!("The latest release has no file called {asset}"))?;
    let url = found["browser_download_url"].as_str().filter(|u| valid_https(u)).ok_or("bad download address")?;
    let digest = found["digest"]
        .as_str()
        .and_then(|d| d.strip_prefix("sha256:"))
        .ok_or("GitHub has no checksum for this file; the developer must upload it again")?;
    let tag = release["tag_name"].as_str().unwrap_or("").to_string();
    Ok((tag, url.into(), digest.into()))
}

fn download(url: &str, sha256: &str) -> Res<PathBuf> {
    let dir = data_dir().join("downloads");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join("app.flatpak");
    let mut r = agent().get(url).call().map_err(|e| net_error(url, e))?;
    let result = copy_verified(&mut r.body_mut().as_reader(), &path, sha256);
    if result.is_err() {
        let _ = std::fs::remove_file(&path);
    }
    result.map(|_| path)
}

fn copy_verified(from: &mut impl Read, to: &Path, sha256: &str) -> Res<()> {
    let mut file = std::fs::File::create(to).map_err(|e| e.to_string())?;
    let mut hash = Sha256::new();
    let mut buf = vec![0; 64 * 1024];
    loop {
        let n = from.read(&mut buf).map_err(|e| format!("Download failed: {e}"))?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
        file.write_all(&buf[..n]).map_err(|e| format!("Download failed: {e}"))?;
    }
    if hex(&hash.finalize()).eq_ignore_ascii_case(sha256) {
        Ok(())
    } else {
        Err("The download is damaged or was tampered with (checksum mismatch).".into())
    }
}

/// Unpacks the bundle into a throwaway repo to read its real ID and permissions before installing.
fn inspect_bundle(file: &Path, id: &str) -> Res<String> {
    let tmp = data_dir().join("downloads/inspect");
    let _ = std::fs::remove_dir_all(&tmp);
    let repo = format!("--repo={}", tmp.display());
    let result = (|| {
        run("ostree", &["init", &repo, "--mode=archive"])?;
        run("flatpak", &["build-import-bundle", "--no-update-summary", &tmp.to_string_lossy(), &file.to_string_lossy()])?;
        let refs = run("ostree", &["refs", &repo])?;
        let app_ref = bundle_ref(&refs, id)?;
        run("ostree", &["cat", &repo, app_ref, "/metadata"])
    })();
    let _ = std::fs::remove_dir_all(&tmp);
    result
}

fn bundle_ref<'a>(refs: &'a str, id: &str) -> Res<&'a str> {
    let mut lines = refs.lines().map(str::trim).filter(|l| !l.is_empty());
    match (lines.next(), lines.next()) {
        (Some(r), None) if r.starts_with(&format!("app/{id}/")) => Ok(r),
        _ => Err(format!("The file does not contain {id}. It was not installed.")),
    }
}

/// Turns flatpak metadata into sentences a person can judge.
fn permissions(metadata: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut section = "";
    for line in metadata.lines().map(str::trim) {
        if line.starts_with('[') {
            section = line;
            continue;
        }
        let Some((key, value)) = line.split_once('=') else { continue };
        if section == "[Context]" {
            for v in value.split(';').filter(|v| !v.is_empty() && !v.starts_with('!')) {
                out.push(match (key, v) {
                    ("shared", "network") => "Internet and local network".into(),
                    ("sockets", "pulseaudio") => "Sound and microphone".into(),
                    ("sockets", "wayland" | "x11" | "fallback-x11") | ("shared", "ipc") | ("devices", "dri") => continue,
                    ("sockets", "session-bus" | "system-bus") => format!("Full control of other programs ({v})"),
                    ("devices", "all") => "All devices, including cameras".into(),
                    ("filesystems", _) if v.starts_with("host") || v.starts_with("home") => {
                        format!("Your files ({v})")
                    }
                    ("filesystems", _) => format!("Folder: {v}"),
                    _ => format!("{key}: {v}"),
                });
            }
        } else if section.ends_with("Bus Policy]") {
            out.push(format!("Talks to: {key}"));
        }
    }
    out
}

/// Background update of everything the user installed. Returns what happened, one line each.
pub fn update_all() -> Vec<String> {
    let mut log = Vec::new();
    if let Err(e) = run("flatpak", &["update", "--user", "-y", "--noninteractive"]) {
        log.push(format!("Flathub apps: {e}"));
    }
    let mut offered: std::collections::HashMap<String, Res<Vec<App>>> = Default::default();
    for old in State::load().installed {
        if old.kind == Kind::Flathub {
            continue;
        }
        let list = offered.entry(old.source.clone()).or_insert_with_key(|s| fetch_repo(s));
        let new = match list {
            Ok(apps) => apps.iter().find(|a| a.id == old.id && a.kind == old.kind).cloned(),
            Err(e) => {
                log.push(format!("{}: {e}", old.name));
                continue;
            }
        };
        let Some(mut new) = new else { continue }; // no longer offered: keep what works
        if new.kind == Kind::Web {
            new.adblock = old.adblock; // the user's own choice
        } else {
            match update_native(&old, &new) {
                Ok(Some(app)) => new = app,
                Ok(None) => continue,
                Err(e) => {
                    log.push(format!("{}: {e}", old.name));
                    continue;
                }
            }
        }
        if new != old {
            log.push(format!("Updated {}", new.name));
            // Reload: the interface may have changed the file while we were downloading.
            let mut state = State::load();
            if state.get(&new.id).is_some() {
                state.put(new);
                if let Err(e) = state.save() {
                    log.push(e);
                }
            }
        }
    }
    log
}

fn update_native(old: &App, new: &App) -> Res<Option<App>> {
    if latest_release(new)?.0 == old.version {
        return Ok(None);
    }
    let p = prepare(new)?;
    if let Some(extra) = p.app.permissions.iter().find(|x| !old.permissions.contains(x)) {
        return Err(format!("the new version wants more access ({extra}). Install it from the Store to allow that."));
    }
    install(&p)?;
    Ok(Some(p.app))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(app: &str) -> Res<Vec<App>> {
        parse_manifest(&format!(r#"{{"name":"t","apps":[{app}]}}"#), "o/r")
    }

    #[test]
    fn manifest_validation() {
        assert_eq!(parse_manifest(DEFAULT_APPS, OFFICIAL).unwrap().len(), 21);
        let ok = r#"{"id":"a.b","name":"A","type":"web","url":"https://a.b/","source":"flathub","version":"9"}"#;
        let app = &one(ok).unwrap()[0];
        assert_eq!((app.source.as_str(), app.version.as_str(), app.adblock), ("o/r", "", true));
        assert!(one(&format!("{ok},{ok}")).is_err(), "duplicate");
        for bad in [
            r#"{"id":"a.b","name":"A","type":"web","url":"http://a.b/"}"#,
            r#"{"id":"a.b","name":"A","type":"web","url":"https://-x"}"#,
            r#"{"id":"a.b","name":"A","type":"web","url":"https://a.b/ --profile x"}"#,
            r#"{"id":"../../x","name":"A","type":"web","url":"https://a.b/"}"#,
            r#"{"id":"--user.x","name":"A","type":"flathub"}"#,
            r#"{"id":"nodots","name":"A","type":"flathub"}"#,
            r#"{"id":"a.b","name":"","type":"flathub"}"#,
            r#"{"id":"a.b","name":"A","type":"native","asset":"x.sh"}"#,
            r#"{"id":"a.b","name":"A","type":"native"}"#,
            r#"{"id":"a.b","name":"A","type":"root"}"#,
        ] {
            assert!(one(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn github_links() {
        for (input, want) in [
            ("terra-tv-os", "terra-tv-os"),
            (" Terra-TV-OS/Apps ", "terra-tv-os/apps"),
            ("https://github.com/o/r.git", "o/r"),
            ("github.com/o/r/tree/main/x", "o/r"),
            ("https://github.com/orgs/terra-tv-os/repositories", "terra-tv-os"),
            ("https://www.github.com/o/", "o"),
        ] {
            assert_eq!(parse_source(input).as_deref(), Ok(want), "{input}");
        }
        for bad in ["", "https://evil.example/o/r", "o/..", "a b", "o/r?x=1", "a/b/c"] {
            assert!(parse_source(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn sources_cannot_replace_each_other() {
        let mut state = State::default();
        let app = one(r#"{"id":"a.b","name":"A","type":"flathub"}"#).unwrap().remove(0);
        state.put(app.clone());
        assert!(state.can_install(&app).is_ok());
        assert!(state.can_install(&App { source: "evil/repo".into(), ..app }).is_err());
    }

    #[test]
    fn moving_apps() {
        let app = |id: &str, category: &str| one(&format!(r#"{{"id":"{id}","name":"A","type":"flathub","category":"{category}"}}"#)).unwrap().remove(0);
        let mut state = State { sources: vec![], installed: vec![app("a.a", "Watch"), app("b.b", "Games"), app("c.c", "Watch")] };
        let order = |s: &State| s.installed.iter().map(|a| a.id.clone()).collect::<Vec<_>>();
        state.shift("a.a", -1); // already first
        state.shift("b.b", 1); // alone in its row
        state.shift("no.such", 1);
        assert_eq!(order(&state), ["a.a", "b.b", "c.c"]);
        state.shift("a.a", 1);
        assert_eq!(order(&state), ["c.c", "b.b", "a.a"]);
    }

    #[test]
    fn checksum_and_bundle_id() {
        let file = std::env::temp_dir().join(format!("terra-test-{}", std::process::id()));
        let abc = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert!(copy_verified(&mut &b"abc"[..], &file, abc).is_ok());
        assert!(copy_verified(&mut &b"abd"[..], &file, abc).is_err());
        std::fs::remove_file(file).unwrap();

        assert!(bundle_ref("app/a.b/x86_64/master\n", "a.b").is_ok());
        assert!(bundle_ref("app/a.bc/x86_64/master\n", "a.b").is_err());
        assert!(bundle_ref("app/a.b/x86_64/master\napp/c.d/x86_64/master\n", "a.b").is_err());

        let release = serde_json::json!({"tag_name":"v1","assets":[{"name":"x.flatpak","browser_download_url":"https://github.com/x"}]});
        assert!(pick_asset(&release, "x.flatpak").is_err(), "no digest");
    }

    #[test]
    fn permission_text() {
        let p = permissions("[Application]\nname=a.b\n[Context]\nshared=network;ipc;\nfilesystems=host;!home;\n[Session Bus Policy]\norg.x=talk\n");
        assert_eq!(p, ["Internet and local network", "Your files (host)", "Talks to: org.x"]);
    }
}
