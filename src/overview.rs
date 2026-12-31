//! The "All Tabs" dialog: every open tab, searchable, with its details.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use adw::prelude::*;
use gtk::glib;

use crate::tabs::split_of;
use crate::terminal::Session;
use crate::theme::{icon_button, label};
use crate::window::Window;

fn state_of(session: &Session) -> String {
    if let Some(program) = session.running_command() {
        format!("Running {program}")
    } else if session.has_jobs() {
        "Background job running".into()
    } else {
        "Ready".into()
    }
}

struct Row {
    widget: adw::ActionRow,
    badge: gtk::Label,
    owner: Window,
    page: adw::TabPage,
    /// What typed text is looked for in.
    text: RefCell<String>,
}

pub struct Overview {
    window: glib::WeakRef<Window>,
    pub dialog: adw::Dialog,
    pub search: gtk::SearchEntry,
    list: gtk::ListBox,
    empty: gtk::Label,
    count: gtk::Label,
    rows: RefCell<Vec<Row>>,
}

impl Overview {
    pub fn show(window: &Window) -> Rc<Self> {
        let search = gtk::SearchEntry::builder()
            .placeholder_text("Search tabs by title, folder or program")
            .hexpand(true)
            .search_delay(50)
            .build();
        let list = gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .valign(gtk::Align::Start)
            .build();
        list.add_css_class("boxed-list");
        let empty = label("No matching tabs", "dim");
        empty.set_visible(false);
        empty.set_margin_top(24);
        let body = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(10)
            .margin_top(6)
            .margin_bottom(12)
            .margin_start(16)
            .margin_end(16)
            .build();
        body.append(&list);
        body.append(&empty);
        let scroller = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .child(&body)
            .build();

        let count = label("", "dim");
        count.set_xalign(0.0);
        count.set_hexpand(true);
        let new_tab = gtk::Button::with_label("New Tab");
        let close_all = gtk::Button::builder().label("Close All").build();
        close_all.add_css_class("destructive-action");
        let footer = gtk::Box::builder().spacing(8).build();
        footer.add_css_class("overview-footer");
        footer.append(&count);
        footer.append(&new_tab);
        footer.append(&close_all);
        let bar = gtk::Box::builder()
            .margin_start(16)
            .margin_end(16)
            .margin_bottom(6)
            .build();
        bar.append(&search);

        let view = adw::ToolbarView::builder().content(&scroller).build();
        view.add_top_bar(&adw::HeaderBar::new());
        view.add_top_bar(&bar);
        view.add_bottom_bar(&footer);
        let dialog = adw::Dialog::builder()
            .title("All Tabs")
            .child(&view)
            .content_width(520)
            .content_height(460)
            .build();
        let overview = Rc::new(Overview {
            window: window.downgrade(),
            dialog,
            search,
            list,
            empty,
            count,
            rows: RefCell::default(),
        });
        new_tab.connect_clicked(glib::clone!(
            #[weak]
            overview,
            move |_| {
                overview.dialog.force_close();
                if let Some(window) = overview.window.upgrade() {
                    window.run("win.new-tab");
                }
            }
        ));
        close_all.connect_clicked(glib::clone!(
            #[weak]
            window,
            move |_| window.close_all_tabs()
        ));
        overview.search.connect_search_changed(glib::clone!(
            #[weak]
            overview,
            move |_| overview.filter()
        ));
        overview.search.connect_activate(glib::clone!(
            #[weak]
            overview,
            move |_| overview.open_first()
        ));
        overview.search.connect_stop_search(glib::clone!(
            #[weak]
            overview,
            move |_| {
                overview.dialog.close();
            }
        ));
        // Keep the details current while it is open.
        glib::timeout_add_local(
            Duration::from_millis(700),
            glib::clone!(
                #[weak]
                overview,
                #[upgrade_or]
                glib::ControlFlow::Break,
                move || {
                    overview.refresh();
                    glib::ControlFlow::Continue
                }
            ),
        );
        overview.dialog.connect_closed(glib::clone!(
            #[weak]
            window,
            // Dropping it stops the refreshing.
            move |_| window.forget_overview()
        ));
        overview.refresh();
        overview.dialog.present(Some(window));
        overview.dialog.set_focus(Some(&overview.search));
        overview
    }

    fn pages(&self) -> Vec<(Window, adw::TabPage, String)> {
        let Some(window) = self.window.upgrade() else {
            return Vec::new();
        };
        let windows = window.app().windows_in_order();
        let many = windows.len() > 1;
        let mut found = Vec::new();
        for (at, owner) in windows.into_iter().enumerate() {
            let name = if many {
                format!("Window {}", at + 1)
            } else {
                String::new()
            };
            for page in owner.pages() {
                found.push((owner.clone(), page, name.clone()));
            }
        }
        found
    }

    pub fn refresh(self: &Rc<Self>) {
        let found = self.pages();
        // Rebuild only when tabs come or go, so focus is not lost.
        let same = {
            let rows = self.rows.borrow();
            rows.len() == found.len() && rows.iter().zip(&found).all(|(row, new)| row.page == new.1)
        };
        if !same {
            self.list.remove_all();
            let rows = found.iter().map(|(owner, page, _)| self.row(owner, page));
            self.rows.replace(rows.collect());
        }
        let window = self.window.upgrade();
        for (row, (owner, page, name)) in self.rows.borrow().iter().zip(&found) {
            let split = split_of(page);
            let folder = split.focused().folder().to_string_lossy().into_owned();
            let state = match split.finished() {
                Some(true) => "Command finished".into(),
                Some(false) => "Command failed".into(),
                None => state_of(&split.focused()),
            };
            let title = split.label();
            row.widget.set_title(&title);
            let sides = if split.is_divided() { "Split view" } else { "" };
            let details = [state.as_str(), sides, name.as_str()];
            let details: Vec<&str> = details.into_iter().filter(|d| !d.is_empty()).collect();
            row.widget
                .set_subtitle(&format!("{folder}\n{}", details.join("   ")));
            let current =
                window.as_ref() == Some(owner) && owner.current_page().as_ref() == Some(page);
            row.badge.set_visible(current);
            row.text
                .replace(format!("{title}\n{folder}\n{state}").to_lowercase());
        }
        self.count.set_text(&match found.len() {
            1 => "1 open tab".to_string(),
            many => format!("{many} open tabs"),
        });
        self.filter();
    }

    fn row(self: &Rc<Self>, owner: &Window, page: &adw::TabPage) -> Row {
        let widget = adw::ActionRow::builder()
            .activatable(true)
            .use_markup(false)
            .title_lines(1)
            .subtitle_lines(2)
            .build();
        let badge = label("Current", "keycap");
        badge.set_valign(gtk::Align::Center);
        let close = icon_button("window-close-symbolic", "Close this tab");
        close.add_css_class("row-close");
        close.connect_clicked(glib::clone!(
            #[weak(rename_to = overview)]
            self,
            #[weak]
            owner,
            #[weak]
            page,
            move |_| overview.close_one(&owner, &page)
        ));
        widget.add_suffix(&badge);
        widget.add_suffix(&close);
        widget.connect_activated(glib::clone!(
            #[weak(rename_to = overview)]
            self,
            #[weak]
            owner,
            #[weak]
            page,
            move |_| overview.open(&owner, &page)
        ));
        self.list.append(&widget);
        Row {
            widget,
            badge,
            owner: owner.clone(),
            page: page.clone(),
            text: RefCell::default(),
        }
    }

    fn filter(&self) {
        let wanted = self.search.text().to_lowercase();
        let wanted = wanted.trim();
        let mut shown = false;
        for row in self.rows.borrow().iter() {
            let matches = row.text.borrow().contains(wanted);
            row.widget.set_visible(matches);
            shown |= matches;
        }
        self.empty.set_visible(!shown);
        self.list.set_visible(shown);
    }

    /// The titles of the rows in view.
    pub fn shown_titles(&self) -> Vec<String> {
        let rows = self.rows.borrow();
        let shown = rows.iter().filter(|row| row.widget.is_visible());
        shown.map(|row| row.widget.title().into()).collect()
    }

    pub fn row_widget(&self, index: usize) -> Option<adw::ActionRow> {
        self.rows.borrow().get(index).map(|row| row.widget.clone())
    }

    fn open_first(&self) {
        let first = {
            let rows = self.rows.borrow();
            let first = rows.iter().find(|row| row.widget.is_visible());
            first.map(|row| (row.owner.clone(), row.page.clone()))
        };
        if let Some((owner, page)) = first {
            self.open(&owner, &page);
        }
    }

    fn open(&self, owner: &Window, page: &adw::TabPage) {
        self.dialog.force_close();
        owner.tab_view().set_selected_page(page);
        owner.present();
        split_of(page).focused().vte().grab_focus();
    }

    pub fn close_one(self: &Rc<Self>, owner: &Window, page: &adw::TabPage) {
        let here = self.window.upgrade().as_ref() == Some(owner);
        let busy = split_of(page).has_jobs();
        if !here && busy {
            // The question appears in the other window.
            self.dialog.force_close();
            owner.present();
        } else if here && owner.tab_view().n_pages() == 1 {
            // Its window goes with it.
            self.dialog.force_close();
        }
        owner.tab_view().close_page(page);
        self.refresh();
    }
}
