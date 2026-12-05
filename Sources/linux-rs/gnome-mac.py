#!/usr/bin/env python3
"""Mac-like keyboard settings for GNOME, to go with Mkey.

    ./gnome-mac.py          apply
    ./gnome-mac.py --undo   go back to GNOME's defaults

Swaps Alt (where Cmd sits) with Ctrl on both sides, makes Cmd+Tab switch
applications and speeds up key repeat. Other XKB options and shortcuts are
kept. Reboot afterwards: GNOME does not reload the keymap right away.
"""
import ast
import subprocess
import sys

SOURCES = "org.gnome.desktop.input-sources"
KEYBOARD = "org.gnome.desktop.peripherals.keyboard"
KEYS = "org.gnome.desktop.wm.keybindings"

# (schema, key, entries to add to the list)
LISTS = [
    (SOURCES, "xkb-options", ["ctrl:swap_lalt_lctl", "ctrl:swap_ralt_rctl"]),
    (KEYS, "switch-applications", ["<Control>Tab"]),
    (KEYS, "switch-applications-backward", ["<Shift><Control>Tab"]),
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
    # Mkey reads the swap and the repeat delay when it starts.
    subprocess.run(["systemctl", "--user", "try-restart", "mkey.service"], check=False)
    print("Done. Reboot so that GNOME reloads the keymap.")


if __name__ == "__main__":
    if sys.argv[1:] not in ([], ["--undo"]):
        sys.exit(__doc__)
    main(undo=bool(sys.argv[1:]))
