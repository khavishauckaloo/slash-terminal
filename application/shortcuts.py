"""Keyboard shortcuts.

Only Ctrl+Shift combinations and a few conventional terminal keys are taken, so
Ctrl+C, Ctrl+D, Ctrl+Z, F10 and friends reach the program in the terminal.
"""

from gi.repository import Adw, Gtk

from .commands import GROUPS

ACCELS = {
    "win.new-tab": ["<Control><Shift>t"],
    "win.close-tab": ["<Control><Shift>w"],
    "app.new-window": ["<Control><Shift>n"],
    "win.copy": ["<Control><Shift>c"],
    "win.paste": ["<Control><Shift>v"],
    "win.find": ["<Control><Shift>f"],
    "win.close-window": ["<Control><Shift>x"],
    "win.select-all": ["<Control><Shift>a"],
    "win.clear-scrollback": ["<Control><Shift>k"],
    "win.all-tabs": ["<Control><Shift>o"],
    "win.set-title": ["<Control><Shift>r"],
    "win.shortcuts": ["<Control><Shift>question", "<Control><Shift>slash"],
    "win.about": ["<Control><Shift>i"],
    "win.read-only": ["<Control><Shift>l"],
    "win.reset": ["<Control><Shift>s"],
    "win.reset-clear": ["<Control><Shift>Delete"],
    "win.previous-command": ["<Control><Shift>Up"],
    "win.next-command": ["<Control><Shift>Down"],
    "win.copy-output": ["<Control><Shift>y"],
    "win.open-folder": ["<Control><Shift>g"],
    "win.split": ["<Control><Shift>d"],
    "win.close-split": ["<Control><Shift>j"],
    "win.pane-left": ["<Control><Shift>Left"],
    "win.pane-right": ["<Control><Shift>Right"],
    "win.palette": ["<Control><Shift>p"],
    "win.duplicate-tab": ["<Control><Shift>m"],
    "win.move-tab-left": ["<Control><Shift>Page_Up"],
    "win.move-tab-right": ["<Control><Shift>Page_Down"],
    "win.split-down": ["<Control><Shift>h"],
    "win.zoom-pane": ["<Control><Shift>Return", "<Control><Shift>KP_Enter"],
    "win.broadcast": ["<Control><Shift>b"],
    "win.resize-left": ["<Alt><Shift>Left"],
    "win.resize-right": ["<Alt><Shift>Right"],
    "win.resize-up": ["<Alt><Shift>Up"],
    "win.resize-down": ["<Alt><Shift>Down"],
    "win.history": ["<Control><Shift>e"],
    "win.select-mode": ["<Control><Shift>space"],
    "win.reopen-tab": ["<Control><Shift>z"],
    # With Shift held, the key reports its shifted symbol, so list both.
    "win.zoom-in": ["<Control><Shift>plus", "<Control>plus",
                    "<Control><Shift>equal", "<Control>KP_Add"],
    "win.zoom-out": ["<Control><Shift>minus", "<Control><Shift>underscore",
                     "<Control>KP_Subtract"],
    "win.zoom-reset": ["<Control><Shift>0", "<Control><Shift>parenright",
                       "<Control>KP_0"],
    "win.fullscreen": ["F11"],
    "win.next-tab": ["<Control>Page_Down"],
    "win.previous-tab": ["<Control>Page_Up"],
    "app.quit": ["<Control><Shift>q"],
    **{f"win.go-to-tab({i})": [f"<Alt>{i + 1}"] for i in range(9)},
}

def register(app):
    for action, accels in ACCELS.items():
        app.set_accels_for_action(action, accels)


def dialog():
    page = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=6,
                   margin_top=6, margin_bottom=18,
                   margin_start=18, margin_end=18)
    for group, items in GROUPS:
        heading = Gtk.Label(label=group, xalign=0, margin_top=10)
        heading.add_css_class("group-title")
        page.append(heading)
        rows = Gtk.ListBox(selection_mode=Gtk.SelectionMode.NONE)
        rows.add_css_class("boxed-list")
        for title, _action, keys in items:
            if not keys:
                continue
            row = Adw.ActionRow(title=title)
            cap = Gtk.Label(label=keys, valign=Gtk.Align.CENTER)
            cap.add_css_class("keycap")
            row.add_suffix(cap)
            rows.append(row)
        page.append(rows)

    scroller = Gtk.ScrolledWindow(hscrollbar_policy=Gtk.PolicyType.NEVER,
                                  propagate_natural_height=True)
    scroller.set_child(page)
    view = Adw.ToolbarView()
    view.add_top_bar(Adw.HeaderBar())
    view.set_content(scroller)
    return Adw.Dialog(title="Keyboard Shortcuts", child=view,
                      content_width=480, content_height=640)
