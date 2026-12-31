//! Menu models. Each action appears in one menu only.
//!
//! Right-click in the terminal: what you do with this terminal.
//! Right-click on a tab: what you do with that tab.
//! The header menu: the app and its windows.
//! There are no appearance items by design.

use gtk::gio;
use gtk::gio::prelude::*;

use crate::identity;

type Items<'a> = &'a [(&'a str, &'a str)];

fn section(items: Items) -> gio::Menu {
    let section = gio::Menu::new();
    for (label, action) in items {
        section.append(Some(label), Some(action));
    }
    section
}

fn menu(sections: &[Items]) -> gio::Menu {
    let menu = gio::Menu::new();
    for items in sections {
        menu.append_section(None, &section(items));
    }
    menu
}

/// The header menu, and the section that holds the full screen item.
pub fn main_menu() -> (gio::Menu, gio::Menu) {
    let main = menu(&[&[
        ("New Window", "app.new-window"),
        ("Command Palette", "win.palette"),
        ("Shell", "win.shell"),
    ]]);
    let view = gio::Menu::new();
    let zoom = gio::MenuItem::new(None, None);
    zoom.set_attribute_value("custom", Some(&"zoom".to_variant()));
    view.append_item(&zoom);
    view.append(Some("Full Screen"), Some("win.fullscreen"));
    main.append_section(None, &view);
    let rest: [Items; 3] = [
        &[
            ("Keyboard Shortcuts", "win.shortcuts"),
            ("About", "win.about"),
        ],
        &[("Quit", "app.quit")],
        &[(&format!("Uninstall {}", identity::NAME), "win.uninstall")],
    ];
    for items in rest {
        main.append_section(None, &section(items));
    }
    (main, view)
}

pub fn show_fullscreen_state(section: &gio::Menu, fullscreen: bool) {
    section.remove(section.n_items() - 1);
    let label = if fullscreen {
        "Exit Full Screen"
    } else {
        "Full Screen"
    };
    section.append(Some(label), Some("win.fullscreen"));
}

fn link_section() -> gio::Menu {
    section(&[
        ("Open Link", "win.open-link"),
        ("Copy Link", "win.copy-link"),
    ])
}

/// The right-click menu, for a tab that is split or not, on a link or not.
pub fn context_menu(split: bool, link: bool) -> gio::Menu {
    let model = gio::Menu::new();
    if link {
        model.append_section(None, &link_section());
    }
    model.append_section(
        None,
        &section(&[
            ("Copy", "win.copy"),
            ("Paste", "win.paste"),
            ("Select All", "win.select-all"),
            ("Copy Last Output", "win.copy-output"),
            ("Find", "win.find"),
        ]),
    );
    let place = section(&[
        ("Split View", "win.split"),
        ("Split Down", "win.split-down"),
    ]);
    if split {
        place.append(Some("Close Split"), Some("win.close-split"));
    }
    place.append(Some("Open Folder in Files"), Some("win.open-folder"));
    place.append_submenu(
        Some("Terminal"),
        &menu(&[
            &[("Read-Only", "win.read-only")],
            &[
                ("Clear Scrollback", "win.clear-scrollback"),
                ("Reset", "win.reset"),
                ("Reset and Clear", "win.reset-clear"),
            ],
        ]),
    );
    model.append_section(None, &place);
    model
}

/// Change only the items that differ. Rebuilding the whole menu would add the
/// submenu a second time to a popover that already has it.
pub fn update_context_menu(model: &gio::Menu, split: bool, link: bool) {
    let has_link = model.n_items() == 3;
    if link && !has_link {
        model.insert_section(0, None, &link_section());
    } else if has_link && !link {
        model.remove(0);
    }
    let place = model
        .item_link(model.n_items() - 1, "section")
        .and_downcast::<gio::Menu>();
    let Some(place) = place else { return };
    let third = place.item_attribute_value(2, "action", None);
    let closing = third.is_some_and(|action| action.str() == Some("win.close-split"));
    if split && !closing {
        place.insert(2, Some("Close Split"), Some("win.close-split"));
    } else if closing && !split {
        place.remove(2);
    }
}

pub fn tab_menu() -> gio::Menu {
    menu(&[
        &[
            ("Rename", "win.tab-rename"),
            ("Duplicate", "win.tab-duplicate"),
            ("Pin or Unpin", "win.tab-pin"),
            ("Move to New Window", "win.tab-move"),
            ("Reopen Closed Tab", "win.reopen-tab"),
        ],
        &[
            ("Close", "win.tab-close"),
            ("Close Others", "win.tab-close-others"),
        ],
    ])
}
