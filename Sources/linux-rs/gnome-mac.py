#!/usr/bin/env python3
"""Mac-like keyboard settings for GNOME, to go with Mkey.

    ./gnome-mac.py          apply
    ./gnome-mac.py --undo   go back to GNOME's defaults

Swaps Alt (where Cmd sits) with Ctrl on both sides, makes Cmd+Tab switch
applications, adds the Cmd+Shift+3/4/5 screenshot keys, speeds up key repeat
and sets Mac-like shortcuts in Ptyxis and Ghostty. Other XKB options and window shortcuts are kept. Reboot afterwards:
GNOME does not reload the keymap right away.
"""
import ast
import os
import pathlib
import shutil
import subprocess
import sys

SOURCES = "org.gnome.desktop.input-sources"
KEYBOARD = "org.gnome.desktop.peripherals.keyboard"
KEYS = "org.gnome.desktop.wm.keybindings"
PTYXIS = "org.gnome.Ptyxis.Shortcuts"
SHELL = "org.gnome.shell.keybindings"

# Ptyxis shortcuts; <Control> is the Cmd key once swapped.
PTYXIS_KEYS = {
    "copy-clipboard": "<Control>c",
    "paste-clipboard": "<Control>v",
    "select-all": "<Control>a",
    "select-none": "",
    "reset-and-clear": "<Control>k",
    "search": "<Control>f",
    "new-tab": "<Control>t",
    "new-window": "<Control>n",
    "close-tab": "<Control>w",
    "close-window": "<Control>q",
    **{f"focus-tab-{n}": f"<Control>{n}" for n in range(1, 9)},
}
GHOSTTY_FILE = "mkey-mac.conf"
GHOSTTY_INCLUDE = f"config-file = {GHOSTTY_FILE}"

# (schema, key, entries to add to the list)
LISTS = [
    (SOURCES, "xkb-options", ["ctrl:swap_lalt_lctl", "ctrl:swap_ralt_rctl"]),
    (KEYS, "switch-applications", ["<Control>Tab"]),
    (KEYS, "switch-applications-backward", ["<Shift><Control>Tab"]),
    # Cmd+Shift+3: whole screen. Cmd+Shift+4 and 5: the screenshot tool.
    (SHELL, "screenshot", ["<Shift><Control>3"]),
    (SHELL, "show-screenshot-ui", ["<Shift><Control>4", "<Shift><Control>5"]),
]
# (schema, key, value)
VALUES = [
    (KEYBOARD, "repeat", "true"),
    (KEYBOARD, "delay", "225"),
    (KEYBOARD, "repeat-interval", "30"),
]


def gsettings(*args):
    done = subprocess.run(["gsettings", *args], check=True, capture_output=True, text=True)
    return done.stdout.strip()


def read_list(schema, key):
    # An empty list prints as "@as []".
    return ast.literal_eval(gsettings("get", schema, key).removeprefix("@as "))


def ptyxis(undo):
    if PTYXIS not in gsettings("list-schemas").split():
        return
    for key, value in PTYXIS_KEYS.items():
        if undo:
            gsettings("reset", PTYXIS, key)
        else:
            gsettings("set", PTYXIS, key, value)


def ghostty(undo):
    """Installs the key file and includes it from the user's own config."""
    if not shutil.which("ghostty"):
        return
    base = os.environ.get("XDG_CONFIG_HOME") or pathlib.Path.home() / ".config"
    folder = pathlib.Path(base) / "ghostty"
    # Newer releases read config.ghostty, older ones config.
    config = folder / "config.ghostty"
    if not config.exists() and (folder / "config").exists():
        config = folder / "config"
    text = config.read_text() if config.exists() else ""
    kept = [line for line in text.splitlines() if line.strip() != GHOSTTY_INCLUDE]
    if undo:
        (folder / GHOSTTY_FILE).unlink(missing_ok=True)
    else:
        folder.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(pathlib.Path(__file__).with_name("ghostty-mac.conf"), folder / GHOSTTY_FILE)
        kept.append(GHOSTTY_INCLUDE)
    new = "".join(line + "\n" for line in kept)
    if new != text:
        config.write_text(new)


def main(undo):
    for schema, key, entries in LISTS:
        old = read_list(schema, key)
        new = [item for item in old if item not in entries]
        if not undo:
            new += entries
        if new != old:
            gsettings("set", schema, key, str(new) if new else "@as []")
    for schema, key, value in VALUES:
        if undo:
            gsettings("reset", schema, key)
        else:
            gsettings("set", schema, key, value)
    ptyxis(undo)
    ghostty(undo)
    # Mkey reads the swap and the repeat delay when it starts.
    subprocess.run(["systemctl", "--user", "try-restart", "mkey.service"], check=False)
    print("Done. Reboot so that GNOME reloads the keymap.")


if __name__ == "__main__":
    if sys.argv[1:] not in ([], ["--undo"]):
        sys.exit(__doc__)
    main(undo=bool(sys.argv[1:]))
