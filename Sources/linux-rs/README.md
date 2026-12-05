# Mkey for Linux

Hướng dẫn đầy đủ bằng tiếng Việt: [HUONG-DAN.md](HUONG-DAN.md).

Vietnamese input (VNI, Unicode, modern orthography) for GNOME on Wayland.
It reads the keyboards through evdev and types through uinput, so no IBus or
Fcitx is involved. Remove or disable other Vietnamese input methods first.

## Install

    sudo apt install cargo
    ./install.sh        # then reboot

`Ctrl+Space` turns Vietnamese typing on and off. The top bar shows the current
mode (VI or EN, `--` when the daemon is not running); its menu toggles it too,
as does `mkey toggle`. The indicator needs GNOME's AppIndicator extension, which
Ubuntu enables by default, and `python3-gi`.

As on macOS, `Super+Backspace` deletes to the start of the line and
`Super+Delete` to the end, in either mode. It selects with Shift+Home/End, so it
does not work in terminals other than the configured Ghostty; use `Ctrl+U` / `Ctrl+K` there (`Cmd+U` / `Cmd+K`
with the swap below).

For a Mac-like keyboard, run this after `install.sh`, then reboot:

    ./gnome-mac.py          # ./gnome-mac.py --undo to go back

It swaps Alt (where Cmd sits) with Ctrl system-wide, makes `Cmd+Tab` switch
applications, and sets the key repeat to 225 ms delay, 30 ms interval. Mkey
notices the swap, so `Cmd+Backspace` deletes the line, and `Ctrl+Space` stays on
the key labelled Ctrl. It also sets Mac-like terminal shortcuts in Ghostty and
Ptyxis; see [HUONG-DAN.md](HUONG-DAN.md).

A keyboard with an Apple USB ID sends media keys on the F row; `./fn-keys.sh`
makes F1-F12 plain function keys (`--undo` to go back).

If the keyboard misbehaves: `systemctl --user disable --now mkey`. The keyboards
are released as soon as the process exits.

## How the letters are typed

uinput can only send key codes. The XKB option `mkey:vni` puts the 67
non-ASCII Vietnamese letters (and their capitals) on 34 spare key codes. The
files are generated from the Rust tables by `mkey print-xkb` and
`mkey print-rules`.

GNOME does not re-read these files while running: after an update that changes
them, reboot (switching the input layout away and back also works). Only key
codes that Chromium knows can be used, because it drops the others.

## Limitations

- Assumes the `us` layout.
- Members of the `input` group can read every keystroke, so any program running
  as your user can too.
- CapsLock state is tracked by the daemon; remapping CapsLock confuses it.
- The CapsLock light of a grabbed keyboard may not follow the state.

## Develop

    cargo test
