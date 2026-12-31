mod catalog;
mod launch;
mod look;
mod system;

use catalog::{App, Kind, Prepared, Res, State};
use look::{Look, Pixels, CHOICES};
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
    Personalize,
    Power,
}

#[derive(Clone)]
enum Action {
    Close,
    Go(Page),
    Open(String),
    Menu(String),
    ToggleAds(String),
    Favourite(String),
    Shift(String, isize),
    Uninstall(String),
    Controls,
    Choose(&'static str, String),
    ResetLook,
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

/// Line drawings for Terra's own tiles.
const GLYPHS: &[(&str, &str)] = &[
    ("Install Terra", "M12 3v12M7 10l5 5 5-5M4 20h16"),
    ("Store", "M5 8h14l1 13H4zM8.5 8V6.5a3.5 3.5 0 0 1 7 0V8"),
    ("Settings", "M4 7h9M17 7h3M4 17h3M11 17h9M15 4.5v5M9 14.5v5"),
    ("Controls", "M7 7h10a5 5 0 0 1 0 10H7A5 5 0 0 1 7 7M7 10v4M5 12h4M16 11v.1M18 13v.1"),
    ("Personalize", "M4 20l4-1L19 8l-3-3L5 16zM14 7l3 3"),
    ("Power", "M12 3v9M6.5 7a8 8 0 1 0 11 0"),
    ("Wi-Fi", "M3 9.5a13 13 0 0 1 18 0M6.5 13a8 8 0 0 1 11 0M10 16.5a3 3 0 0 1 4 0M12 20v.1"),
    ("Sound", "M4 9v6h4l5 4V5L8 9zM16.5 9a4 4 0 0 1 0 6M19 6.5a8 8 0 0 1 0 11"),
    ("Manage apps", "M4 4h6v6H4zM14 4h6v6h-6zM4 14h6v6H4zM14 14h6v6h-6z"),
    ("Update now", "M20 12a8 8 0 1 1-2.5-5.8M20 3v4h-4"),
    ("Firewall", "M12 3l8 3v6c0 5-3.5 8-8 9-4.5-1-8-4-8-9V6zM8.5 12l2.5 2.5 4.5-5"),
    ("Desktop", "M3 5h18v11H3zM9 20h6M12 16v4"),
    ("Terminal", "M4 5l6 7-6 7M12 19h8"),
    ("About", "M12 3a9 9 0 1 0 .1 0M12 11v6M12 7.5v.1"),
    ("Search", "M10.5 4a6.5 6.5 0 1 0 .1 0M15.5 15.5L21 21"),
    ("+", "M12 4v16M4 12h16"),
    ("Scan again", "M20 12a8 8 0 1 1-2.5-5.8M20 3v4h-4"),
    ("Refresh", "M20 12a8 8 0 1 1-2.5-5.8M20 3v4h-4"),
    ("Turn off", "M12 3v9M6.5 7a8 8 0 1 0 11 0"),
    ("Restart", "M20 12a8 8 0 1 1-2.5-5.8M20 3v4h-4"),
    ("Sleep", "M20 14A8.5 8.5 0 1 1 10 4a7 7 0 0 0 10 10z"),
];

fn glyph(title: &str) -> Option<Image> {
    let path = GLYPHS.iter().find(|g| g.0 == title)?.1;
    let svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path fill="none" stroke="#fff" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" d="{path}"/></svg>"##
    );
    Image::load_from_svg_data(svg.as_bytes()).ok()
}

/// Action, keyboard, TV remote, gamepad. docs/using.md shows the same table.
const CONTROLS: [[&str; 4]; 9] = [
    ["Move around", "Arrow keys", "Arrows", "D-pad"],
    ["Choose", "Enter", "OK", "A"],
    ["Go back", "Esc", "Back", "B"],
    ["Close the app, go Home", "Windows key or F12", "Home", "Guide or Select"],
    ["App options", "O or Menu key", "Menu", "X"],
    ["Mouse pointer", "Mouse or touchpad", "Air mouse", "Left stick, A clicks"],
    ["Scroll", "Mouse wheel", "", "Right stick"],
    ["Keyboard on screen, in apps", "Windows key + K", "", "Y"],
    ["Volume", "Volume keys", "Volume", "L and R"],
];
const HOME_LINE: i32 = 3;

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
    /// What is being installed, shown whenever there is nothing newer to say.
    installing: Vec<String>,
    look: Look,
    /// Wallpaper and window size that were last sent to the painter.
    painted: (String, u32, u32),
    controls: bool,
    saver: bool,
    last_input: Instant,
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

fn greeting(hour: u32) -> &'static str {
    match hour {
        5..=11 => "Good morning",
        12..=17 => "Good afternoon",
        _ => "Good evening",
    }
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
                    item("Personalize", "Wallpaper, glass, colours", Action::Go(Page::Personalize)),
                    item("Controls", "Which button does what", Action::Controls),
                    item("Power", "", Action::Go(Page::Power)),
                ];
                if system::is_live() {
                    menu.insert(0, item("Install Terra", "Put it on this computer", Action::InstallOs));
                }
                let mut rows = vec![("Terra".to_string(), menu)];
                let favourites = self.state.installed.iter().filter(|a| self.look.favourites.contains(&a.id));
                rows.push(("Favourites".into(), favourites.map(|a| app_item(a, Action::Open(a.id.clone()))).collect()));
                for app in &self.state.installed {
                    let card = app_item(app, Action::Open(app.id.clone()));
                    match rows.iter_mut().skip(2).find(|r| r.0 == app.category) {
                        Some(row) => row.1.push(card),
                        None => rows.push((app.category.clone(), vec![card])),
                    }
                }
                let hour = chrono::Timelike::hour(&chrono::Local::now());
                (if self.look.get("heading") == "name" { "Terra" } else { greeting(hour) }, rows)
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
                                item("Personalize", "Wallpaper, glass, colours", Action::Go(Page::Personalize)),
                                item("Controls", "Which button does what", Action::Controls),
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
                let note = if cards.is_empty() { "No networks found" } else { "" };
                cards.push(item("Scan again", note, Action::Go(Page::Wifi)));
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
            Page::Personalize => {
                let mut rows: Vec<(String, Vec<Item>)> = Vec::new();
                for c in CHOICES {
                    let used = self.look.get(c.key);
                    let option = |value: &str, name: &str, color: &str| Item {
                        color: color.into(),
                        ..item(name, if used == value { "In use" } else { "" }, Action::Choose(c.key, value.into()))
                    };
                    let mut cards: Vec<Item> = c.values.iter().map(|(value, name, color)| option(value, name, color)).collect();
                    if c.key == "wallpaper" {
                        for p in look::pictures() {
                            let name = p.file_stem().unwrap_or_default().to_string_lossy();
                            cards.push(option(&p.to_string_lossy(), &name, "#20242c"));
                        }
                    }
                    rows.push((c.title.into(), cards));
                }
                rows[0].0 += " (JPG and PNG files in your Pictures folder show up here too)";
                rows.push(("Start over".into(), vec![item("Reset", "Back to how Terra came", Action::ResetLook)]));
                ("Personalize", rows)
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
                        let icon = match &i.app {
                            Some(a) => self.icons.get(&icon_key(a)).cloned(),
                            None => glyph(&i.title),
                        };
                        let picture = match &i.action {
                            Action::Choose("wallpaper", name) => look::paint_scene(name, 224, 140).map(Image::from_rgb8),
                            _ => None,
                        };
                        Card {
                            title: (&i.title).into(),
                            subtitle: (&i.subtitle).into(),
                            color,
                            dark_text: is_light(color),
                            icon: icon.unwrap_or_default(),
                            picture: picture.unwrap_or_default(),
                        }
                    })
                    .collect(),
            ),
        });
        self.window.set_rows(model(rows.collect()));
        self.window.set_heading(heading.into());
        self.show_position();
    }

    /// Hands the owner's choices to the interface.
    fn apply_look(&mut self) {
        let theme = self.window.global::<Theme>();
        let accent = parse_color(self.look.get("accent"));
        theme.set_accent(accent);
        theme.set_accent_ink(if is_light(accent) { Color::from_rgb_u8(0, 0, 0) } else { Color::from_rgb_u8(255, 255, 255) });
        theme.set_style(self.look.get("style").into());
        theme.set_size(self.look.number("size"));
        theme.set_corner(self.look.number("corner"));
        theme.set_motion(self.look.number("motion") as i64);
        self.window.set_clock(chrono::Local::now().format(self.look.get("clock")).to_string().into());
        self.paint();
    }

    fn paint(&mut self) {
        let size = self.window.window().size();
        let job = (self.look.get("wallpaper").to_string(), size.width, size.height);
        if job == self.painted || size.width == 0 || size.height == 0 {
            return;
        }
        self.painted = job.clone();
        work(
            move || (look::paint(&job.0, job.1, job.2), job),
            |ui, ((wallpaper, frost), job): ((Pixels, Pixels), _)| {
                // Another one may have been chosen while this was being painted.
                if ui.painted == job {
                    let theme = ui.window.global::<Theme>();
                    theme.set_wallpaper(Image::from_rgb8(wallpaper));
                    theme.set_frost(Image::from_rgb8(frost));
                    if !ui.look.seen_controls {
                        ui.show_controls(true);
                    }
                }
            },
        );
    }

    /// Keeps a blurred copy of the page, to show behind the box that is about to open.
    fn freeze(&self) {
        let w = &self.window;
        if w.get_dialog_open() || w.get_prompt_open() || w.get_controls_open() || self.look.get("style") == "solid" {
            return;
        }
        if let Ok(shot) = w.window().take_snapshot() {
            let mut page = Pixels::new(shot.width(), shot.height());
            for (to, p) in page.make_mut_slice().iter_mut().zip(shot.as_slice()) {
                *to = slint::Rgb8Pixel { r: p.r, g: p.g, b: p.b };
            }
            w.set_frozen(Image::from_rgb8(look::frost(&page, 1.0)));
        }
    }

    fn show_controls(&mut self, open: bool) {
        if open {
            self.freeze();
        } else if !self.look.seen_controls {
            self.look.seen_controls = true;
            self.save_look();
        }
        self.controls = open;
        self.window.set_controls_lit(-1);
        self.window.set_controls_open(open);
    }

    fn save_look(&mut self) {
        if let Err(e) = self.look.save() {
            self.message("Problem", &e);
        }
    }

    /// The Home button, pressed while no app is open.
    fn home(&mut self) {
        self.last_input = Instant::now();
        if self.saver {
            self.key("");
        } else if self.controls {
            self.window.set_controls_lit(HOME_LINE);
        } else {
            self.dialog = None;
            self.prompt = None;
            self.show_overlays();
            self.go(Page::Home);
        }
    }

    fn show_position(&self) {
        self.window.set_sel_row(self.row as i32);
        self.window.set_sel_col(self.col as i32);
    }

    fn show_overlays(&self) {
        if self.dialog.is_some() || self.prompt.is_some() {
            self.freeze();
        }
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
        self.window.set_status(match self.installing.last() {
            Some(name) if text.is_empty() => {
                format!("Installing {name}... The first app can take a while. You can keep using your TV.").into()
            }
            _ => text.into(),
        });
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
        let back = is(Key::Escape) || is(Key::Backspace) || is(Key::Back);
        let menu = is(Key::Menu) || text.eq_ignore_ascii_case("o");

        self.last_input = Instant::now();
        if self.saver {
            self.saver = false;
            return self.window.set_saver_open(false);
        }
        if self.controls {
            // The first Enter shows what Enter is; the second one means "Got it".
            if back || (enter && self.window.get_controls_lit() == 1) {
                self.show_controls(false);
            } else if let Some(line) = [up || down || left || right, enter, back, false, menu].iter().position(|hit| *hit) {
                self.window.set_controls_lit(line as i32);
            }
            return;
        }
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
            } else if is(Key::Escape) || is(Key::Back) {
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
        } else if is(Key::F1) {
            self.show_controls(true);
        } else if back {
            match self.page {
                Page::Home => {}
                Page::Wifi | Page::Sound | Page::Manage => self.go(Page::Settings),
                _ => self.go(Page::Home),
            }
        } else if menu {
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
            return self.status("Something is still running. Press Home (the Windows key or F12) to close it.");
        }
        self.busy = true;
        self.status(&format!("Opening {name}... To come back here, press Home on a remote, or the Windows key or F12."));
        work(job, move |ui, r| {
            ui.busy = false;
            ui.last_input = Instant::now(); // time spent in an app is not idle time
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
            Action::InstallOs => self.start("Installer".into(), || launch::run_tool("installer", &["/usr/lib/terra/installer"])),
            Action::Menu(id) => {
                let Some(app) = self.state.get(&id).cloned() else { return };
                let mut buttons = vec![("Open".to_string(), Action::Open(id.clone()))];
                if app.kind == Kind::Web {
                    let label = if app.adblock { "Turn ad blocking off" } else { "Turn ad blocking on" };
                    buttons.push((label.into(), Action::ToggleAds(id.clone())));
                }
                let favourite = if self.look.favourites.contains(&id) { "Take out of Favourites" } else { "Add to Favourites" };
                buttons.push((favourite.into(), Action::Favourite(id.clone())));
                buttons.push(("Move left".into(), Action::Shift(id.clone(), -1)));
                buttons.push(("Move right".into(), Action::Shift(id.clone(), 1)));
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
            Action::Favourite(id) => {
                let list = &mut self.look.favourites;
                match list.iter().position(|f| *f == id) {
                    Some(at) => drop(list.remove(at)),
                    None => list.push(id),
                }
                self.save_look();
                self.render();
            }
            Action::Shift(id, step) => {
                self.state.shift(&id, step);
                self.save();
                self.render();
                // Follow the app, and leave the menu open to move it further.
                let is_it = |i: &Item| matches!(&i.action, Action::Open(x) | Action::Menu(x) if *x == id);
                if let Some(col) = self.rows.get(self.row).and_then(|r| r.1.iter().position(is_it)) {
                    self.col = col;
                    self.show_position();
                }
                self.act(Action::Menu(id.clone()));
                if let Some(d) = &mut self.dialog {
                    d.selected = d.buttons.iter().position(|b| matches!(b.1, Action::Shift(_, s) if s == step)).unwrap_or(0);
                    self.window.set_dialog_selected(d.selected as i32);
                }
            }
            Action::Controls => self.show_controls(true),
            Action::Choose(key, value) => {
                self.look.set(key, value);
                self.save_look();
                self.apply_look();
                self.render();
            }
            Action::ResetLook => {
                self.look.reset();
                self.save_look();
                self.apply_look();
                self.render();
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
                let name = p.app.name.clone();
                self.installing.push(name.clone());
                self.status("");
                work(move || catalog::install(&p).map(|_| p.app), move |ui, r| {
                    ui.installing.retain(|n| *n != name);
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
            Action::Desktop if !self.installing.is_empty() => {
                self.message("Desktop", "An app is still installing, and leaving now would stop it. Try again when it is done.");
            }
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
        let now = chrono::Local::now();
        ui.window.set_clock(now.format(ui.look.get("clock")).to_string().into());
        if ui.page == Page::Home && ui.look.get("heading") == "greeting" {
            ui.window.set_heading(greeting(chrono::Timelike::hour(&now)).into());
        }
        let minutes = ui.look.number("saver");
        if !ui.busy && minutes > 0.0 && ui.last_input.elapsed().as_secs_f32() > minutes * 60.0 {
            ui.saver = true;
            // Two steps that never line up, so the clock visits the whole screen.
            let step = now.timestamp() as f32 / 20.0 % 1000.0;
            ui.window.set_saver_x((step * 0.37).fract());
            ui.window.set_saver_y((step * 0.61).fract());
            ui.window.set_saver_open(true);
        }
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
    window.on_tile_menu(|row, col| {
        with(|ui| {
            (ui.row, ui.col) = (row as usize, col as usize);
            ui.show_position();
            ui.key(&SharedString::from(Key::Menu));
        })
    });
    window.on_resized(|| with(|ui| ui.paint()));
    window.set_controls(model(
        CONTROLS
            .map(|[action, keyboard, remote, gamepad]| ControlRow {
                action: action.into(),
                keyboard: keyboard.into(),
                remote: remote.into(),
                gamepad: gamepad.into(),
            })
            .to_vec(),
    ));
    // The logo without its black square, for use on the wallpaper.
    let logo = include_str!("../../branding/logo.svg").replace(r##"<rect width="512" height="512" fill="#000"/>"##, "");
    window.global::<Theme>().set_logo(Image::load_from_svg_data(logo.as_bytes())?);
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
        installing: vec![],
        look: Look::load(),
        painted: Default::default(),
        controls: false,
        saver: false,
        last_input: Instant::now(),
    };
    ui.apply_look();
    ui.go(Page::Home);
    ui.load_icons();
    UI.set(Some(ui));

    #[cfg(unix)]
    launch::on_home(|| drop(slint::invoke_from_event_loop(|| with(Ui::home))));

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
    fn drawings() {
        for g in GLYPHS {
            assert!(glyph(g.0).is_some(), "{}", g.0);
        }
        assert!(include_str!("../../branding/logo.svg").contains(r##"<rect width="512" height="512" fill="#000"/>"##));
        assert_eq!(CONTROLS[HOME_LINE as usize][2], "Home");
    }

    #[test]
    fn colors() {
        assert_eq!(parse_color("#ffffff"), Color::from_rgb_u8(255, 255, 255));
        assert_eq!(parse_color("nope"), parse_color("#2f3b52"));
        assert!(is_light(parse_color("#ffff00")) && !is_light(parse_color("#c4001a")));
    }
}
