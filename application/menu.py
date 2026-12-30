"""Menu models. Each action appears in one menu only.

Right-click in the terminal: what you do with this terminal.
Right-click on a tab: what you do with that tab.
The header menu: the app and its windows.
There are no appearance items by design.
"""

from gi.repository import Gio, GLib

from . import identity

FULLSCREEN = "Full Screen"
EXIT_FULLSCREEN = "Exit Full Screen"


def _section(items):
    section = Gio.Menu()
    for label, action in items:
        section.append(label, action)
    return section


def _menu(*sections):
    menu = Gio.Menu()
    for items in sections:
        menu.append_section(None, _section(items))
    return menu


def main_menu():
    """Return the header menu and the section holding the full screen item."""
    menu = _menu((("New Window", "app.new-window"),
                  ("Command Palette", "win.palette")))
    view = Gio.Menu()
    row = Gio.MenuItem()
    row.set_attribute_value("custom", GLib.Variant.new_string("zoom"))
    view.append_item(row)
    view.append(FULLSCREEN, "win.fullscreen")
    menu.append_section(None, view)
    for items in ((("Keyboard Shortcuts", "win.shortcuts"),
                   ("About", "win.about")),
                  (("Quit", "app.quit"),),
                  ((f"Uninstall {identity.NAME}", "win.uninstall"),)):
        menu.append_section(None, _section(items))
    return menu, view


def show_fullscreen_state(section, fullscreen):
    index = section.get_n_items() - 1
    section.remove(index)
    section.append(EXIT_FULLSCREEN if fullscreen else FULLSCREEN,
                   "win.fullscreen")


def context_menu(split=False, link=False):
    """The right-click menu, for a tab that is split or not, on a link or not."""
    menu = Gio.Menu()
    if link:
        menu.append_section(None, _section(
            (("Open Link", "win.open-link"), ("Copy Link", "win.copy-link"))))
    menu.append_section(None, _section(
        (("Copy", "win.copy"), ("Paste", "win.paste"),
         ("Select All", "win.select-all"),
         ("Copy Last Output", "win.copy-output"), ("Find", "win.find"))))
    items = [("Split View", "win.split"), ("Split Down", "win.split-down")]
    if split:
        items.append(("Close Split", "win.close-split"))
    items.append(("Open Folder in Files", "win.open-folder"))
    place = _section(items)
    place.append_submenu("Terminal", _menu(
        (("Read-Only", "win.read-only"),),
        (("Clear Scrollback", "win.clear-scrollback"), ("Reset", "win.reset"),
         ("Reset and Clear", "win.reset-clear"))))
    menu.append_section(None, place)
    return menu


def update_context_menu(model, split, link):
    """Change only the items that differ. Rebuilding the whole menu would add
    the submenu a second time to a popover that already has it."""
    has_link = model.get_n_items() == 3
    if link and not has_link:
        model.insert_section(0, None, context_menu(link=True)
                             .get_item_link(0, "section"))
    elif has_link and not link:
        model.remove(0)
    place = model.get_item_link(model.get_n_items() - 1, "section")
    closing = place.get_item_attribute_value(
        2, "action", None).get_string() == "win.close-split"
    if split and not closing:
        place.insert(2, "Close Split", "win.close-split")
    elif closing and not split:
        place.remove(2)


def tab_menu():
    return _menu(
        (("Rename", "win.tab-rename"), ("Duplicate", "win.tab-duplicate"),
         ("Pin or Unpin", "win.tab-pin"),
         ("Move to New Window", "win.tab-move"),
         ("Reopen Closed Tab", "win.reopen-tab")),
        (("Close", "win.tab-close"), ("Close Others", "win.tab-close-others")),
    )
