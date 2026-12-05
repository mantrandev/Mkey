#!/usr/bin/env python3
"""Top bar indicator for Mkey: shows VI or EN and toggles from its menu.

A minimal StatusNotifierItem + dbusmenu implementation on top of python3-gi,
so that no extra packages are needed.
"""
import os
import socket

from gi.repository import Gio, GLib

RUNTIME = os.environ["XDG_RUNTIME_DIR"]
STATE = os.path.join(RUNTIME, "mkey.state")
SOCKET = os.path.join(RUNTIME, "mkey.sock")
ICONS = os.path.join(RUNTIME, "mkey-icons")
ITEM_PATH = "/StatusNotifierItem"
MENU_PATH = "/MkeyMenu"
WATCHER = "org.kde.StatusNotifierWatcher"

# mode: (icon text, icon opacity, description)
MODES = {
    "vi": ("VI", 1.0, "Tiếng Việt (VNI)"),
    "en": ("EN", 1.0, "English"),
    "off": ("--", 0.5, "Mkey không chạy"),
}

XML = """
<node>
  <interface name="org.kde.StatusNotifierItem">
    <property name="Category" type="s" access="read"/>
    <property name="Id" type="s" access="read"/>
    <property name="Title" type="s" access="read"/>
    <property name="Status" type="s" access="read"/>
    <property name="IconName" type="s" access="read"/>
    <property name="IconThemePath" type="s" access="read"/>
    <property name="Menu" type="o" access="read"/>
    <property name="ItemIsMenu" type="b" access="read"/>
    <method name="Activate"><arg type="i" direction="in"/><arg type="i" direction="in"/></method>
    <method name="SecondaryActivate"><arg type="i" direction="in"/><arg type="i" direction="in"/></method>
    <signal name="NewIcon"/>
    <signal name="NewTitle"/>
  </interface>
  <interface name="com.canonical.dbusmenu">
    <property name="Version" type="u" access="read"/>
    <property name="Status" type="s" access="read"/>
    <method name="GetLayout">
      <arg type="i" direction="in"/><arg type="i" direction="in"/><arg type="as" direction="in"/>
      <arg type="u" direction="out"/><arg type="(ia{sv}av)" direction="out"/>
    </method>
    <method name="GetGroupProperties">
      <arg type="ai" direction="in"/><arg type="as" direction="in"/>
      <arg type="a(ia{sv})" direction="out"/>
    </method>
    <method name="Event">
      <arg type="i" direction="in"/><arg type="s" direction="in"/>
      <arg type="v" direction="in"/><arg type="u" direction="in"/>
    </method>
    <method name="AboutToShow"><arg type="i" direction="in"/><arg type="b" direction="out"/></method>
    <signal name="LayoutUpdated"><arg type="u"/><arg type="i"/></signal>
  </interface>
</node>
"""


def current_mode():
    try:
        with socket.socket(socket.AF_UNIX) as probe:
            probe.connect(SOCKET)
        with open(STATE) as state:
            mode = state.read().strip()
    except OSError:
        return "off"
    return mode if mode in MODES else "off"


def toggle():
    try:
        with socket.socket(socket.AF_UNIX) as client:
            client.connect(SOCKET)
            client.sendall(b"toggle")
    except OSError as error:
        print(f"mkey-indicator: {error}", flush=True)


def write_icons():
    os.makedirs(ICONS, exist_ok=True)
    for mode, (text, opacity, _) in MODES.items():
        with open(os.path.join(ICONS, f"mkey-{mode}.svg"), "w") as icon:
            icon.write(
                '<svg xmlns="http://www.w3.org/2000/svg" width="22" height="22">'
                f'<g opacity="{opacity}"><rect x="1" y="3" width="20" height="16" rx="3" fill="#fff"/>'
                '<text x="11" y="15.5" text-anchor="middle" font-family="sans-serif" '
                f'font-size="11.5" font-weight="bold" fill="#222">{text}</text></g></svg>'
            )


class Indicator:
    def __init__(self, bus):
        self.bus = bus
        self.mode = current_mode()
        self.revision = 1
        for interface in Gio.DBusNodeInfo.new_for_xml(XML).interfaces:
            path = ITEM_PATH if interface.name.endswith("Item") else MENU_PATH
            bus.register_object(path, interface, self.call, self.get, None)
        # Registers now and again whenever GNOME Shell restarts its tray.
        Gio.bus_watch_name_on_connection(bus, WATCHER, Gio.BusNameWatcherFlags.NONE, self.register, None)
        GLib.timeout_add(300, self.refresh)

    def register(self, bus, *_):
        bus.call(WATCHER, "/StatusNotifierWatcher", WATCHER, "RegisterStatusNotifierItem",
                 GLib.Variant("(s)", (ITEM_PATH,)), None, Gio.DBusCallFlags.NONE, -1, None, None)

    def refresh(self):
        mode = current_mode()
        if mode != self.mode:
            self.mode = mode
            self.revision += 1
            self.signal(ITEM_PATH, "org.kde.StatusNotifierItem", "NewIcon", None)
            self.signal(ITEM_PATH, "org.kde.StatusNotifierItem", "NewTitle", None)
            self.signal(MENU_PATH, "com.canonical.dbusmenu", "LayoutUpdated",
                        GLib.Variant("(ui)", (self.revision, 0)))
        return True

    def signal(self, path, interface, name, args):
        self.bus.emit_signal(None, path, interface, name, args)

    def get(self, _bus, _sender, _path, interface, name):
        if interface == "com.canonical.dbusmenu":
            return GLib.Variant("u", 3) if name == "Version" else GLib.Variant("s", "normal")
        return {
            "Category": GLib.Variant("s", "ApplicationStatus"),
            "Id": GLib.Variant("s", "mkey"),
            "Title": GLib.Variant("s", f"Mkey: {MODES[self.mode][2]}"),
            "Status": GLib.Variant("s", "Active"),
            "IconName": GLib.Variant("s", f"mkey-{self.mode}"),
            "IconThemePath": GLib.Variant("s", ICONS),
            "Menu": GLib.Variant("o", MENU_PATH),
            "ItemIsMenu": GLib.Variant("b", True),
        }[name]

    def items(self):
        status = {
            "label": GLib.Variant("s", f"Đang dùng: {MODES[self.mode][2]}"),
            "enabled": GLib.Variant("b", False),
        }
        switch = {
            "label": GLib.Variant("s", "Gõ tiếng Việt (Ctrl+Space)"),
            "enabled": GLib.Variant("b", self.mode != "off"),
            "toggle-type": GLib.Variant("s", "checkmark"),
            "toggle-state": GLib.Variant("i", int(self.mode == "vi")),
        }
        return {1: status, 2: switch}

    def call(self, _bus, _sender, _path, _interface, method, args, invocation):
        result = None
        if method == "GetLayout":
            children = [GLib.Variant("(ia{sv}av)", (i, props, [])) for i, props in self.items().items()]
            root = (0, {"children-display": GLib.Variant("s", "submenu")}, children)
            result = GLib.Variant("(u(ia{sv}av))", (self.revision, root))
        elif method == "GetGroupProperties":
            wanted = args[0]
            found = [(i, props) for i, props in self.items().items() if not wanted or i in wanted]
            result = GLib.Variant("(a(ia{sv}))", (found,))
        elif method == "AboutToShow":
            result = GLib.Variant("(b)", (False,))
        elif method == "Event":
            if args[0] == 2 and args[1] == "clicked":
                toggle()
        elif method in ("Activate", "SecondaryActivate"):
            toggle()
        invocation.return_value(result)


if __name__ == "__main__":
    write_icons()
    indicator = Indicator(Gio.bus_get_sync(Gio.BusType.SESSION))
    GLib.MainLoop().run()
