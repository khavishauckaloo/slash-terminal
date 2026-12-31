//! The find bar.

use std::cell::RefCell;

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, glib};

use crate::terminal::Session;
use crate::theme::{icon_button, label, name_widget};
use crate::window::Window;

pub struct SearchBar {
    pub widget: gtk::Revealer,
    pub entry: gtk::SearchEntry,
    pub status: gtk::Label,
    pub case: gtk::ToggleButton,
    pub regex: gtk::ToggleButton,
    previous: gtk::Button,
    next: gtk::Button,
    close: gtk::Button,
    /// The terminal the count belongs to.
    searched: RefCell<Option<glib::WeakRef<Session>>>,
}

impl Default for SearchBar {
    fn default() -> Self {
        let toggle = |text: &str, name: &str| {
            let toggle = gtk::ToggleButton::builder()
                .label(text)
                .tooltip_text(name)
                .build();
            name_widget(&toggle, name);
            toggle
        };
        let entry = gtk::SearchEntry::builder()
            .placeholder_text("Find in terminal")
            .hexpand(true)
            .search_delay(100)
            .build();
        let status = label("", "status");
        status.set_width_chars(20);
        status.set_xalign(1.0);
        let bar = SearchBar {
            widget: gtk::Revealer::builder()
                .transition_type(gtk::RevealerTransitionType::SlideDown)
                .transition_duration(150)
                .build(),
            entry,
            status,
            case: toggle("Aa", "Match case"),
            regex: toggle(".*", "Regular expression"),
            previous: icon_button("go-up-symbolic", "Previous match"),
            next: icon_button("go-down-symbolic", "Next match"),
            close: icon_button("window-close-symbolic", "Close search"),
            searched: RefCell::default(),
        };
        let row = gtk::Box::builder().spacing(6).build();
        row.add_css_class("search-bar");
        row.append(&bar.entry);
        row.append(&bar.case);
        row.append(&bar.regex);
        row.append(&bar.status);
        row.append(&bar.previous);
        row.append(&bar.next);
        row.append(&bar.close);
        bar.widget.set_child(Some(&row));
        bar
    }
}

impl Window {
    pub fn search_bar(&self) -> &SearchBar {
        &self.imp().search
    }

    pub(crate) fn connect_search(&self) {
        let bar = self.search_bar();
        for toggle in [&bar.case, &bar.regex] {
            toggle.connect_toggled(glib::clone!(
                #[weak(rename_to = window)]
                self,
                move |_| window.search_now()
            ));
        }
        bar.entry.connect_search_changed(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |_| window.search_now()
        ));
        bar.previous.connect_clicked(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |_| window.find_step(false)
        ));
        bar.next.connect_clicked(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |_| window.find_step(true)
        ));
        bar.close.connect_clicked(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |_| window.hide_search()
        ));
        let keys = gtk::EventControllerKey::builder()
            .propagation_phase(gtk::PropagationPhase::Capture)
            .build();
        keys.connect_key_pressed(glib::clone!(
            #[weak(rename_to = window)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_, key, _, state| window.search_key(key, state)
        ));
        bar.entry.add_controller(keys);
    }

    pub fn is_searching(&self) -> bool {
        self.search_bar().widget.reveals_child()
    }

    pub fn show_search(&self) {
        let bar = self.search_bar();
        bar.widget.set_reveal_child(true);
        bar.entry.grab_focus();
        bar.entry.select_region(0, -1);
        if !bar.entry.text().is_empty() {
            self.search_now();
        }
    }

    pub fn hide_search(&self) {
        self.search_bar().widget.set_reveal_child(false);
        if let Some(session) = self.current() {
            session.stop_search();
            session.vte().grab_focus();
        }
    }

    /// Move the search to the other side of a split, keeping focus there.
    pub(crate) fn follow_pane_with_search(&self) {
        if !self.is_searching() {
            return;
        }
        let searched = self.search_bar().searched.borrow().clone();
        let searched = searched.and_then(|session| session.upgrade());
        if let (Some(before), Some(now)) = (searched, self.current()) {
            if before != now {
                if !before.is_closed() {
                    before.stop_search();
                }
                self.search_now();
            }
        }
    }

    /// Apply the current search to the tab that was just selected.
    pub(crate) fn follow_tab_with_search(&self) {
        if self.is_searching() {
            self.search_now();
            self.search_bar().entry.grab_focus();
        }
    }

    fn search_now(&self) {
        let bar = self.search_bar();
        if let Some(session) = self.current() {
            bar.searched.replace(Some(session.downgrade()));
            let text = bar.entry.text();
            let found = session.search(&text, bar.case.is_active(), bar.regex.is_active());
            match found {
                Ok(_) => self.update_search_count(),
                Err(_) => bar.status.set_text("Not a valid expression"),
            }
        }
    }

    pub(crate) fn update_search_count(&self) {
        let bar = self.search_bar();
        let session = self.current().filter(|_| !bar.entry.text().is_empty());
        let Some(session) = session else {
            bar.status.set_text("");
            return;
        };
        let (total, lines) = session.match_count();
        bar.status
            .set_text(&count_text(total, lines, session.match_position()));
    }

    fn find_step(&self, newer: bool) {
        if let Some(session) = self.current() {
            if newer {
                session.find_next();
            } else {
                session.find_previous();
            }
            self.update_search_count();
        }
    }

    pub fn search_key(&self, key: gdk::Key, state: gdk::ModifierType) -> glib::Propagation {
        match key {
            gdk::Key::Escape => self.hide_search(),
            // Enter walks back through history; Shift+Enter walks forward.
            gdk::Key::Return | gdk::Key::KP_Enter => {
                self.find_step(state.contains(gdk::ModifierType::SHIFT_MASK));
            }
            _ => return glib::Propagation::Proceed,
        }
        glib::Propagation::Stop
    }
}

pub fn count_text(total: usize, lines: usize, position: usize) -> String {
    match (total, position) {
        (0, _) => "No matches".into(),
        (1, 0) => "1 match".into(),
        (_, 0) => format!("{total} matches"),
        _ if total == lines => format!("{position} of {total}"),
        // With several on one line, navigation moves a line at a time.
        _ => format!("{total} matches, line {position}/{lines}"),
    }
}
