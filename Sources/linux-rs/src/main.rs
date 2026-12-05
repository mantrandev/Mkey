mod engine;
mod keymap;
#[cfg(test)]
mod vni_tests;

use std::collections::{HashMap, HashSet};
use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::process::Command;
use std::os::unix::fs::MetadataExt;
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use evdev::uinput::{VirtualDevice, VirtualDeviceBuilder};
use evdev::{AttributeSet, Device, EventType, InputEvent, Key, LedType, RelativeAxisType};

use engine::{Edit, Engine};
use keymap::*;

const VIRTUAL_NAME: &str = "Mkey Virtual Keyboard";
const RESCAN: Duration = Duration::from_secs(3);
/// GNOME's default key repeat delay, used when the setting cannot be read.
const DEFAULT_REPEAT_DELAY: Duration = Duration::from_millis(500);
const RELEASE: i32 = 0;
const PRESS: i32 = 1;
#[cfg(test)]
const REPEAT: i32 = 2;

enum Message {
    Key {
        device: PathBuf,
        code: u16,
        value: i32,
    },
    Click,
    Toggle,
    Gone(PathBuf),
}

#[derive(Clone, Copy)]
enum Kind {
    Keyboard,
    Mouse,
}

fn classify(device: &Device) -> Option<Kind> {
    if device.name() == Some(VIRTUAL_NAME) {
        return None;
    }
    let keys = device.supported_keys()?;
    let pointer = device
        .supported_relative_axes()
        .is_some_and(|a| a.contains(RelativeAxisType::REL_X));
    // A node that is also a pointer is never grabbed: we only forward keys.
    if !pointer
        && [Key::KEY_A, Key::KEY_Z, Key::KEY_SPACE]
            .iter()
            .all(|&k| keys.contains(k))
    {
        Some(Kind::Keyboard)
    } else if keys.contains(Key::BTN_LEFT) {
        Some(Kind::Mouse)
    } else {
        None
    }
}

fn read_device(path: PathBuf, mut device: Device, kind: Kind, tx: Sender<Message>) {
    if let Kind::Keyboard = kind {
        // Grabbing while a key is held would leave it stuck in the compositor.
        while device
            .get_key_state()
            .is_ok_and(|s| s.iter().next().is_some())
        {
            thread::sleep(Duration::from_millis(20));
        }
        if let Err(e) = device.grab() {
            eprintln!("mkey: cannot grab {}: {e}", path.display());
            // Reported as gone so that the next rescan retries.
            let _ = tx.send(Message::Gone(path));
            return;
        }
        eprintln!(
            "mkey: grabbed {} ({})",
            path.display(),
            device.name().unwrap_or("?")
        );
    }
    loop {
        let events: Vec<InputEvent> = match device.fetch_events() {
            Ok(events) => events.collect(),
            Err(_) => break,
        };
        for event in events {
            if event.event_type() != EventType::KEY {
                continue;
            }
            let message = match kind {
                Kind::Keyboard => Message::Key {
                    device: path.clone(),
                    code: event.code(),
                    value: event.value(),
                },
                Kind::Mouse if event.code() == Key::BTN_LEFT.code() && event.value() == PRESS => {
                    Message::Click
                }
                Kind::Mouse => continue,
            };
            if tx.send(message).is_err() {
                return;
            }
        }
    }
    let _ = tx.send(Message::Gone(path));
}

/// Device nodes already looked at, by path and inode: a replugged device gets a
/// new inode even when it reuses a name.
type Seen = Arc<Mutex<HashMap<PathBuf, u64>>>;

/// Starts a reader for every new input device and returns how many it started.
///
/// Only new nodes are opened. Closing an evdev node takes around 10 ms, so
/// reopening them all stalls long enough to make applications repeat keys.
fn scan(seen: &Seen, capslock: &mut Option<bool>, tx: &Sender<Message>) -> usize {
    let Ok(entries) = std::fs::read_dir("/dev/input") else {
        return 0;
    };
    let mut started = 0;
    for entry in entries.flatten() {
        let path = entry.path();
        if !entry.file_name().to_string_lossy().starts_with("event") {
            continue;
        }
        let Ok(inode) = entry.metadata().map(|m| m.ino()) else {
            continue;
        };
        if seen.lock().unwrap().get(&path) == Some(&inode) {
            continue;
        }
        // Fails while udev has not set the permissions yet; retried next time.
        let Ok(device) = Device::open(&path) else {
            continue;
        };
        seen.lock().unwrap().insert(path.clone(), inode);
        let Some(kind) = classify(&device) else {
            continue;
        };
        if matches!(kind, Kind::Keyboard) && capslock.is_none() {
            *capslock = device
                .get_led_state()
                .ok()
                .map(|l| l.contains(LedType::LED_CAPSL));
        }
        started += 1;
        let tx = tx.clone();
        thread::spawn(move || read_device(path, device, kind, tx));
    }
    started
}

/// Where the synthetic key events go.
trait Output {
    fn send(&mut self, code: u16, value: i32) -> std::io::Result<()>;
}

impl Output for VirtualDevice {
    fn send(&mut self, code: u16, value: i32) -> std::io::Result<()> {
        self.emit(&[InputEvent::new(EventType::KEY, code, value)])
    }
}

struct Daemon<O: Output> {
    output: O,
    engine: Engine,
    enabled: bool,
    capslock: bool,
    /// Keys physically held, with the device holding them.
    held: HashMap<u16, PathBuf>,
    /// Keys currently down on the virtual keyboard.
    down: HashSet<u16>,
    /// Presses we replaced; their release must not be forwarded.
    swallowed: HashSet<u16>,
    /// The latest non-modifier press: the only key the compositor may repeat.
    last_press: Option<(u16, Instant)>,
    repeat_delay: Duration,
    /// Alt keys that the system keymap turns into Ctrl (XKB `ctrl:swap_*`):
    /// a Mac-like layout, where they act as Cmd.
    swapped_alts: Vec<u16>,
    /// Where the current mode is published for the indicator.
    status: Option<PathBuf>,
}

impl<O: Output> Daemon<O> {
    fn new(output: O, capslock: bool) -> Self {
        Daemon {
            output,
            engine: Engine::new(),
            enabled: true,
            capslock,
            held: HashMap::new(),
            down: HashSet::new(),
            swallowed: HashSet::new(),
            last_press: None,
            repeat_delay: DEFAULT_REPEAT_DELAY,
            swapped_alts: Vec::new(),
            status: None,
        }
    }

    /// Writes "vi" or "en" to the status file, if there is one.
    fn publish(&self) {
        let Some(path) = &self.status else { return };
        let mode = if self.enabled { "vi" } else { "en" };
        if let Err(e) = std::fs::write(path, mode) {
            eprintln!("mkey: cannot write {}: {e}", path.display());
        }
    }

    /// The compositor repeats a key held past its delay, typing characters the
    /// engine never saw. Forget the word when that has happened to `code`.
    fn check_compositor_repeat(&mut self, code: u16) {
        if let Some((last, at)) = self.last_press {
            if last == code && !self.swallowed.contains(&code) && at.elapsed() >= self.repeat_delay {
                self.engine.reset();
            }
        }
    }

    fn emit(&mut self, code: u16, value: i32) -> std::io::Result<()> {
        match value {
            PRESS => {
                self.down.insert(code);
            }
            RELEASE => {
                self.down.remove(&code);
            }
            _ => {}
        }
        self.output.send(code, value)
    }

    fn tap(&mut self, code: u16) -> std::io::Result<()> {
        // The user may still be holding this key (fast typing).
        if self.down.contains(&code) {
            self.emit(code, RELEASE)?;
        }
        self.emit(code, PRESS)?;
        self.emit(code, RELEASE)
    }

    fn set_shift(&mut self, wanted: bool) -> std::io::Result<()> {
        let active: Vec<u16> = [LEFTSHIFT, RIGHTSHIFT]
            .into_iter()
            .filter(|c| self.down.contains(c))
            .collect();
        if wanted && active.is_empty() {
            self.emit(LEFTSHIFT, PRESS)?;
        } else if !wanted {
            for code in active {
                self.emit(code, RELEASE)?;
            }
        }
        Ok(())
    }

    /// Puts the virtual Shift keys back in line with the physical ones.
    fn restore_shift(&mut self) -> std::io::Result<()> {
        for code in [LEFTSHIFT, RIGHTSHIFT] {
            match (self.held.contains_key(&code), self.down.contains(&code)) {
                (true, false) => self.emit(code, PRESS)?,
                (false, true) => self.emit(code, RELEASE)?,
                _ => {}
            }
        }
        Ok(())
    }

    fn apply(&mut self, edit: &Edit) -> std::io::Result<()> {
        if edit.backspaces > 0 {
            self.set_shift(false)?;
            for _ in 0..edit.backspaces {
                self.tap(BACKSPACE)?;
            }
        }
        for c in edit.text.chars() {
            let Some(s) = stroke(c, self.capslock) else {
                continue;
            };
            self.set_shift(s.shift)?;
            if s.level3 {
                self.emit(LEVEL3, PRESS)?;
            }
            self.tap(s.code)?;
            if s.level3 {
                self.emit(LEVEL3, RELEASE)?;
            }
        }
        self.restore_shift()
    }

    fn any_held(&self, codes: &[u16]) -> bool {
        codes.iter().any(|c| self.held.contains_key(c))
    }

    /// The modifiers that act as Cmd: Super, and any Alt swapped with Ctrl.
    fn cmd_keys(&self) -> Vec<u16> {
        [LEFTMETA, RIGHTMETA]
            .into_iter()
            .chain(self.swapped_alts.iter().copied())
            .collect()
    }

    /// macOS-style Cmd+Backspace / Cmd+Delete: select to the start or end of the
    /// line, then delete the selection. Cmd is physically held.
    fn delete_line(&mut self, code: u16) -> std::io::Result<()> {
        let active: Vec<u16> = self
            .cmd_keys()
            .into_iter()
            .filter(|c| self.down.contains(c))
            .collect();
        // Releasing a Meta that was pressed alone opens the GNOME overview;
        // another key in between prevents that.
        let guard = active.iter().any(|&c| c == LEFTMETA || c == RIGHTMETA)
            && !self.down.contains(&LEFTCTRL);
        if guard {
            self.emit(LEFTCTRL, PRESS)?;
        }
        for key in active {
            self.emit(key, RELEASE)?;
        }
        if guard && self.down.contains(&LEFTCTRL) {
            self.emit(LEFTCTRL, RELEASE)?;
        }
        self.emit(LEFTSHIFT, PRESS)?;
        self.tap(if code == BACKSPACE { HOME } else { END })?;
        self.emit(LEFTSHIFT, RELEASE)?;
        self.tap(code)?;
        self.restore_shift()
    }

    /// Presses again any Cmd that `delete_line` released while it stayed held.
    fn restore_cmd(&mut self) -> std::io::Result<()> {
        for key in self.cmd_keys() {
            if self.held.contains_key(&key) && !self.down.contains(&key) {
                self.emit(key, PRESS)?;
            }
        }
        Ok(())
    }

    fn toggle(&mut self) {
        self.enabled = !self.enabled;
        self.engine.reset();
        self.publish();
        eprintln!("mkey: Vietnamese {}", if self.enabled { "on" } else { "off" });
        let body = if self.enabled {
            "Tiếng Việt (VNI): bật"
        } else {
            "Tiếng Việt (VNI): tắt"
        };
        if cfg!(test) {
            return;
        }
        // Fails harmlessly when there is no session bus (e.g. run through sudo).
        if let Ok(mut child) = Command::new("notify-send")
            .args([
                "--app-name=Mkey",
                "--expire-time=1500",
                "--transient",
                "Mkey",
                body,
            ])
            .spawn()
        {
            thread::spawn(move || child.wait());
        }
    }

    fn key(&mut self, device: PathBuf, code: u16, value: i32) -> std::io::Result<()> {
        match value {
            PRESS => {
                self.held.insert(code, device);
            }
            RELEASE => {
                self.check_compositor_repeat(code);
                self.held.remove(&code);
                if self.swallowed.remove(&code) {
                    return Ok(());
                }
                return self.emit(code, RELEASE);
            }
            // The kernel's autorepeat (typically after 250 ms) is not what
            // applications see: the compositor repeats on its own timer.
            _ => {
                self.check_compositor_repeat(code);
                return Ok(());
            }
        }

        match code {
            LEFTSHIFT | RIGHTSHIFT | LEFTCTRL | RIGHTCTRL | LEFTALT | RIGHTALT | LEFTMETA
            | RIGHTMETA => return self.emit(code, value),
            CAPSLOCK => {
                self.capslock = !self.capslock;
                return self.emit(code, value);
            }
            _ => self.last_press = Some((code, Instant::now())),
        }

        let ctrl = self.any_held(&[LEFTCTRL, RIGHTCTRL]);
        let other = self.any_held(&[LEFTALT, RIGHTALT, LEFTMETA, RIGHTMETA]);
        let shift = self.any_held(&[LEFTSHIFT, RIGHTSHIFT]);

        let meta = self.any_held(&[LEFTMETA, RIGHTMETA]);
        let cmd_keys = self.cmd_keys();
        let cmd = self.any_held(&cmd_keys);
        // Any Alt or Super that is not acting as Cmd, or both kinds at once.
        let alt = [LEFTALT, RIGHTALT]
            .iter()
            .any(|c| !cmd_keys.contains(c) && self.held.contains_key(c));
        let mixed = meta && self.any_held(&self.swapped_alts);
        if cmd && !ctrl && !alt && !mixed && !shift && (code == BACKSPACE || code == DELETE) {
            self.engine.reset();
            self.swallowed.insert(code);
            return self.delete_line(code);
        }
        if cmd {
            self.restore_cmd()?;
        }

        if code == SPACE && ctrl && !other && !shift {
            self.swallowed.insert(code);
            self.toggle();
            return Ok(());
        }

        if !self.enabled || ctrl || other {
            self.engine.reset();
            return self.emit(code, value);
        }

        if code == BACKSPACE {
            self.engine.backspace();
            return self.emit(code, value);
        }

        let c = match char_of(code) {
            // Shift + digit is punctuation, hence a word break.
            Some(c) if !(shift && c.is_ascii_digit()) => c,
            _ => {
                self.engine.reset();
                return self.emit(code, value);
            }
        };

        let upper = c.is_ascii_alphabetic() && shift != self.capslock;
        let edit = self.engine.key(c, upper);
        let typed = if upper { c.to_ascii_uppercase() } else { c };
        if edit.backspaces == 0 && edit.text.chars().eq([typed]) {
            return self.emit(code, PRESS);
        }
        self.swallowed.insert(code);
        self.apply(&edit)
    }

    fn gone(&mut self, device: &PathBuf) -> std::io::Result<()> {
        let stuck: Vec<u16> = self
            .held
            .iter()
            .filter(|(_, d)| *d == device)
            .map(|(c, _)| *c)
            .collect();
        for code in stuck {
            self.held.remove(&code);
            self.swallowed.remove(&code);
            self.emit(code, RELEASE)?;
        }
        Ok(())
    }
}

fn virtual_keyboard() -> std::io::Result<VirtualDevice> {
    let mut keys = AttributeSet::<Key>::new();
    // Keyboard ranges only; button codes would make this look like a mouse.
    for code in (1..=255).chain(0x160..=0x1ff) {
        keys.insert(Key::new(code));
    }
    VirtualDeviceBuilder::new()?
        .name(VIRTUAL_NAME)
        .with_keys(&keys)?
        .build()
}

fn runtime_file(name: &str) -> Option<PathBuf> {
    std::env::var_os("XDG_RUNTIME_DIR").map(|dir| PathBuf::from(dir).join(name))
}

/// Accepts `mkey toggle` requests.
fn listen(tx: Sender<Message>) {
    let Some(path) = runtime_file("mkey.sock") else {
        return;
    };
    // Left behind by a previous run.
    let _ = std::fs::remove_file(&path);
    let listener = match UnixListener::bind(&path) {
        Ok(listener) => listener,
        Err(e) => return eprintln!("mkey: cannot listen on {}: {e}", path.display()),
    };
    thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut command = String::new();
            if stream.read_to_string(&mut command).is_ok()
                && command == "toggle"
                && tx.send(Message::Toggle).is_err()
            {
                return;
            }
        }
    });
}

fn request_toggle() -> std::io::Result<()> {
    let path = runtime_file("mkey.sock")
        .ok_or_else(|| std::io::Error::other("XDG_RUNTIME_DIR is not set"))?;
    UnixStream::connect(path)?.write_all(b"toggle")
}

/// Parses `gsettings` output such as `uint32 500`.
fn parse_delay(output: &str) -> Option<Duration> {
    let millis = output.split_whitespace().last()?.parse().ok()?;
    Some(Duration::from_millis(millis))
}

fn setting(schema: &str, key: &str) -> Option<String> {
    let output = Command::new("gsettings")
        .args(["get", schema, key])
        .output()
        .ok()?;
    Some(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn repeat_delay() -> Duration {
    setting("org.gnome.desktop.peripherals.keyboard", "delay")
        .and_then(|o| parse_delay(&o))
        .unwrap_or(DEFAULT_REPEAT_DELAY)
}

/// The Alt keys that the XKB options in `options` turn into Ctrl.
fn parse_swapped_alts(options: &str) -> Vec<u16> {
    [
        ("'ctrl:swap_lalt_lctl'", LEFTALT),
        ("'ctrl:swap_ralt_rctl'", RIGHTALT),
    ]
    .into_iter()
    .filter(|(name, _)| options.contains(name))
    .map(|(_, code)| code)
    .collect()
}

fn run() -> std::io::Result<()> {
    let output = virtual_keyboard().map_err(|e| {
        std::io::Error::new(e.kind(), format!("cannot create the uinput device: {e}"))
    })?;
    // Give the compositor time to pick up the new keyboard before we grab.
    thread::sleep(Duration::from_millis(500));

    let (tx, rx) = channel();
    let seen = Seen::default();
    let mut capslock = None;
    if scan(&seen, &mut capslock, &tx) == 0 {
        eprintln!("mkey: no readable input device; is this user in the `input` group?");
    }
    let mut daemon = Daemon::new(output, capslock.unwrap_or(false));
    daemon.repeat_delay = repeat_delay();
    daemon.swapped_alts = setting("org.gnome.desktop.input-sources", "xkb-options")
        .map(|o| parse_swapped_alts(&o))
        .unwrap_or_default();
    daemon.status = runtime_file("mkey.state");
    daemon.publish();
    listen(tx.clone());

    // Hot-plugged devices are picked up off the thread that types.
    let (scanner_seen, scanner_tx) = (seen.clone(), tx);
    thread::spawn(move || loop {
        thread::sleep(RESCAN);
        scan(&scanner_seen, &mut None, &scanner_tx);
    });

    for message in rx {
        match message {
            Message::Key {
                device,
                code,
                value,
            } => daemon.key(device, code, value)?,
            Message::Click => daemon.engine.reset(),
            Message::Toggle => daemon.toggle(),
            Message::Gone(path) => {
                daemon.gone(&path)?;
                seen.lock().unwrap().remove(&path);
            }
        }
    }
    Ok(())
}

fn main() {
    match std::env::args().nth(1).as_deref() {
        None => {
            if let Err(e) = run() {
                eprintln!("mkey: {e}");
                std::process::exit(1);
            }
        }
        Some("toggle") => {
            if let Err(e) = request_toggle() {
                eprintln!("mkey: is the daemon running? {e}");
                std::process::exit(1);
            }
        }
        Some("print-xkb") => print!("{}", keymap::xkb_symbols()),
        Some("print-rules") => print!("{}", keymap::xkb_rules()),
        Some(_) => {
            eprintln!("usage: mkey [toggle | print-xkb | print-rules]");
            std::process::exit(2);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Plays the part of the compositor and a text field.
    #[derive(Default)]
    struct Screen {
        text: String,
        down: HashSet<u16>,
        capslock: bool,
        selected_to_start: bool,
        log: Vec<(u16, i32)>,
    }

    impl Output for Screen {
        fn send(&mut self, code: u16, value: i32) -> std::io::Result<()> {
            self.log.push((code, value));
            if value == RELEASE {
                self.down.remove(&code);
                return Ok(());
            }
            // A second press of a key that is already down is dropped by the kernel.
            if value == PRESS && !self.down.insert(code) {
                return Ok(());
            }
            let shift = self.down.contains(&LEFTSHIFT) || self.down.contains(&RIGHTSHIFT);
            let level3 = self.down.contains(&LEVEL3);
            if code == HOME && shift {
                self.selected_to_start = true;
            } else if code == BACKSPACE && std::mem::take(&mut self.selected_to_start) {
                self.text.clear();
            } else if code == BACKSPACE {
                self.text.pop();
            } else if code == SPACE {
                self.text.push(' ');
            } else if let Some(c) = all_chars().find(|&c| {
                stroke(c, self.capslock)
                    .is_some_and(|s| (s.code, s.shift, s.level3) == (code, shift, level3))
            }) {
                self.text.push(c);
            }
            Ok(())
        }
    }

    fn all_chars() -> impl Iterator<Item = char> {
        (' '..='\u{1EF9}').filter(|c| c.is_alphanumeric())
    }

    fn daemon(capslock: bool) -> Daemon<Screen> {
        let screen = Screen {
            capslock,
            ..Screen::default()
        };
        Daemon::new(screen, capslock)
    }

    fn send(d: &mut Daemon<Screen>, code: u16, value: i32) {
        d.key(PathBuf::from("kbd"), code, value).unwrap();
    }

    fn code(c: char) -> u16 {
        if c == ' ' {
            SPACE
        } else {
            stroke(c, false).unwrap().code
        }
    }

    /// Types with physical Shift held around each uppercase letter.
    fn type_text(d: &mut Daemon<Screen>, input: &str) {
        for c in input.chars() {
            if c.is_ascii_uppercase() {
                send(d, LEFTSHIFT, PRESS);
            }
            send(d, code(c.to_ascii_lowercase()), PRESS);
            send(d, code(c.to_ascii_lowercase()), RELEASE);
            if c.is_ascii_uppercase() {
                send(d, LEFTSHIFT, RELEASE);
            }
        }
    }

    #[test]
    fn types_vietnamese() {
        let mut d = daemon(false);
        type_text(&mut d, "Tie6ng1 Vie6t5 D9uo72ng man11");
        assert_eq!(d.output.text, "Tiếng Việt Đường man1");
        assert!(d.output.down.is_empty());
    }

    #[test]
    fn shift_held_across_a_rewrite() {
        let mut d = daemon(false);
        send(&mut d, LEFTSHIFT, PRESS);
        type_text(&mut d, "hoa");
        send(&mut d, LEFTSHIFT, RELEASE);
        type_text(&mut d, "1n");
        assert_eq!(d.output.text, "HOÁn");
        assert!(d.output.down.is_empty());
    }

    #[test]
    fn capslock() {
        let mut d = daemon(true);
        type_text(&mut d, "toan1");
        assert_eq!(d.output.text, "TOÁN");
    }

    #[test]
    fn overlapping_keys() {
        let mut d = daemon(false);
        // "hoa1n" where `a` is still held while the tone key moves the tone.
        type_text(&mut d, "ho");
        send(&mut d, code('a'), PRESS);
        send(&mut d, code('1'), PRESS);
        send(&mut d, code('a'), RELEASE);
        send(&mut d, code('1'), RELEASE);
        type_text(&mut d, "n");
        assert_eq!(d.output.text, "hoán");
        assert!(d.output.down.is_empty());
    }

    #[test]
    fn ctrl_space_toggles() {
        let mut d = daemon(false);
        send(&mut d, LEFTCTRL, PRESS);
        send(&mut d, SPACE, PRESS);
        send(&mut d, SPACE, RELEASE);
        send(&mut d, LEFTCTRL, RELEASE);
        type_text(&mut d, "a1");
        assert_eq!(d.output.text, "a1");
    }

    /// A key held past the kernel's delay but not the compositor's.
    #[test]
    fn kernel_repeat_is_ignored() {
        let mut d = daemon(false);
        d.repeat_delay = Duration::from_secs(3600);
        for c in "tie6ng1".chars() {
            send(&mut d, code(c), PRESS);
            send(&mut d, code(c), REPEAT);
            send(&mut d, code(c), REPEAT);
            send(&mut d, code(c), RELEASE);
        }
        assert_eq!(d.output.text, "tiếng");
    }

    #[test]
    fn compositor_repeat_ends_the_word() {
        let mut d = daemon(false);
        d.repeat_delay = Duration::ZERO;
        send(&mut d, code('a'), PRESS);
        send(&mut d, code('a'), RELEASE);
        d.repeat_delay = Duration::from_secs(3600);
        type_text(&mut d, "1");
        assert_eq!(d.output.text, "a1");
    }

    /// Releasing an older key late says nothing about repeating.
    #[test]
    fn slow_release_during_rollover_keeps_the_word() {
        let mut d = daemon(false);
        d.repeat_delay = Duration::from_secs(3600);
        send(&mut d, code('m'), PRESS);
        send(&mut d, code('a'), PRESS);
        d.repeat_delay = Duration::ZERO;
        send(&mut d, code('m'), RELEASE);
        d.repeat_delay = Duration::from_secs(3600);
        send(&mut d, code('a'), RELEASE);
        type_text(&mut d, "1");
        assert_eq!(d.output.text, "má");
    }

    #[test]
    fn reads_the_repeat_delay() {
        assert_eq!(parse_delay("uint32 500\n"), Some(Duration::from_millis(500)));
        assert_eq!(parse_delay(""), None);
    }

    #[test]
    fn meta_backspace_deletes_the_line() {
        let mut d = daemon(false);
        type_text(&mut d, "tie6ng1 vie6t5");
        send(&mut d, LEFTMETA, PRESS);
        d.output.log.clear();
        send(&mut d, BACKSPACE, PRESS);
        send(&mut d, BACKSPACE, RELEASE);
        // Meta must not be seen pressed and released on its own.
        assert_eq!(
            d.output.log[..3],
            [(LEFTCTRL, PRESS), (LEFTMETA, RELEASE), (LEFTCTRL, RELEASE)]
        );
        send(&mut d, LEFTMETA, RELEASE);
        assert_eq!(d.output.text, "");
        assert!(d.output.down.is_empty());
        type_text(&mut d, "a1");
        assert_eq!(d.output.text, "á");
    }

    #[test]
    fn meta_shortcuts_still_work_after_deleting_a_line() {
        let mut d = daemon(false);
        send(&mut d, LEFTMETA, PRESS);
        send(&mut d, BACKSPACE, PRESS);
        send(&mut d, BACKSPACE, RELEASE);
        send(&mut d, code('a'), PRESS);
        assert!(d.output.down.contains(&LEFTMETA));
        send(&mut d, code('a'), RELEASE);
        send(&mut d, LEFTMETA, RELEASE);
        assert!(d.output.down.is_empty());
    }

    #[test]
    fn swapped_alt_backspace_deletes_the_line_and_stays_usable() {
        let mut d = daemon(false);
        d.swapped_alts = vec![LEFTALT];
        type_text(&mut d, "vie6t5");
        send(&mut d, LEFTALT, PRESS);
        send(&mut d, BACKSPACE, PRESS);
        send(&mut d, BACKSPACE, RELEASE);
        assert_eq!(d.output.text, "");
        assert!(!d.output.down.contains(&LEFTALT));
        send(&mut d, code('a'), PRESS);
        assert!(d.output.down.contains(&LEFTALT));
        send(&mut d, code('a'), RELEASE);
        send(&mut d, LEFTALT, RELEASE);
        assert!(d.output.down.is_empty());
    }

    #[test]
    fn unswapped_alt_backspace_is_left_alone() {
        let mut d = daemon(false);
        type_text(&mut d, "ab");
        send(&mut d, LEFTALT, PRESS);
        d.output.log.clear();
        send(&mut d, BACKSPACE, PRESS);
        assert_eq!(d.output.log, [(BACKSPACE, PRESS)]);
    }

    #[test]
    fn reads_the_swap_options() {
        assert_eq!(
            parse_swapped_alts("['mkey:vni', 'ctrl:swap_lalt_lctl']"),
            [LEFTALT]
        );
        assert!(parse_swapped_alts("['mkey:vni']").is_empty());
    }
}
