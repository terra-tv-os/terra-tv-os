//! How the interface looks: the owner's choices, and the pictures behind the glass.

use crate::catalog::{data_dir, write_atomic, Res};
use serde::{Deserialize, Serialize};
use slint::{Image, Rgb8Pixel, SharedPixelBuffer};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub struct Choice {
    pub key: &'static str,
    pub title: &'static str,
    /// Value, name, tile colour. The first one is the default.
    pub values: &'static [(&'static str, &'static str, &'static str)],
}

const TILE: &str = "#20242c";

pub const CHOICES: &[Choice] = &[
    Choice {
        key: "wallpaper",
        title: "Wallpaper",
        values: &[
            ("aurora", "Aurora", TILE),
            ("ocean", "Ocean", TILE),
            ("sunset", "Sunset", TILE),
            ("forest", "Forest", TILE),
            ("grape", "Grape", TILE),
            ("ember", "Ember", TILE),
            ("slate", "Slate", TILE),
            ("black", "Black", "#000000"),
        ],
    },
    Choice {
        key: "style",
        title: "Tiles",
        values: &[("glass", "Liquid glass", TILE), ("clear", "Clear glass", TILE), ("solid", "Solid, fastest", TILE)],
    },
    Choice {
        key: "accent",
        title: "Highlight colour",
        values: &[
            ("#ffffff", "White", "#ffffff"),
            ("#4da3ff", "Blue", "#4da3ff"),
            ("#38d9c0", "Teal", "#38d9c0"),
            ("#5fd068", "Green", "#5fd068"),
            ("#ffd43b", "Yellow", "#ffd43b"),
            ("#ff922b", "Orange", "#ff922b"),
            ("#ff5c6c", "Red", "#ff5c6c"),
            ("#f783ac", "Pink", "#f783ac"),
            ("#a78bfa", "Purple", "#a78bfa"),
        ],
    },
    Choice { key: "size", title: "Tile size", values: &[("1", "Normal", TILE), ("0.8", "Small", TILE), ("1.25", "Large", TILE)] },
    Choice { key: "corner", title: "Corners", values: &[("20", "Round", TILE), ("8", "Soft", TILE), ("0", "Square", TILE)] },
    Choice {
        key: "motion",
        title: "Movement",
        values: &[("200", "Smooth", TILE), ("90", "Quick", TILE), ("0", "None", TILE)],
    },
    Choice {
        key: "clock",
        title: "Clock",
        values: &[
            ("%H:%M", "24 hours", TILE),
            ("%-I:%M %p", "12 hours", TILE),
            ("%a %-d %b   %H:%M", "Date, 24 hours", TILE),
            ("%a %-d %b   %-I:%M %p", "Date, 12 hours", TILE),
        ],
    },
    Choice { key: "heading", title: "Top of Home", values: &[("greeting", "Greeting", TILE), ("name", "Terra", TILE)] },
    Choice {
        key: "saver",
        title: "Screen saver",
        values: &[("10", "After 10 minutes", TILE), ("3", "After 3 minutes", TILE), ("30", "After 30 minutes", TILE), ("0", "Off", TILE)],
    },
];

/// Kept apart from State, which the background updater also writes.
#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Look {
    chosen: BTreeMap<String, String>,
    pub favourites: Vec<String>,
    pub seen_controls: bool,
}

impl Look {
    pub fn load() -> Look {
        std::fs::read(data_dir().join("look.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    pub fn save(&self) -> Res<()> {
        let json = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(data_dir())
            .and_then(|_| write_atomic(&data_dir().join("look.json"), &json))
            .map_err(|e| format!("Could not save: {e}"))
    }

    pub fn get(&self, key: &str) -> &str {
        let values = CHOICES.iter().find(|c| c.key == key).expect("known choice").values;
        match self.chosen.get(key) {
            Some(v) if values.iter().any(|o| o.0 == v) || (key == "wallpaper" && Path::new(v).is_file()) => v,
            _ => values[0].0,
        }
    }

    pub fn number(&self, key: &str) -> f32 {
        self.get(key).parse().expect("numeric choice")
    }

    pub fn set(&mut self, key: &str, value: String) {
        self.chosen.insert(key.into(), value);
    }

    pub fn reset(&mut self) {
        self.chosen.clear();
    }
}

/// The owner's own pictures, from the Pictures folder.
pub fn pictures() -> Vec<PathBuf> {
    let folder = crate::system::run("xdg-user-dir", &["PICTURES"]).map(|s| s.trim().into());
    let folder = folder.unwrap_or_else(|_| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join("Pictures"));
    let is_picture = |p: &PathBuf| p.extension().is_some_and(|e| ["jpg", "jpeg", "png"].iter().any(|x| e.eq_ignore_ascii_case(x)));
    let mut list: Vec<PathBuf> = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|f| f.path()).filter(is_picture).collect();
    list.sort();
    list.truncate(20);
    list
}

// ---------- painting ----------

pub type Pixels = SharedPixelBuffer<Rgb8Pixel>;

fn fill(w: u32, h: u32, mut colour: impl FnMut(u32, u32) -> [f32; 3]) -> Pixels {
    let mut out = Pixels::new(w, h);
    for (i, p) in out.make_mut_slice().iter_mut().enumerate() {
        let i = i as u32;
        // A little noise hides the steps between similar dark colours.
        let noise = (i.wrapping_mul(2654435761) >> 24) as f32 / 256.0;
        let [r, g, b] = colour(i % w, i / w).map(|c| (c + noise) as u8);
        *p = Rgb8Pixel { r, g, b };
    }
    out
}

/// Background colour, then soft lights: x, y, radius (in screen heights) and colour.
type Scene = ([f32; 3], &'static [(f32, f32, f32, [f32; 3])]);

fn scene(name: &str) -> Option<Scene> {
    Some(match name {
        "aurora" => ([6., 10., 26.], &[(0.15, 0.1, 0.9, [18., 120., 110.]), (0.6, 0.0, 0.8, [40., 80., 190.]), (0.95, 0.45, 0.9, [120., 45., 165.]), (0.3, 1.0, 0.8, [20., 60., 120.])]),
        "ocean" => ([3., 14., 34.], &[(0.2, 0.0, 1.0, [10., 95., 160.]), (0.85, 0.3, 0.9, [8., 125., 145.]), (0.5, 1.1, 0.9, [20., 50., 130.])]),
        "sunset" => ([28., 10., 30.], &[(0.15, 0.9, 1.0, [175., 70., 40.]), (0.75, 1.0, 0.9, [165., 45., 80.]), (0.6, 0.0, 1.0, [70., 35., 115.])]),
        "forest" => ([5., 18., 14.], &[(0.1, 0.2, 0.9, [25., 95., 60.]), (0.8, 0.1, 0.9, [55., 100., 45.]), (0.6, 1.0, 1.0, [10., 75., 75.])]),
        "grape" => ([16., 8., 34.], &[(0.2, 0.1, 1.0, [90., 45., 165.]), (0.9, 0.4, 0.9, [150., 40., 120.]), (0.4, 1.1, 0.9, [45., 45., 145.])]),
        "ember" => ([20., 6., 6.], &[(0.85, 0.1, 1.0, [150., 45., 25.]), (0.15, 0.9, 0.9, [130., 25., 40.]), (0.4, 0.0, 0.7, [95., 55., 20.])]),
        "slate" => ([14., 16., 21.], &[(0.2, 0.0, 1.1, [55., 65., 82.]), (0.9, 0.9, 1.0, [48., 52., 70.])]),
        "black" => ([0.; 3], &[]),
        _ => return None,
    })
}

pub fn paint_scene(name: &str, w: u32, h: u32) -> Option<Pixels> {
    let (base, lights) = scene(name)?;
    let (fw, fh) = (w as f32, h as f32);
    Some(fill(w, h, |x, y| {
        let mut c = base;
        for (lx, ly, r, light) in lights {
            let (dx, dy) = ((x as f32 - lx * fw) / (fh * r), (y as f32 - ly * fh) / (fh * r));
            let near = (1.0 - dx * dx - dy * dy).max(0.0);
            for (c, l) in c.iter_mut().zip(light) {
                *c += (l - *c) * near * near;
            }
        }
        c
    }))
}

/// Averages down to w x h, cutting off what does not fit the shape.
fn shrink(src: &Pixels, w: u32, h: u32) -> Pixels {
    let (sw, sh, data) = (src.width(), src.height(), src.as_slice());
    let scale = (sw as f32 / w as f32).min(sh as f32 / h as f32);
    let (left, top) = ((sw as f32 - w as f32 * scale) / 2.0, (sh as f32 - h as f32 * scale) / 2.0);
    let span = |start: f32, i: u32, max: u32| {
        let from = ((start + i as f32 * scale) as u32).min(max - 1);
        from..((start + (i + 1) as f32 * scale) as u32).clamp(from + 1, max)
    };
    fill(w, h, |x, y| {
        let (mut sum, mut n) = ([0f32; 3], 0f32);
        for sy in span(top, y, sh) {
            for sx in span(left, x, sw) {
                let p = data[(sy * sw + sx) as usize];
                sum = [sum[0] + p.r as f32, sum[1] + p.g as f32, sum[2] + p.b as f32];
                n += 1.0;
            }
        }
        sum.map(|s| s / n)
    })
}

/// Stretches smoothly to w x h, multiplying every colour by `light`.
fn grow(src: &Pixels, w: u32, h: u32, light: f32) -> Pixels {
    let (sw, sh, data) = (src.width(), src.height(), src.as_slice());
    let at = |i: u32, from: u32, to: u32| {
        let f = ((i as f32 + 0.5) * from as f32 / to as f32 - 0.5).clamp(0.0, (from - 1) as f32);
        (f as u32, (f as u32 + 1).min(from - 1), f.fract())
    };
    fill(w, h, |x, y| {
        let ((x0, x1, fx), (y0, y1, fy)) = (at(x, sw, w), at(y, sh, h));
        let mut c = [0f32; 3];
        for (px, py, part) in [(x0, y0, (1. - fx) * (1. - fy)), (x1, y0, fx * (1. - fy)), (x0, y1, (1. - fx) * fy), (x1, y1, fx * fy)] {
            let p = data[(py * sw + px) as usize];
            c = [c[0] + p.r as f32 * part, c[1] + p.g as f32 * part, c[2] + p.b as f32 * part];
        }
        c.map(|c| (c * light).min(254.0))
    })
}

/// What a picture looks like through frosted glass.
pub fn frost(src: &Pixels, light: f32) -> Pixels {
    let (w, h) = (src.width(), src.height());
    let small = shrink(src, (w / 20).max(1), (h / 20).max(1));
    let smaller = shrink(&small, (w / 40).max(1), (h / 40).max(1));
    grow(&grow(&smaller, small.width(), small.height(), 1.0), w, h, light)
}

fn open_picture(path: &str, w: u32, h: u32) -> Option<Pixels> {
    let rgba = Image::load_from_path(Path::new(path)).ok()?.to_rgba8()?;
    let mut src = Pixels::new(rgba.width(), rgba.height());
    for (to, p) in src.make_mut_slice().iter_mut().zip(rgba.as_slice()) {
        *to = Rgb8Pixel { r: p.r, g: p.g, b: p.b };
    }
    // Dimmed, so that white text on top stays readable.
    Some(if src.width() >= w && src.height() >= h { grow(&shrink(&src, w, h), w, h, 0.65) } else {
        let scale = (src.width() as f32 / w as f32).min(src.height() as f32 / h as f32);
        let fit = shrink(&src, ((w as f32 * scale) as u32).max(1), ((h as f32 * scale) as u32).max(1));
        grow(&fit, w, h, 0.65)
    })
}

/// The wallpaper, and the same seen through glass.
pub fn paint(name: &str, w: u32, h: u32) -> (Pixels, Pixels) {
    let wallpaper = paint_scene(name, w, h).or_else(|| open_picture(name, w, h)).unwrap_or_else(|| Pixels::new(w, h));
    let glass = frost(&wallpaper, 1.35);
    (wallpaper, glass)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choices() {
        let mut look = Look::default();
        for c in CHOICES {
            assert_eq!(look.get(c.key), c.values[0].0);
            look.set(c.key, "no such value".into());
            assert_eq!(look.get(c.key), c.values[0].0, "a bad file must not break the interface");
        }
        for key in ["size", "corner", "motion", "saver"] {
            for v in CHOICES.iter().find(|c| c.key == key).unwrap().values {
                look.set(key, v.0.into());
                look.number(key);
            }
        }
        for v in CHOICES[0].values {
            assert!(scene(v.0).is_some(), "{} can be painted", v.0);
        }
    }

    #[test]
    fn painting() {
        for (w, h) in [(1, 1), (7, 300), (640, 360)] {
            let (wall, glass) = paint("ocean", w, h);
            assert_eq!((wall.width(), wall.height(), glass.width(), glass.height()), (w, h, w, h));
        }
        let flat = fill(50, 20, |_, _| [100., 0., 200.]);
        for p in grow(&shrink(&flat, 9, 30), 80, 45, 0.5).as_slice() {
            assert!((49..=52).contains(&p.r) && p.g <= 2 && (99..=102).contains(&p.b), "{p:?}");
        }
    }
}
