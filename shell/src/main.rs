mod catalog;
mod launch;
mod system;

use catalog::{App, Kind, Prepared, Res, State};
use slint::platform::Key;
use slint::{Color, ComponentHandle, Image, ModelRc, SharedString, VecModel};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::time::{Duration, Instant};

slint::include_modules!();

const UPDATE_STATUS: &str = "/var/lib/terra/update-status";
const STORE_MAX_AGE: Duration = Duration::from_secs(24 * 3600);

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Home,
    Store,
    Settings,
    Wifi,
    Sound,
    Manage,
    Power,
}

#[derive(Clone)]
enum Action {
    Close,
    Go(Page),
    Open(String),
    Menu(String),
    ToggleAds(String),
    Uninstall(String),
    Offer(Box<App>),
    Install(Box<Prepared>),
    Search,
    AddSource,
    RemoveSource(String),
    Refresh,
    Wifi(String, bool),
    Output(String, String),
    Volume(&'static str),
    Update,
    Firewall,
    About,
    Terminal,
    Desktop,
    InstallOs,
    System(&'static str),
}

struct Item {
    title: String,
    subtitle: String,
    color: String,
    app: Option<App>,
    action: Action,
}

fn item(title: &str, subtitle: impl Into<String>, action: Action) -> Item {
    Item { title: title.into(), subtitle: subtitle.into(), color: "#20242c".into(), app: None, action }
}

struct Dialog {
    title: String,
    text: String,
    buttons: Vec<(String, Action)>,
    selected: usize,
}

enum Asking {
    Search,
    Source,
    WifiPassword(String),
}

struct Prompt {
    title: String,
    text: String,
    asking: Asking,
    shift: bool,
    row: usize,
    col: usize,
}

const KEYS: [&str; 6] =
    ["1234567890", "qwertyuiop", "asdfghjkl-", "zxcvbnm._/", "@!#$%&*+=?", ""];
const SPECIAL: [&str; 4] = ["Shift", "Space", "Delete", "Done"];

impl Prompt {
    fn keys(&self) -> Vec<Vec<String>> {
        let case = |c: char| if self.shift { c.to_uppercase().to_string() } else { c.to_string() };
        KEYS.iter()
            .map(|r| if r.is_empty() { SPECIAL.map(String::from).to_vec() } else { r.chars().map(case).collect() })
            .collect()
    }

    fn step(&mut self, rows: isize, cols: isize) {
        let old = self.keys()[self.row].len();
        self.row = (self.row as isize + rows).rem_euclid(KEYS.len() as isize) as usize;
        let len = self.keys()[self.row].len();
        // Keep the finger roughly in place between rows of different length.
        self.col = (self.col * len / old) as isize as usize;
        self.col = (self.col as isize + cols).rem_euclid(len as isize) as usize;
    }

    /// Presses the selected key; true means "Done".
    fn press(&mut self) -> bool {
        let key = self.keys()[self.row][self.col].clone();
        match key.as_str() {
            "Shift" => self.shift = !self.shift,
            "Space" => self.text.push(' '),
            "Delete" => drop(self.text.pop()),
            "Done" => return true,
            k => self.text.push_str(k),
        }
        false
    }
}

#[derive(Default)]
struct Store {
    loaded: Option<Instant>,
    sections: Vec<(String, Vec<App>)>,
    sources: BTreeMap<String, Res<Vec<App>>>,
    search: Option<(String, Vec<App>)>,
}

struct Ui {
    window: AppWindow,
    state: State,
    page: Page,
    rows: Vec<(String, Vec<Item>)>,
    row: usize,
    col: usize,
    dialog: Option<Dialog>,
    prompt: Option<Prompt>,
    store: Store,
    wifi: Vec<system::Wifi>,
    outputs: Vec<system::Output>,
    volume: String,
    icons: HashMap<String, Image>,
    busy: bool,
}

thread_local!(static UI: RefCell<Option<Ui>> = const { RefCell::new(None) });

fn with(f: impl FnOnce(&mut Ui)) {
    UI.with_borrow_mut(|ui| f(ui.as_mut().expect("interface is running")));
}

/// Runs `job` off the interface thread, then `done` back on it.
fn work<T: Send + 'static>(job: impl FnOnce() -> T + Send + 'static, done: impl FnOnce(&mut Ui, T) + Send + 'static) {
    std::thread::spawn(move || {
        let result = job();
        let _ = slint::invoke_from_event_loop(move || with(|ui| done(ui, result)));
    });
}

fn update_status() -> String {
    std::fs::read_to_string(UPDATE_STATUS).unwrap_or_default().trim().to_string()
}

fn parse_color(hex: &str) -> Color {
    let n = hex.strip_prefix('#').filter(|h| h.len() == 6).and_then(|h| u32::from_str_radix(h, 16).ok());
    Color::from_argb_encoded(0xff000000 | n.unwrap_or(0x2f3b52))
}

fn is_light(c: Color) -> bool {
    299 * c.red() as u32 + 587 * c.green() as u32 + 114 * c.blue() as u32 > 150_000
}

fn model<T: Clone + 'static>(items: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(items))
}

impl Ui {
    // ---------- pages ----------

    fn build(&self) -> (&'static str, Vec<(String, Vec<Item>)>) {
        let app_item = |app: &App, action: Action| Item {
            title: app.name.clone(),
            subtitle: app.summary.clone(),
            color: app.color.clone(),
            app: Some(app.clone()),
            action,
        };
        match self.page {
            Page::Home => {
                let mut menu = vec![
                    item("Store", "Get more apps", Action::Go(Page::Store)),
                    item("Settings", "Wi-Fi, sound, updates", Action::Go(Page::Settings)),
                    item("Power", "", Action::Go(Page::Power)),
                ];
                if system::is_live() {
                    menu.insert(0, item("Install Terra", "Put it on this computer", Action::InstallOs));
                }
                let mut rows = vec![("Terra".to_string(), menu)];
                for app in &self.state.installed {
                    let card = app_item(app, Action::Open(app.id.clone()));
                    match rows.iter_mut().skip(1).find(|r| r.0 == app.category) {
                        Some(row) => row.1.push(card),
                        None => rows.push((app.category.clone(), vec![card])),
                    }
                }
                ("Terra", rows)
            }
            Page::Store => {
                let offers = |apps: &[App]| -> Vec<Item> {
                    apps.iter()
                        .map(|a| {
                            let mut i = app_item(a, Action::Offer(Box::new(a.clone())));
                            if self.state.get(&a.id).is_some() {
                                i.subtitle = "Installed".into();
                            }
                            i
                        })
                        .collect()
                };
                let mut rows = vec![(
                    "Find apps".to_string(),
                    vec![
                        item("Search", "Everything on Flathub", Action::Search),
                        item("+", "Add a GitHub repo or org", Action::AddSource),
                        item("Refresh", "Check for new apps", Action::Refresh),
                    ],
                )];
                if let Some((query, apps)) = &self.store.search {
                    rows.push((format!("Results for \"{query}\" ({})", apps.len()), offers(apps)));
                }
                for (source, result) in &self.store.sources {
                    let official = source == catalog::OFFICIAL;
                    let mut cards = match result {
                        Ok(apps) => offers(apps),
                        Err(e) => vec![item("Could not load", e.clone(), Action::Refresh)],
                    };
                    if !official {
                        cards.push(item("Remove source", source.clone(), Action::RemoveSource(source.clone())));
                    }
                    let title = if official { "Terra".into() } else { format!("Added by you: {source}") };
                    rows.push((title, cards));
                }
                rows.extend(self.store.sections.iter().map(|(t, apps)| (t.clone(), offers(apps))));
                ("Store", rows)
            }
            Page::Settings => {
                let status = update_status();
                let firewall = if system::firewall_on() { "On, incoming blocked" } else { "Off" };
                (
                    "Settings",
                    vec![
                        (
                            "Your TV".into(),
                            vec![
                                item("Wi-Fi", "", Action::Go(Page::Wifi)),
                                item("Sound", "", Action::Go(Page::Sound)),
                                item("Manage apps", "Remove, ad blocking", Action::Go(Page::Manage)),
                                item("Update now", if status.is_empty() { "Never checked".into() } else { status }, Action::Update),
                            ],
                        ),
                        (
                            "This computer".into(),
                            vec![
                                item("Firewall", firewall, Action::Firewall),
                                item("Desktop", "Use it as a normal PC", Action::Desktop),
                                item("Terminal", "Command line", Action::Terminal),
                                item("About", "", Action::About),
                            ],
                        ),
                    ],
                )
            }
            Page::Wifi => {
                let cards = self.wifi.iter().map(|w| {
                    let note = if w.connected { "Connected".into() } else { format!("Signal {}%", w.signal) };
                    item(&w.ssid, note, Action::Wifi(w.ssid.clone(), w.secured))
                });
                // Tiles in rows of five, so the whole list is visible.
                let mut cards: Vec<Item> = cards.collect();
                cards.push(item("Scan again", "", Action::Go(Page::Wifi)));
                ("Wi-Fi", chunk("Networks", cards))
            }
            Page::Sound => {
                let outputs = self.outputs.iter().map(|o| {
                    item(&o.label, if o.active { "In use" } else { "" }, Action::Output(o.card.clone(), o.profile.clone()))
                });
                let mut rows = vec![(
                    self.volume.clone(),
                    vec![
                        item("Louder", "", Action::Volume("5%+")),
                        item("Quieter", "", Action::Volume("5%-")),
                        item("Mute", "", Action::Volume("mute")),
                    ],
                )];
                rows.extend(chunk("Play sound through", outputs.collect()));
                ("Sound", rows)
            }
            Page::Manage => {
                let cards = self.state.installed.iter().map(|a| app_item(a, Action::Menu(a.id.clone()))).collect();
                ("Manage apps", chunk("Installed", cards))
            }
            Page::Power => (
                "Power",
                vec![(
                    String::new(),
                    vec![
                        item("Turn off", "", Action::System("poweroff")),
                        item("Restart", "", Action::System("reboot")),
                        item("Sleep", "", Action::System("suspend")),
                    ],
                )],
            ),
        }
    }

    fn render(&mut self) {
        let (heading, mut rows) = self.build();
        rows.retain(|r| !r.1.is_empty());
        self.rows = rows;
        self.row = self.row.min(self.rows.len().saturating_sub(1));
        self.col = self.col.min(self.rows.get(self.row).map_or(0, |r| r.1.len() - 1));
        let rows = self.rows.iter().map(|(title, items)| CardRow {
            title: title.into(),
            cards: model(
                items
                    .iter()
                    .map(|i| {
                        let color = parse_color(&i.color);
                        let icon = i.app.as_ref().and_then(|a| self.icons.get(&icon_key(a))).cloned();
                        Card {
                            title: (&i.title).into(),
                            subtitle: (&i.subtitle).into(),
                            color,
                            dark_text: is_light(color),
                            icon: icon.unwrap_or_default(),
                        }
                    })
                    .collect(),
            ),
        });
        self.window.set_rows(model(rows.collect()));
        self.window.set_heading(heading.into());
        self.show_position();
    }

    fn show_position(&self) {
        self.window.set_sel_row(self.row as i32);
        self.window.set_sel_col(self.col as i32);
    }

    fn show_overlays(&self) {
        let w = &self.window;
        if let Some(d) = &self.dialog {
            w.set_dialog_title((&d.title).into());
            w.set_dialog_text((&d.text).into());
            w.set_dialog_buttons(model(d.buttons.iter().map(|b| SharedString::from(&b.0)).collect()));
            w.set_dialog_selected(d.selected as i32);
        }
        if let Some(p) = &self.prompt {
            w.set_prompt_title((&p.title).into());
            w.set_prompt_text((&p.text).into());
            let keys = p.keys().into_iter();
            w.set_prompt_keys(model(
                keys.map(|r| KeyRow { keys: model(r.into_iter().map(SharedString::from).collect()) }).collect(),
            ));
            w.set_key_row(p.row as i32);
            w.set_key_col(p.col as i32);
        }
        w.set_dialog_open(self.dialog.is_some());
        w.set_prompt_open(self.prompt.is_some());
    }

    fn go(&mut self, page: Page) {
        self.page = page;
        // On Home start on the apps, not on the menu above them.
        self.row = if page == Page::Home { 1 } else { 0 };
        self.col = 0;
        self.render();
        match page {
            Page::Store if self.store.loaded.is_none_or(|t| t.elapsed() > STORE_MAX_AGE) => self.load_store(),
            Page::Wifi => {
                self.status("Looking for networks...");
                work(system::wifi_list, |ui, r| {
                    ui.status("");
                    match r {
                        Ok(list) => ui.wifi = list,
                        Err(e) => ui.message("Wi-Fi", &e),
                    }
                    ui.render();
                });
            }
            Page::Sound => self.load_sound(),
            _ => {}
        }
    }

    fn load_sound(&mut self) {
        work(
            || (system::sound_outputs(), system::volume("")),
            |ui, (outputs, volume)| {
                match outputs {
                    Ok(o) => ui.outputs = o,
                    Err(e) => ui.message("Sound", &e),
                }
                ui.volume = volume.unwrap_or_else(|e| e);
                ui.render();
            },
        );
    }

    fn load_store(&mut self) {
        self.store.loaded = Some(Instant::now());
        self.status("Loading the Store...");
        let mut sources = vec![catalog::OFFICIAL.to_string()];
        sources.extend(self.state.sources.iter().cloned());
        work(
            move || {
                let sources: BTreeMap<_, _> = sources.into_iter().map(|s| (s.clone(), catalog::fetch_source(&s))).collect();
                let sections = [("Popular on Flathub", "popular"), ("Games", "category/game"), ("Video and music", "category/audiovideo")]
                    .map(|(title, list)| (title.to_string(), catalog::flathub_collection(list)));
                (sources, sections)
            },
            |ui, (sources, sections)| {
                ui.status("");
                ui.store.sources = sources;
                ui.store.sections.clear();
                for (title, result) in sections {
                    match result {
                        Ok(apps) => ui.store.sections.push((title, apps)),
                        Err(e) => {
                            ui.status(&e);
                            ui.store.loaded = None; // try again next time
                        }
                    }
                }
                ui.render_page(Page::Store);
                ui.load_icons();
            },
        );
    }

    fn render_page(&mut self, page: Page) {
        if self.page == page {
            self.render();
        }
    }

    fn load_icons(&mut self) {
        let store = &self.store;
        let listed = store.search.iter().map(|s| &s.1).chain(store.sources.values().flatten()).chain(store.sections.iter().map(|s| &s.1));
        let missing: Vec<App> = self
            .state
            .installed
            .iter()
            .chain(listed.flatten())
            .filter(|a| !self.icons.contains_key(&icon_key(a)))
            .cloned()
            .collect();
        std::thread::spawn(move || {
            for batch in missing.chunks(12) {
                let found: Vec<_> = batch.iter().filter_map(|a| Some((icon_key(a), catalog::icon_path(a)?))).collect();
                let _ = slint::invoke_from_event_loop(move || {
                    with(|ui| {
                        for (key, path) in found {
                            ui.icons.insert(key, Image::load_from_path(&path).unwrap_or_default());
                        }
                        ui.render();
                    })
                });
            }
        });
    }

    // ---------- messages ----------

    fn status(&self, text: &str) {
        self.window.set_status(text.into());
    }

    fn message(&mut self, title: &str, text: &str) {
        self.ask(title, text, vec![("OK".into(), Action::Close)]);
    }

    fn ask(&mut self, title: &str, text: &str, buttons: Vec<(String, Action)>) {
        self.dialog = Some(Dialog { title: title.into(), text: text.into(), buttons, selected: 0 });
        self.show_overlays();
    }

    fn prompt(&mut self, title: &str, asking: Asking) {
        self.prompt = Some(Prompt { title: title.into(), text: String::new(), asking, shift: false, row: 1, col: 0 });
        self.show_overlays();
    }

    fn save(&mut self) {
        if let Err(e) = self.state.save() {
            self.message("Problem", &e);
        }
    }

    // ---------- input ----------

    fn key(&mut self, text: &str) {
        let is = |k: Key| text == SharedString::from(k).as_str();
        let (up, down, left, right) = (is(Key::UpArrow), is(Key::DownArrow), is(Key::LeftArrow), is(Key::RightArrow));
        let step = |minus: bool, plus: bool| plus as isize - minus as isize;
        let enter = is(Key::Return);
        let back = is(Key::Escape) || is(Key::Backspace);

        if let Some(d) = &mut self.dialog {
            if enter {
                let action = d.buttons[d.selected].1.clone();
                self.dialog = None;
                self.show_overlays();
                self.act(action);
            } else if back {
                self.dialog = None;
                self.show_overlays();
            } else {
                let n = d.buttons.len() as isize;
                d.selected = (d.selected as isize + step(left || up, right || down)).clamp(0, n - 1) as usize;
                self.window.set_dialog_selected(d.selected as i32);
            }
        } else if let Some(p) = &mut self.prompt {
            if up || down || left || right {
                p.step(step(up, down), step(left, right));
            } else if is(Key::Escape) {
                self.prompt = None;
            } else if is(Key::Backspace) {
                p.text.pop();
            } else if enter {
                // A real keyboard submits with Enter; a remote starts on the letters and presses keys.
                if p.press() {
                    return self.submit();
                }
            } else if text.chars().all(|c| !c.is_control() && !('\u{e000}'..='\u{f8ff}').contains(&c)) {
                p.text.push_str(text);
                (p.row, p.col) = (KEYS.len() - 1, SPECIAL.len() - 1); // so Enter means Done after typing
            }
            self.show_overlays();
        } else if enter || text == " " {
            self.activate();
        } else if back {
            match self.page {
                Page::Home => {}
                Page::Wifi | Page::Sound | Page::Manage => self.go(Page::Settings),
                _ => self.go(Page::Home),
            }
        } else if is(Key::Menu) {
            if let Some(Action::Open(id)) = self.selected() {
                self.act(Action::Menu(id));
            }
        } else if !self.rows.is_empty() {
            let row = (self.row as isize + step(up, down)).clamp(0, self.rows.len() as isize - 1) as usize;
            if row != self.row {
                self.row = row;
                self.col = 0;
            }
            let last = self.rows[self.row].1.len() as isize - 1;
            self.col = (self.col as isize + step(left, right)).clamp(0, last) as usize;
            self.show_position();
        }
    }

    fn selected(&self) -> Option<Action> {
        Some(self.rows.get(self.row)?.1.get(self.col)?.action.clone())
    }

    fn activate(&mut self) {
        if let Some(action) = self.selected() {
            self.act(action);
        }
    }

    fn submit(&mut self) {
        let Some(p) = self.prompt.take() else { return };
        self.show_overlays();
        let text = p.text.trim().to_string();
        if text.is_empty() {
            return;
        }
        match p.asking {
            Asking::Search => {
                self.status("Searching...");
                work(
                    move || (catalog::flathub_search(&text), text),
                    |ui, (result, query)| {
                        ui.status("");
                        match result {
                            Ok(apps) if apps.is_empty() => ui.message("Search", &format!("Nothing found for \"{query}\".")),
                            Ok(apps) => {
                                ui.store.search = Some((query, apps));
                                (ui.row, ui.col) = (1, 0);
                                ui.render_page(Page::Store);
                                ui.load_icons();
                            }
                            Err(e) => ui.message("Search", &e),
                        }
                    },
                );
            }
            Asking::Source => match catalog::parse_source(&text) {
                Err(e) => self.message("Add apps from GitHub", &e),
                Ok(source) => {
                    self.status(&format!("Looking at {source}..."));
                    work(
                        move || (catalog::fetch_source(&source), source),
                        |ui, (result, source)| {
                            ui.status("");
                            match result {
                                Err(e) => ui.message("Add apps from GitHub", &e),
                                Ok(apps) => {
                                    let n = apps.len();
                                    ui.store.sources.insert(source.clone(), Ok(apps));
                                    if source != catalog::OFFICIAL && !ui.state.sources.contains(&source) {
                                        ui.state.sources.push(source.clone());
                                        ui.save();
                                    }
                                    ui.render_page(Page::Store);
                                    ui.load_icons();
                                    ui.message(
                                        &format!("Added {source}"),
                                        &format!("Apps now in the Store: {n}. Terra does not check them, so only install what you trust."),
                                    );
                                }
                            }
                        },
                    );
                }
            },
            Asking::WifiPassword(ssid) => self.connect(ssid, text),
        }
    }

    fn connect(&mut self, ssid: String, password: String) {
        self.status(&format!("Connecting to {ssid}..."));
        work(
            move || system::wifi_connect(&ssid, &password),
            |ui, r| {
                ui.status("");
                match r {
                    Ok(()) => ui.go(Page::Wifi),
                    Err(e) => ui.message("Could not connect", &e),
                }
            },
        );
    }

    /// Starts a full-screen program and comes back when it ends.
    fn start(&mut self, name: String, job: impl FnOnce() -> Res<()> + Send + 'static) {
        if self.busy {
            return self.status("Something is still running. Press Home to close it.");
        }
        self.busy = true;
        self.status(&format!("Opening {name}..."));
        work(job, move |ui, r| {
            ui.busy = false;
            ui.status("");
            if let Err(e) = r {
                ui.message(&name, &e);
            }
        });
    }

    fn act(&mut self, action: Action) {
        match action {
            Action::Close => {}
            Action::Go(page) => self.go(page),
            Action::Open(id) => {
                if let Some(app) = self.state.get(&id).cloned() {
                    self.start(app.name.clone(), move || launch::run_app(&app));
                }
            }
            Action::Terminal => self.start("Terminal".into(), || launch::run_tool("terminal", &["foot", "--fullscreen", "--font=monospace:size=16"])),
            Action::InstallOs => self.start("the installer".into(), || launch::run_tool("installer", &["/usr/lib/terra/installer"])),
            Action::Menu(id) => {
                let Some(app) = self.state.get(&id).cloned() else { return };
                let mut buttons = vec![("Open".to_string(), Action::Open(id.clone()))];
                if app.kind == Kind::Web {
                    let label = if app.adblock { "Turn ad blocking off" } else { "Turn ad blocking on" };
                    buttons.push((label.into(), Action::ToggleAds(id.clone())));
                }
                buttons.push(("Remove".into(), Action::Uninstall(id)));
                let text = format!("From {}. Removing it also deletes its sign-ins and data.", app.source);
                self.ask(&app.name, &text, buttons);
            }
            Action::ToggleAds(id) => {
                if let Some(app) = self.state.installed.iter_mut().find(|a| a.id == id) {
                    app.adblock = !app.adblock;
                    let text = format!("{}: ad blocking is {}.", app.name, if app.adblock { "on" } else { "off" });
                    self.save();
                    self.status(&text);
                }
            }
            Action::Uninstall(id) => {
                let Some(app) = self.state.get(&id).cloned() else { return };
                self.status(&format!("Removing {}...", app.name));
                work(move || catalog::uninstall(&app), move |ui, r| {
                    ui.status("");
                    if let Err(e) = r {
                        return ui.message("Could not remove it", &e);
                    }
                    ui.reload_state();
                    ui.state.installed.retain(|a| a.id != id);
                    ui.save();
                    ui.render();
                });
            }
            Action::Offer(app) => {
                if self.state.get(&app.id).is_some_and(|a| a.source == app.source) {
                    return self.act(Action::Menu(app.id));
                }
                if let Err(e) = self.state.can_install(&app) {
                    return self.message(&app.name, &e);
                }
                self.status(&format!("Checking {}...", app.name));
                work(move || catalog::prepare(&app), |ui, r| {
                    ui.status("");
                    match r {
                        Err(e) => ui.message("Could not get this app", &e),
                        Ok(p) => ui.confirm_install(p),
                    }
                });
            }
            Action::Install(p) => {
                self.status(&format!("Installing {}... The first app can take a while. You can keep using your TV.", p.app.name));
                work(move || catalog::install(&p).map(|_| p.app), |ui, r| {
                    ui.status("");
                    match r {
                        Err(e) => ui.message("Could not install", &e),
                        Ok(app) => {
                            let text = format!("{} is on your home screen.", app.name);
                            ui.reload_state();
                            ui.state.put(app);
                            ui.save();
                            ui.render();
                            ui.status(&text);
                            ui.load_icons();
                        }
                    }
                });
            }
            Action::Search => self.prompt("Search Flathub", Asking::Search),
            Action::AddSource => self.prompt("GitHub repo or org, for example terra-tv-os/apps", Asking::Source),
            Action::RemoveSource(source) => {
                self.state.sources.retain(|s| *s != source);
                self.store.sources.remove(&source);
                self.save();
                self.render();
                self.status(&format!("Removed {source}. Apps you installed from it stay."));
            }
            Action::Refresh => self.load_store(),
            Action::Wifi(ssid, secured) => {
                if secured {
                    self.prompt(&format!("Password for {ssid}"), Asking::WifiPassword(ssid));
                } else {
                    self.connect(ssid, String::new());
                }
            }
            Action::Output(card, profile) => {
                if let Err(e) = system::set_output(&card, &profile) {
                    self.message("Sound", &e);
                }
                self.load_sound();
            }
            Action::Volume(change) => {
                self.volume = system::volume(change).unwrap_or_else(|e| e);
                self.render();
            }
            Action::Update => {
                self.status("Updating in the background. You can keep using your TV.");
                work(
                    || {
                        let mut log = catalog::update_all();
                        // Waits until the system part has finished.
                        if let Err(e) = system::run("systemctl", &["start", "terra-update.service"]) {
                            log.push(e);
                        }
                        log.push(format!("System: {}", update_status()));
                        log
                    },
                    |ui, log| {
                        ui.status("");
                        ui.reload_state();
                        ui.message("Update", &log.join("\n"));
                        ui.render();
                    },
                );
            }
            Action::Firewall => {
                let text = if system::firewall_on() {
                    "On. Nothing on your network or the internet can connect to this computer; apps can still go online.\n\nTo change the rules, open the Terminal and use: sudo ufw"
                } else {
                    "Off. Turn it on from the Terminal with: sudo ufw enable"
                };
                self.message("Firewall", text);
            }
            Action::About => self.message(
                "Terra TV OS",
                concat!(
                    "Version ",
                    env!("CARGO_PKG_VERSION"),
                    "\nFree software under the GNU GPL v3, built on Debian, Firefox, uBlock Origin, Flatpak and Slint.",
                    "\n\nApp names and logos belong to their owners. Terra is not connected with them.",
                    "\n\ngithub.com/terra-tv-os"
                ),
            ),
            Action::Desktop => {
                let r = std::fs::write(launch::runtime_dir().join("terra-desktop"), "")
                    .map_err(|e| e.to_string())
                    .and_then(|_| system::run("labwc", &["--exit"]));
                if let Err(e) = r {
                    self.message("Desktop", &e);
                }
            }
            Action::System(verb) => {
                if let Err(e) = system::run("systemctl", &[verb]) {
                    self.message("Power", &e);
                }
            }
        }
    }

    /// The background updater writes the same file, so read it again before changing it.
    fn reload_state(&mut self) {
        self.state = State::load();
    }

    fn confirm_install(&mut self, p: Prepared) {
        let app = &p.app;
        let mut text = if app.summary.is_empty() { String::new() } else { format!("{}\n\n", app.summary) };
        text += &match (app.kind, app.source.as_str()) {
            (Kind::Web, _) => format!("A website: {}\nOffered by github.com/{}", app.url, app.source),
            (_, catalog::FLATHUB) => "From Flathub.".into(),
            _ => format!("Made by github.com/{}. Version {}", app.source, app.version),
        };
        if app.source != catalog::FLATHUB && app.source != catalog::OFFICIAL {
            text += "\nTerra has not checked this app.";
        }
        if !app.permissions.is_empty() {
            let shown: Vec<_> = app.permissions.iter().take(8).map(|p| format!("  {p}")).collect();
            text += &format!("\n\nIt can use:\n{}", shown.join("\n"));
            if app.permissions.len() > 8 {
                text += &format!("\n  and {} more", app.permissions.len() - 8);
            }
        }
        if app.kind != Kind::Web && app.permissions.is_empty() {
            text += "\n\nIt asks for no special access.";
        }
        let title = format!("Install {}?", app.name);
        self.ask(&title, &text, vec![("Install".into(), Action::Install(Box::new(p))), ("Cancel".into(), Action::Close)]);
    }
}

fn icon_key(app: &App) -> String {
    if app.icon.is_empty() { app.id.clone() } else { app.icon.clone() }
}

fn chunk(title: &str, items: Vec<Item>) -> Vec<(String, Vec<Item>)> {
    let mut rows: Vec<(String, Vec<Item>)> = Vec::new();
    for i in items {
        match rows.last_mut() {
            Some(row) if row.1.len() < 5 => row.1.push(i),
            _ => rows.push((if rows.is_empty() { title.into() } else { String::new() }, vec![i])),
        }
    }
    rows
}

fn tick() {
    with(|ui| {
        ui.window.set_clock(chrono::Local::now().format("%H:%M").to_string().into());
        if std::path::Path::new("/run/terra/restart").exists() {
            ui.status("An update is ready. Restart from Power to finish it.");
        }
    });
    work(system::network, |ui, name| ui.window.set_network(name.unwrap_or_else(|| "Offline".into()).into()));
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    match std::env::args().nth(1).as_deref() {
        Some("--home") => return Ok(launch::go_home()),
        Some("--update-apps") => {
            catalog::update_all().iter().for_each(|line| println!("{line}"));
            return Ok(());
        }
        Some(other) => return Err(format!("unknown option {other}").into()),
        None => {}
    }

    slint::BackendSelector::new().backend_name("winit".into()).renderer_name("software".into()).select()?;
    let window = AppWindow::new()?;
    window.window().set_fullscreen(cfg!(target_os = "linux"));
    window.on_key(|text| with(|ui| ui.key(&text)));
    window.on_tile_clicked(|row, col| {
        with(|ui| {
            (ui.row, ui.col) = (row as usize, col as usize);
            ui.show_position();
            ui.activate();
        })
    });
    window.on_dialog_clicked(|i| {
        with(|ui| {
            if let Some(d) = &mut ui.dialog {
                d.selected = i as usize;
                ui.key(&SharedString::from(Key::Return));
            }
        })
    });
    window.on_key_clicked(|row, col| {
        with(|ui| {
            if let Some(p) = &mut ui.prompt {
                (p.row, p.col) = (row as usize, col as usize);
                ui.key(&SharedString::from(Key::Return));
            }
        })
    });

    let mut ui = Ui {
        window: window.clone_strong(),
        state: State::load(),
        page: Page::Home,
        rows: vec![],
        row: 0,
        col: 0,
        dialog: None,
        prompt: None,
        store: Store::default(),
        wifi: vec![],
        outputs: vec![],
        volume: String::new(),
        icons: HashMap::new(),
        busy: false,
    };
    ui.go(Page::Home);
    ui.load_icons();
    UI.set(Some(ui));

    tick();
    let clock = slint::Timer::default();
    clock.start(slint::TimerMode::Repeated, Duration::from_secs(20), tick);
    // Still alive after 20 seconds: tell the updater that this version works.
    slint::Timer::single_shot(Duration::from_secs(20), || {
        let _ = std::fs::write("/run/terra/ready", "");
    });

    window.run()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn on_screen_keyboard() {
        let mut p = Prompt { title: "".into(), text: "".into(), asking: Asking::Search, shift: false, row: 1, col: 0 };
        assert!(!p.press());
        p.shift = true;
        p.step(0, -1);
        p.press();
        assert_eq!(p.text, "qP");
        for _ in 0..20 {
            p.step(1, 1); // must never leave the grid
            assert!(!p.keys()[p.row][p.col].is_empty());
        }
        (p.row, p.col) = (5, 3);
        assert!(p.press());
    }

    #[test]
    fn colors() {
        assert_eq!(parse_color("#ffffff"), Color::from_rgb_u8(255, 255, 255));
        assert_eq!(parse_color("nope"), parse_color("#2f3b52"));
        assert!(is_light(parse_color("#ffff00")) && !is_light(parse_color("#c4001a")));
    }
}
