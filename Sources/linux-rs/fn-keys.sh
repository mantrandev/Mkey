#!/usr/bin/env bash
# For keyboards driven by hid_apple (they report an Apple USB ID): makes F1-F12
# plain function keys, with the media keys on Fn. Run without arguments to apply,
# with --undo to go back to the driver's automatic choice. sudo is asked.
set -euo pipefail

param=/sys/module/hid_apple/parameters/fnmode
conf=/etc/modprobe.d/mkey-hid-apple.conf

case "${1:-}" in
    "") mode=2 ;;
    --undo) mode=3 ;;
    *) echo "usage: $0 [--undo]" >&2; exit 2 ;;
esac

[ -e "$param" ] || { echo "hid_apple is not loaded: plug in the keyboard first." >&2; exit 1; }

if [ "$mode" = 2 ]; then
    echo "options hid_apple fnmode=2" | sudo tee "$conf" >/dev/null
else
    sudo rm -f "$conf"
fi
echo "$mode" | sudo tee "$param" >/dev/null   # takes effect at once
sudo update-initramfs -u                      # keeps it across reboots

echo "Done: hid_apple fnmode=$mode."
