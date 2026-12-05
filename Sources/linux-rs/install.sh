#!/usr/bin/env bash
# Installs Mkey for the current user (GNOME on Wayland). Run without sudo.
set -euo pipefail
cd "$(dirname "$0")"

[ "$(id -u)" -ne 0 ] || { echo "Run as your normal user; sudo is asked when needed." >&2; exit 1; }
[ "${XDG_SESSION_TYPE:-}" = wayland ] || { echo "Only Wayland sessions are supported." >&2; exit 1; }
command -v cargo >/dev/null || { echo "cargo not found: sudo apt install cargo" >&2; exit 1; }

cargo build --release
install -Dm755 target/release/mkey "$HOME/.local/bin/mkey"

# XKB: gives the Vietnamese letters a key. No root needed under Wayland.
xkb="${XDG_CONFIG_HOME:-$HOME/.config}/xkb"
mkdir -p "$xkb/symbols" "$xkb/rules"
if [ -e "$xkb/rules/evdev" ] && ! grep -q 'mkey print-rules' "$xkb/rules/evdev"; then
    echo "$xkb/rules/evdev already exists; add the output of 'mkey print-rules' to it by hand." >&2
    exit 1
fi
target/release/mkey print-xkb >"$xkb/symbols/mkey"
target/release/mkey print-rules >"$xkb/rules/evdev"

# Add the XKB option, keeping the ones already set.
schema=org.gnome.desktop.input-sources
options=$(gsettings get $schema xkb-options)
if [[ $options != *"'mkey:vni'"* ]]; then
    if [[ $options == *"[]"* ]]; then
        options="['mkey:vni']"
    else
        options="${options%]}, 'mkey:vni']"
    fi
    gsettings set $schema xkb-options "$options"
fi

# Permissions for /dev/uinput and /dev/input/event*.
echo 'KERNEL=="uinput", GROUP="input", MODE="0660"' | sudo tee /etc/udev/rules.d/99-mkey-uinput.rules >/dev/null
echo uinput | sudo tee /etc/modules-load.d/uinput.conf >/dev/null
sudo modprobe uinput
sudo udevadm control --reload-rules
sudo udevadm trigger --name-match=uinput
sudo usermod -aG input "$USER"

unit="${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user"
mkdir -p "$unit"
cat >"$unit/mkey.service" <<'UNIT'
[Unit]
Description=Mkey Vietnamese input (VNI)
PartOf=graphical-session.target
After=graphical-session.target

[Service]
ExecStart=%h/.local/bin/mkey
Restart=on-failure
RestartSec=2

[Install]
WantedBy=graphical-session.target
UNIT

# Top bar indicator (VI / EN).
install -Dm755 indicator.py "$HOME/.local/share/mkey/indicator.py"
cat >"$unit/mkey-indicator.service" <<'UNIT'
[Unit]
Description=Mkey top bar indicator
PartOf=graphical-session.target
After=graphical-session.target

[Service]
ExecStart=/usr/bin/python3 %h/.local/share/mkey/indicator.py
Restart=on-failure
RestartSec=2

[Install]
WantedBy=graphical-session.target
UNIT
systemctl --user daemon-reload
systemctl --user enable mkey.service mkey-indicator.service

echo "Done. Reboot so the 'input' group applies (logging out may not be enough)."
echo "If the keyboard misbehaves: systemctl --user disable --now mkey"
