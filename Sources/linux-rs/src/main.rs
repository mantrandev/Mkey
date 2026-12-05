mod engine;
mod keymap;
#[cfg(test)]
mod vni_tests;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::process::Command;
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

use evdev::uinput::{VirtualDevice, VirtualDeviceBuilder};
use evdev::{AttributeSet, Device, EventType, InputEvent, Key, LedType, RelativeAxisType};

use engine::{Edit, Engine};
use keymap::*;

const VIRTUAL_NAME: &str = "Mkey Virtual Keyboard";
const RESCAN: Duration = Duration::from_secs(3);
const RELEASE: i32 = 0;
const PRESS: i32 = 1;
const REPEAT: i32 = 2;

enum Message {
    Key {
        device: PathBuf,
        code: u16,
        value: i32,
    },
    Click,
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

fn scan(open: &mut HashSet<PathBuf>, capslock: &mut Option<bool>, tx: &Sender<Message>) {
    for (path, device) in evdev::enumerate() {
        if open.contains(&path) {
            continue;
        }
        let Some(kind) = classify(&device) else {
            continue;
        };
        if matches!(kind, Kind::Keyboard) && capslock.is_none() {
            *capslock = device
                .get_led_state()
                .ok()
                .map(|l| l.contains(LedType::LED_CAPSL));
        }
        open.insert(path.clone());
        let tx = tx.clone();
        thread::spawn(move || read_device(path, device, kind, tx));
    }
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

    fn toggle(&mut self) {
        self.enabled = !self.enabled;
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
                self.held.remove(&code);
                if self.swallowed.remove(&code) {
                    return Ok(());
                }
                return self.emit(code, RELEASE);
            }
            _ => {}
        }

        match code {
            LEFTSHIFT | RIGHTSHIFT | LEFTCTRL | RIGHTCTRL | LEFTALT | RIGHTALT | LEFTMETA
            | RIGHTMETA => return self.emit(code, value),
            CAPSLOCK => {
                if value == PRESS {
                    self.capslock = !self.capslock;
                }
                return self.emit(code, value);
            }
            _ => {}
        }

        let ctrl = self.any_held(&[LEFTCTRL, RIGHTCTRL]);
        let other = self.any_held(&[LEFTALT, RIGHTALT, LEFTMETA, RIGHTMETA]);
        let shift = self.any_held(&[LEFTSHIFT, RIGHTSHIFT]);

        if value == PRESS && code == SPACE && ctrl && !other && !shift {
            self.engine.reset();
            self.swallowed.insert(code);
            self.toggle();
            return Ok(());
        }

        if value == REPEAT && self.swallowed.contains(&code) {
            self.engine.reset();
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
            Some(c) if value == PRESS && !(shift && c.is_ascii_digit()) => c,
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

fn run() -> std::io::Result<()> {
    let output = virtual_keyboard().map_err(|e| {
        std::io::Error::new(e.kind(), format!("cannot create the uinput device: {e}"))
    })?;
    // Give the compositor time to pick up the new keyboard before we grab.
    thread::sleep(Duration::from_millis(500));

    let (tx, rx) = channel();
    let mut open = HashSet::new();
    let mut capslock = None;
    scan(&mut open, &mut capslock, &tx);
    if open.is_empty() {
        eprintln!("mkey: no readable input device; is this user in the `input` group?");
    }
    let mut daemon = Daemon::new(output, capslock.unwrap_or(false));

    let mut scanned = Instant::now();
    loop {
        match rx.recv_timeout(RESCAN) {
            Ok(Message::Key {
                device,
                code,
                value,
            }) => daemon.key(device, code, value)?,
            Ok(Message::Click) => daemon.engine.reset(),
            Ok(Message::Gone(path)) => {
                daemon.gone(&path)?;
                open.remove(&path);
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return Ok(()),
        }
        if scanned.elapsed() >= RESCAN {
            scan(&mut open, &mut capslock, &tx);
            scanned = Instant::now();
        }
    }
}

fn main() {
    match std::env::args().nth(1).as_deref() {
        None => {
            if let Err(e) = run() {
                eprintln!("mkey: {e}");
                std::process::exit(1);
            }
        }
        Some("print-xkb") => print!("{}", keymap::xkb_symbols()),
        Some("print-rules") => print!("{}", keymap::xkb_rules()),
        Some(_) => {
            eprintln!("usage: mkey [print-xkb | print-rules]");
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
    }

    impl Output for Screen {
        fn send(&mut self, code: u16, value: i32) -> std::io::Result<()> {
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
            if code == BACKSPACE {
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
}
