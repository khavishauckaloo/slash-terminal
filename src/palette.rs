//! The command palette: type to find any action and run it.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gdk, glib, pango};

use crate::commands::GROUPS;
use crate::theme::label;
use crate::window::Window;

#[derive(Clone)]
pub enum Run {
    Action(&'static str),
    Call(Rc<dyn Fn()>),
}

pub struct Entry {
    group: &'static str,
    pub title: String,
    keys: &'static str,
    pub run: Run,
}

impl Entry {
    pub fn new(group: &'static str, title: impl Into<String>, run: Run) -> Self {
        Entry {
            group,
            title: title.into(),
            keys: "",
            run,
        }
    }
}

struct Row {
    widget: gtk::ListBoxRow,
    /// What typed words are looked for in.
    text: String,
    run: Run,
}

pub struct Palette {
    window: glib::WeakRef<Window>,
    pub dialog: adw::Dialog,
    pub search: gtk::SearchEntry,
    list: gtk::ListBox,
    scroller: gtk::ScrolledWindow,
    rows: RefCell<Vec<Row>>,
    chosen: RefCell<Option<Run>>,
}

impl Palette {
    /// Every action that can run now.
    pub fn actions(window: &Window) -> Vec<Entry> {
        let mut entries = Vec::new();
        for (group, commands) in GROUPS {
            for command in *commands {
                let Some(action) = command.action else {
                    continue;
                };
                if action != "win.palette" && window.can_run(action) {
                    let mut entry = Entry::new(group, command.title, Run::Action(action));
                    entry.keys = command.keys;
                    entries.push(entry);
                }
            }
        }
        entries
    }

    pub fn show(window: &Window, title: &str, hint: &str, entries: Vec<Entry>) -> Rc<Self> {
        let search = gtk::SearchEntry::builder()
            .placeholder_text(hint)
            .hexpand(true)
            .search_delay(0)
            .build();
        let list = gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::Browse)
            .valign(gtk::Align::Start)
            .margin_top(4)
            .margin_bottom(12)
            .margin_start(16)
            .margin_end(16)
            .build();
        list.add_css_class("boxed-list");
        let scroller = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&list)
            .vexpand(true)
            .build();
        let bar = gtk::Box::builder()
            .margin_start(16)
            .margin_end(16)
            .margin_bottom(8)
            .build();
        bar.append(&search);
        let view = adw::ToolbarView::builder().content(&scroller).build();
        view.add_top_bar(&adw::HeaderBar::new());
        view.add_top_bar(&bar);
        let dialog = adw::Dialog::builder()
            .title(title)
            .child(&view)
            .content_width(520)
            .content_height(440)
            .build();
        let palette = Rc::new(Palette {
            window: window.downgrade(),
            dialog,
            search,
            list,
            scroller,
            rows: RefCell::default(),
            chosen: RefCell::default(),
        });
        for entry in entries {
            palette.append(entry);
        }
        palette.connect();
        palette.filter();
        palette.dialog.present(Some(window));
        palette.dialog.set_focus(Some(&palette.search));
        palette
    }

    fn connect(self: &Rc<Self>) {
        self.list.connect_row_activated(glib::clone!(
            #[weak(rename_to = palette)]
            self,
            move |_, row| palette.choose(Some(row))
        ));
        self.search.connect_search_changed(glib::clone!(
            #[weak(rename_to = palette)]
            self,
            move |_| palette.filter()
        ));
        self.search.connect_activate(glib::clone!(
            #[weak(rename_to = palette)]
            self,
            move |_| palette.choose_selected()
        ));
        self.search.connect_stop_search(glib::clone!(
            #[weak(rename_to = palette)]
            self,
            move |_| {
                palette.dialog.close();
            }
        ));
        let keys = gtk::EventControllerKey::builder()
            .propagation_phase(gtk::PropagationPhase::Capture)
            .build();
        keys.connect_key_pressed(glib::clone!(
            #[weak(rename_to = palette)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_, key, _, _| palette.key(key)
        ));
        self.search.add_controller(keys);
        self.dialog.connect_closed(glib::clone!(
            #[weak(rename_to = palette)]
            self,
            move |_| palette.run_chosen()
        ));
    }

    fn append(&self, entry: Entry) {
        let title = gtk::Label::builder()
            .label(&entry.title)
            .xalign(0.0)
            .hexpand(true)
            .ellipsize(pango::EllipsizeMode::End)
            .max_width_chars(50)
            .build();
        let line = gtk::Box::builder().spacing(10).build();
        line.add_css_class("palette-row");
        line.append(&title);
        if !entry.keys.is_empty() {
            line.append(&label(entry.keys, "dim"));
        }
        let widget = gtk::ListBoxRow::builder().child(&line).build();
        self.list.append(&widget);
        self.rows.borrow_mut().push(Row {
            widget,
            text: format!("{} {}", entry.title, entry.group).to_lowercase(),
            run: entry.run,
        });
    }

    /// Add an entry that was not known when the palette opened.
    pub fn add(&self, entry: Entry) {
        let selected = self.list.selected_row();
        self.append(entry);
        self.filter();
        if let Some(row) = selected.filter(|row| row.is_visible()) {
            self.list.select_row(Some(&row));
        }
    }

    fn filter(&self) {
        let typed = self.search.text().to_lowercase();
        let words: Vec<&str> = typed.split_whitespace().collect();
        for row in self.rows.borrow().iter() {
            let wanted = words.iter().all(|word| row.text.contains(word));
            row.widget.set_visible(wanted);
        }
        self.list.select_row(self.shown().first());
    }

    fn shown(&self) -> Vec<gtk::ListBoxRow> {
        let rows = self.rows.borrow();
        let shown = rows.iter().filter(|row| row.widget.is_visible());
        shown.map(|row| row.widget.clone()).collect()
    }

    /// The actions in view, by name. Entries that call something are "".
    pub fn shown_actions(&self) -> Vec<&'static str> {
        let rows = self.rows.borrow();
        let shown = rows.iter().filter(|row| row.widget.is_visible());
        shown
            .map(|row| match row.run {
                Run::Action(name) => name,
                Run::Call(_) => "",
            })
            .collect()
    }

    pub fn selected_index(&self) -> Option<i32> {
        self.list.selected_row().map(|row| row.index())
    }

    pub fn key(&self, key: gdk::Key) -> glib::Propagation {
        let shown = self.shown();
        let down = match key {
            gdk::Key::Down => true,
            gdk::Key::Up => false,
            _ => return glib::Propagation::Proceed,
        };
        if shown.is_empty() {
            return glib::Propagation::Proceed;
        }
        let selected = self.list.selected_row();
        let at = shown.iter().position(|row| Some(row) == selected.as_ref());
        let next = match (at, down) {
            (None, _) => 0,
            (Some(at), true) => (at + 1) % shown.len(),
            (Some(at), false) => (at + shown.len() - 1) % shown.len(),
        };
        self.list.select_row(Some(&shown[next]));
        if let Some(place) = shown[next].compute_bounds(&self.list) {
            let (top, height) = (f64::from(place.y()), f64::from(place.height()));
            let adjustment = self.scroller.vadjustment();
            adjustment.clamp_page(top, top + height + 16.0);
        }
        glib::Propagation::Stop
    }

    pub fn choose_selected(&self) {
        self.choose(self.list.selected_row().as_ref());
    }

    fn choose(&self, row: Option<&gtk::ListBoxRow>) {
        let run = {
            let rows = self.rows.borrow();
            let found = rows
                .iter()
                .find(|known| Some(&known.widget) == row && known.widget.is_visible());
            found.map(|known| known.run.clone())
        };
        if run.is_some() {
            self.chosen.replace(run);
            self.dialog.force_close();
        }
    }

    /// Run the choice once the dialog is gone, so it can open another.
    fn run_chosen(&self) {
        let (Some(run), Some(window)) = (self.chosen.take(), self.window.upgrade()) else {
            return;
        };
        let delay = std::time::Duration::from_millis(60);
        glib::timeout_add_local_once(delay, move || match run {
            Run::Action(name) => window.run(name),
            Run::Call(call) => call(),
        });
    }
}
