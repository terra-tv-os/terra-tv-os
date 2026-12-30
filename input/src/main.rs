//! Turns a gamepad into a TV remote: D-pad = arrows, left stick = mouse pointer.

#[cfg(target_os = "linux")]
mod linux;

#[cfg(target_os = "linux")]
fn main() -> std::io::Result<()> {
    linux::main()
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("terra-input only runs on Linux");
}
