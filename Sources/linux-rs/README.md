# Mkey for Linux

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

If the keyboard misbehaves: `systemctl --user disable --now mkey`. The keyboards
are released as soon as the process exits.

## How the letters are typed

uinput can only send key codes. The XKB option `mkey:vni` puts the 67
non-ASCII Vietnamese letters (and their capitals) on 34 spare key codes. The
files are generated from the Rust tables by `mkey print-xkb` and
`mkey print-rules`.

## Limitations

- Assumes the `us` layout.
- Members of the `input` group can read every keystroke, so any program running
  as your user can too.
- CapsLock state is tracked by the daemon; remapping CapsLock confuses it.
- The CapsLock light of a grabbed keyboard may not follow the state.

## Develop

    cargo test
