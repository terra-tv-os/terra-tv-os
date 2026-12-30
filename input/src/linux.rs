use evdev::{uinput::VirtualDevice, AbsoluteAxisCode as Abs, AttributeSet, Device, EventSummary, InputEvent, KeyCode as Key, KeyEvent, RelativeAxisCode as Rel, RelativeAxisEvent};
use std::collections::HashSet;
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// The interface creates this file while an app reads the gamepad itself.
const RAW: &str = "/run/terra/raw-gamepad";

fn key_for(button: Key, pointing: bool) -> Option<Key> {
    Some(match button {
        // After moving the pointer, A clicks; after using the D-pad, A is Enter.
        Key::BTN_SOUTH if pointing => Key::BTN_LEFT,
        Key::BTN_SOUTH => Key::KEY_ENTER,
        Key::BTN_EAST => Key::KEY_ESC,
        Key::BTN_WEST => Key::KEY_COMPOSE, // the Menu key
        Key::BTN_NORTH => Key::KEY_KEYBOARD,
        Key::BTN_START => Key::KEY_PLAYPAUSE,
        Key::BTN_MODE | Key::BTN_SELECT => Key::KEY_HOMEPAGE,
        Key::BTN_TL => Key::KEY_VOLUMEDOWN,
        Key::BTN_TR => Key::KEY_VOLUMEUP,
        Key::BTN_DPAD_UP => Key::KEY_UP,
        Key::BTN_DPAD_DOWN => Key::KEY_DOWN,
        Key::BTN_DPAD_LEFT => Key::KEY_LEFT,
        Key::BTN_DPAD_RIGHT => Key::KEY_RIGHT,
        _ => return None,
    })
}

const OUTPUT_KEYS: [Key; 14] = [
    Key::BTN_LEFT, Key::KEY_ENTER, Key::KEY_ESC, Key::KEY_COMPOSE, Key::KEY_KEYBOARD, Key::KEY_PLAYPAUSE, Key::KEY_HOMEPAGE,
    Key::KEY_VOLUMEDOWN, Key::KEY_VOLUMEUP, Key::KEY_UP, Key::KEY_DOWN, Key::KEY_LEFT, Key::KEY_RIGHT, Key::BTN_RIGHT,
];

/// Stick position as -1.0..1.0, with the middle 20% ignored because old sticks drift.
fn stick(value: i32, min: i32, max: i32) -> f32 {
    if max <= min {
        return 0.0;
    }
    let v = (value - min) as f32 / (max - min) as f32 * 2.0 - 1.0;
    if v.abs() < 0.2 { 0.0 } else { (v.abs() - 0.2) / 0.8 * v.signum() }
}

fn wait(fd: i32, timeout_ms: i32) -> bool {
    let mut p = libc::pollfd { fd, events: libc::POLLIN, revents: 0 };
    // SAFETY: p is one valid pollfd that outlives the call.
    unsafe { libc::poll(&mut p, 1, timeout_ms) != 0 }
}

fn serve(mut pad: Device, out: &Mutex<VirtualDevice>) -> std::io::Result<()> {
    let ranges: Vec<(Abs, i32, i32)> = pad.get_absinfo()?.map(|(a, i)| (a, i.minimum(), i.maximum())).collect();
    let mut held: Vec<(Key, Key)> = Vec::new(); // (gamepad button, key we pressed for it)
    let mut axes = [0f32; 4]; // pointer x, y, scroll x, y
    let mut rest = [0f32; 4];
    let mut pointing = false;
    let send = |events: &[InputEvent]| out.lock().unwrap().emit(events);
    loop {
        let moving = axes.iter().any(|a| *a != 0.0);
        let raw = Path::new(RAW).exists();
        if wait(pad.as_raw_fd(), if moving { 12 } else { -1 }) {
            for event in pad.fetch_events()?.collect::<Vec<_>>() {
                let mut press = |button: Key, down: bool, pointing: bool| {
                    if !down {
                        // Release exactly what was pressed, even if the mode changed meanwhile.
                        if let Some(i) = held.iter().position(|h| h.0 == button) {
                            return send(&[*KeyEvent::new(held.swap_remove(i).1, 0)]);
                        }
                    } else if !raw || button == Key::BTN_MODE {
                        if let Some(key) = key_for(button, pointing) {
                            held.push((button, key));
                            return send(&[*KeyEvent::new(key, 1)]);
                        }
                    }
                    Ok(())
                };
                match event.destructure() {
                    EventSummary::Key(_, button, value @ (0 | 1)) => {
                        if (Key::BTN_DPAD_UP.0..=Key::BTN_DPAD_RIGHT.0).contains(&button.0) {
                            pointing = false;
                        }
                        press(button, value == 1, pointing)?;
                    }
                    EventSummary::AbsoluteAxis(_, axis @ (Abs::ABS_HAT0X | Abs::ABS_HAT0Y), value) => {
                        pointing = false;
                        let (minus, plus) = if axis == Abs::ABS_HAT0X {
                            (Key::BTN_DPAD_LEFT, Key::BTN_DPAD_RIGHT)
                        } else {
                            (Key::BTN_DPAD_UP, Key::BTN_DPAD_DOWN)
                        };
                        for (button, down) in [(minus, value < 0), (plus, value > 0)] {
                            press(button, down, false)?;
                        }
                    }
                    EventSummary::AbsoluteAxis(_, axis, value) => {
                        let slot = [Abs::ABS_X, Abs::ABS_Y, Abs::ABS_RX, Abs::ABS_RY].iter().position(|a| *a == axis);
                        if let (Some(slot), Some((_, min, max))) = (slot, ranges.iter().find(|r| r.0 == axis)) {
                            axes[slot] = stick(value, *min, *max);
                            pointing |= slot < 2 && axes[slot] != 0.0;
                        }
                    }
                    _ => {}
                }
            }
        }
        if raw || !moving {
            continue;
        }
        // Squared for fine control near the middle.
        for (i, (code, speed)) in [(Rel::REL_X, 16.0), (Rel::REL_Y, 16.0), (Rel::REL_HWHEEL, 0.25), (Rel::REL_WHEEL, -0.25)].into_iter().enumerate() {
            rest[i] += axes[i] * axes[i].abs() * speed;
            let whole = rest[i].trunc();
            if whole != 0.0 {
                rest[i] -= whole;
                send(&[*RelativeAxisEvent::new(code, whole as i32)])?;
            }
        }
    }
}

pub fn main() -> std::io::Result<()> {
    let keys: AttributeSet<Key> = OUTPUT_KEYS.into_iter().collect();
    let axes: AttributeSet<Rel> = [Rel::REL_X, Rel::REL_Y, Rel::REL_WHEEL, Rel::REL_HWHEEL].into_iter().collect();
    let out = VirtualDevice::builder()?.name("Terra remote").with_keys(&keys)?.with_relative_axes(&axes)?.build()?;
    let out = Arc::new(Mutex::new(out));
    let open: Arc<Mutex<HashSet<PathBuf>>> = Default::default();
    loop {
        for (path, pad) in evdev::enumerate() {
            if !pad.supported_keys().is_some_and(|k| k.contains(Key::BTN_SOUTH)) || !open.lock().unwrap().insert(path.clone()) {
                continue;
            }
            println!("gamepad: {}", pad.name().unwrap_or("unknown"));
            let (out, open) = (out.clone(), open.clone());
            std::thread::spawn(move || {
                if let Err(e) = serve(pad, &out) {
                    println!("gamepad gone: {e}");
                }
                open.lock().unwrap().remove(&path);
            });
        }
        std::thread::sleep(Duration::from_secs(3));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mapping() {
        assert_eq!(key_for(Key::BTN_SOUTH, false), Some(Key::KEY_ENTER));
        assert_eq!(key_for(Key::BTN_SOUTH, true), Some(Key::BTN_LEFT));
        assert_eq!(key_for(Key::BTN_THUMBL, false), None);
        assert_eq!((stick(0, -100, 100), stick(100, -100, 100), stick(-100, -100, 100)), (0.0, 1.0, -1.0));
        assert_eq!((stick(140, 0, 255), stick(5, 0, 0)), (0.0, 0.0));
        // Every key we can produce must be declared, or the kernel silently drops it.
        for code in 0x120..0x230 {
            for pointing in [false, true] {
                assert!(key_for(Key(code), pointing).is_none_or(|k| OUTPUT_KEYS.contains(&k)));
            }
        }
    }
}
