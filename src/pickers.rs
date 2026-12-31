//! Dialogs that list or show text: search every tab, and select by keyboard.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;

use crate::split::Split;
use crate::tabs::split_of;
use crate::terminal::Session;
use crate::theme::{label, name_widget};
use crate::window::Window;

const LIMIT: usize = 200;

fn dialog(title: &str, top: &impl IsA<gtk::Widget>, body: &gtk::ScrolledWindow) -> adw::Dialog {
    let view = adw::ToolbarView::builder().content(body).build();
    view.add_top_bar(&adw::HeaderBar::new());
    view.add_top_bar(top);
    adw::Dialog::builder().title(title).child(&view).build()
}

/// A line that has the text, and where it is.
struct Hit {
    window: glib::WeakRef<Window>,
    page: adw::TabPage,
    split: Split,
    pane: Session,
    line: String,
}

pub struct FindAll {
    window: glib::WeakRef<Window>,
    dialog: adw::Dialog,
    pub entry: gtk::SearchEntry,
    list: gtk::ListBox,
    hits: RefCell<Vec<Hit>>,
}

impl FindAll {
    pub fn show(window: &Window) -> Rc<Self> {
        let entry = gtk::SearchEntry::builder()
            .placeholder_text("Find in every tab")
            .margin_start(16)
            .margin_end(16)
            .margin_bottom(8)
            .search_delay(150)
            .build();
        let list = gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::Browse)
            .valign(gtk::Align::Start)
            .margin_start(16)
            .margin_end(16)
            .margin_bottom(12)
            .build();
        list.add_css_class("boxed-list");
        let scroller = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(&list)
            .vexpand(true)
            .build();
        let dialog = dialog("Find in All Tabs", &entry, &scroller);
        dialog.set_content_width(620);
        dialog.set_content_height(480);
        let finder = Rc::new(FindAll {
            window: window.downgrade(),
            dialog,
            entry,
            list,
            hits: RefCell::default(),
        });
        finder.entry.connect_search_changed(glib::clone!(
            #[weak]
            finder,
            move |_| finder.search()
        ));
        finder.entry.connect_activate(glib::clone!(
            #[weak]
            finder,
            move |_| finder.open(0)
        ));
        finder.entry.connect_stop_search(glib::clone!(
            #[weak]
            finder,
            move |_| {
                finder.dialog.close();
            }
        ));
        finder.list.connect_row_activated(glib::clone!(
            #[weak]
            finder,
            move |_, row| finder.open(row.index() as usize)
        ));
        finder.dialog.present(Some(window));
        finder.dialog.set_focus(Some(&finder.entry));
        finder
    }

    pub fn hits(&self) -> usize {
        self.hits.borrow().len()
    }

    pub fn search(&self) {
        self.list.remove_all();
        self.hits.borrow_mut().clear();
        let needle = self.entry.text().to_lowercase();
        let Some(window) = self.window.upgrade().filter(|_| !needle.is_empty()) else {
            return;
        };
        for window in window.app().windows_in_order() {
            for page in window.pages() {
                let split = split_of(&page);
                for pane in split.panes() {
                    // The newest lines first
                    for line in pane.all_text().split('\n').rev() {
                        if self.hits() >= LIMIT {
                            return;
                        }
                        if line.to_lowercase().contains(&needle) {
                            self.add(Hit {
                                window: window.downgrade(),
                                page: page.clone(),
                                split: split.clone(),
                                pane: pane.clone(),
                                line: line.trim().to_string(),
                            });
                        }
                    }
                }
            }
        }
    }

    fn add(&self, hit: Hit) {
        let row = adw::ActionRow::builder()
            .use_markup(false)
            .title_lines(1)
            .subtitle_lines(1)
            .activatable(true)
            .title(&hit.line)
            .subtitle(hit.split.label())
            .build();
        self.list.append(&row);
        self.hits.borrow_mut().push(hit);
    }

    /// Go to a line that was found, with the find bar set to the same text.
    pub fn open(&self, index: usize) {
        let place = {
            let hits = self.hits.borrow();
            hits.get(index).and_then(|hit| {
                let window = hit.window.upgrade()?;
                Some((
                    window,
                    hit.page.clone(),
                    hit.split.clone(),
                    hit.pane.clone(),
                ))
            })
        };
        let Some((window, page, split, pane)) = place else {
            return;
        };
        let needle = self.entry.text();
        self.dialog.force_close();
        // The tab may have closed since the search.
        if !window.pages().contains(&page) || pane.is_closed() {
            return;
        }
        window.tab_view().set_selected_page(&page);
        window.present();
        split.focus_pane(&pane);
        window.search_bar().entry.set_text(&needle);
        window.show_search();
    }
}

/// The scrollback as ordinary text, so it can be selected with the keyboard.
pub fn select_text(window: &Window, text: &str) {
    let view = gtk::TextView::builder()
        .editable(false)
        .cursor_visible(true)
        .monospace(true)
        .left_margin(16)
        .right_margin(16)
        .top_margin(8)
        .bottom_margin(8)
        .build();
    view.add_css_class("select-text");
    name_widget(&view, "Terminal output");
    let buffer = view.buffer();
    buffer.set_text(text.trim_end_matches('\n'));
    buffer.place_cursor(&buffer.end_iter());
    let scroller = gtk::ScrolledWindow::builder()
        .child(&view)
        .vexpand(true)
        .build();
    let hint = label(
        "Arrows move, Shift selects, Ctrl+C copies, Esc closes",
        "dim",
    );
    hint.set_xalign(0.0);
    hint.set_margin_start(16);
    hint.set_margin_bottom(6);
    let dialog = dialog("Select Text", &hint, &scroller);
    dialog.set_content_width(720);
    dialog.set_content_height(520);
    dialog.present(Some(window));
    dialog.set_focus(Some(&view));
    view.scroll_to_mark(&buffer.get_insert(), 0.0, false, 0.0, 0.0);
}
