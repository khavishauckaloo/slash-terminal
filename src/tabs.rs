//! The tab bar and the terminals behind it.

use std::cell::{Cell, RefCell};
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use adw::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gio, glib};
use vte::prelude::*;

use crate::options::Environment;
use crate::split::Split;
use crate::store::{Layout, SavedTab, MAX_PANES};
use crate::terminal::{Event, Session};
use crate::theme::{self, Picture};
use crate::window::Window;

pub struct Tabs {
    pub view: adw::TabView,
    pub bar: adw::TabBar,
    pub font_scale: Cell<f64>,
    /// The tab last right-clicked.
    pub menu_page: RefCell<Option<adw::TabPage>>,
    /// Tabs with an open "Close this tab?" question.
    asking: RefCell<Vec<(adw::TabPage, adw::AlertDialog)>>,
}

impl Default for Tabs {
    fn default() -> Self {
        let view = adw::TabView::new();
        let bar = adw::TabBar::builder()
            .view(&view)
            .autohide(false)
            .expand_tabs(true)
            .hexpand(true)
            .build();
        Tabs {
            view,
            bar,
            font_scale: Cell::new(1.0),
            menu_page: RefCell::default(),
            asking: RefCell::default(),
        }
    }
}

/// The terminals of a tab.
pub fn split_of(page: &adw::TabPage) -> Split {
    page.child().downcast().expect("every tab holds a Split")
}

impl Window {
    pub fn tabs(&self) -> &Tabs {
        &self.imp().tabs
    }

    pub fn tab_view(&self) -> &adw::TabView {
        &self.tabs().view
    }

    pub(crate) fn connect_tabs(&self) {
        let view = self.tab_view();
        view.set_menu_model(Some(&crate::menu::tab_menu()));
        // The built-in shortcuts would take Ctrl+Home, Ctrl+End and others
        // away from programs running in the terminal.
        view.remove_shortcuts(adw::TabViewShortcuts::ALL_SHORTCUTS);
        view.connect_setup_menu(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |_, page| {
                if let Some(page) = page {
                    window.tabs().menu_page.replace(Some(page.clone()));
                }
            }
        ));
        // connect_create_window returns the view without keeping it alive.
        view.connect_closure(
            "create-window",
            false,
            glib::closure_local!(
                #[weak(rename_to = window)]
                self,
                #[upgrade_or_default]
                move |_: adw::TabView| Some(window.new_window_for_tab().tab_view().clone())
            ),
        );
        view.connect_close_page(glib::clone!(
            #[weak(rename_to = window)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_, page| {
                window.close_requested(page);
                glib::Propagation::Stop
            }
        ));
        view.connect_page_attached(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |_, _, _| window.remember()
        ));
        view.connect_page_detached(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |view, _, _| {
                if view.n_pages() == 0 {
                    window.last_tab_closed();
                } else {
                    window.remember();
                }
            }
        ));
        view.connect_page_reordered(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |_, _, _| window.remember()
        ));
        view.connect_selected_page_notify(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |_| window.tab_selected()
        ));
        view.connect_n_pages_notify(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |_| window.sync_tab_count()
        ));
    }

    // Looking at tabs

    pub fn pages(&self) -> Vec<adw::TabPage> {
        let view = self.tab_view();
        (0..view.n_pages()).map(|at| view.nth_page(at)).collect()
    }

    pub fn splits(&self) -> Vec<Split> {
        self.pages().iter().map(split_of).collect()
    }

    pub fn sessions(&self) -> Vec<Session> {
        self.splits().iter().flat_map(Split::panes).collect()
    }

    pub fn current_page(&self) -> Option<adw::TabPage> {
        self.tab_view().selected_page()
    }

    pub fn current_split(&self) -> Option<Split> {
        self.current_page().as_ref().map(split_of)
    }

    /// The terminal with the keyboard.
    pub fn current(&self) -> Option<Session> {
        self.current_split().map(|split| split.focused())
    }

    /// The tab a terminal is in, if it is in this window.
    fn page_of(&self, split: &Split) -> Option<adw::TabPage> {
        self.pages()
            .into_iter()
            .find(|page| &page.child() == split.upcast_ref::<gtk::Widget>())
    }

    /// The right-clicked tab if it is still here, else the selected one.
    pub fn target_page(&self) -> Option<adw::TabPage> {
        let clicked = self.tabs().menu_page.borrow().clone();
        clicked
            .filter(|page| self.pages().contains(page))
            .or_else(|| self.current_page())
    }

    // Opening

    fn new_session(
        &self,
        environment: &Environment,
        folder: Option<&Path>,
        command: Option<Vec<OsString>>,
    ) -> Session {
        let session = Session::new(environment, folder, command);
        session.vte().set_font_scale(self.tabs().font_scale.get());
        session
    }

    /// Open a tab. Without a folder it opens where the current one is.
    pub fn open_tab(
        &self,
        environment: &Environment,
        folder: Option<PathBuf>,
        command: Option<Vec<OsString>>,
        title: &str,
    ) -> Session {
        let folder = folder.or_else(|| self.current().map(|current| current.folder()));
        let session = self.new_session(environment, folder.as_deref(), command);
        let page = self.tab_view().append(&Split::new(&session, title));
        page.set_title(if title.is_empty() { "~" } else { title });
        self.tab_view().set_selected_page(&page);
        session.vte().grab_focus();
        session
    }

    /// Open a tab running a particular shell.
    pub fn open_shell_tab(&self, shell: PathBuf) -> Session {
        let folder = self.current().map(|current| current.folder());
        let session = Session::with_shell(&self.environment(), folder.as_deref(), shell);
        session.vte().set_font_scale(self.tabs().font_scale.get());
        let page = self.tab_view().append(&Split::new(&session, ""));
        page.set_title("~");
        self.tab_view().set_selected_page(&page);
        session.vte().grab_focus();
        session
    }

    /// Split the current terminal. None if the tab is full.
    pub fn split_tab(
        &self,
        environment: &Environment,
        folder: Option<PathBuf>,
        vertical: bool,
        command: Option<Vec<OsString>>,
    ) -> Option<Session> {
        let split = self.current_split()?;
        if split.panes().len() >= MAX_PANES {
            return None;
        }
        let folder = folder.unwrap_or_else(|| split.focused().folder());
        let session = self.new_session(environment, Some(&folder), command);
        split.add(&session, vertical);
        self.remember();
        Some(session)
    }

    /// Open a tab as it was saved: folders, panes, title and pin.
    pub fn open_saved(&self, environment: &Environment, tab: &SavedTab) {
        let folder = tab.layout.first().to_path_buf();
        let session = self.open_tab(environment, Some(folder), None, &tab.title);
        let Some(split) = self.current_split() else {
            return;
        };
        self.build(environment, &split, &tab.layout, &session);
        let panes = split.panes();
        split.focus_pane(&panes[tab.focused.min(panes.len() - 1)]);
        if tab.pinned {
            if let Some(page) = self.page_of(&split) {
                self.toggle_pinned(&page);
            }
        }
    }

    fn build(&self, environment: &Environment, split: &Split, layout: &Layout, pane: &Session) {
        if let Layout::Split { vertical, halves } = layout {
            let (first, second) = &**halves;
            split.focus_pane(pane);
            let folder = second.first().to_path_buf();
            let other = self.split_tab(environment, Some(folder), *vertical, None);
            self.build(environment, split, first, pane);
            if let Some(other) = other {
                self.build(environment, split, second, &other);
            }
        }
    }

    // Moving around

    /// Go to the pane before or after this one.
    pub fn step_pane(&self, forward: bool) {
        if let Some(split) = self.current_split() {
            let at = split.focused_index();
            let next = if forward {
                Some(at + 1)
            } else {
                at.checked_sub(1)
            };
            if let Some(pane) = next.and_then(|at| split.panes().get(at).cloned()) {
                split.focus_pane(&pane);
            }
        }
    }

    /// Go to the next or previous tab, round and round.
    pub fn step_tab(&self, offset: i32) {
        if let Some(page) = self.current_page() {
            let view = self.tab_view();
            let at = (view.page_position(&page) + offset).rem_euclid(view.n_pages());
            view.set_selected_page(&view.nth_page(at));
        }
    }

    pub fn select_tab(&self, index: i32) {
        let view = self.tab_view();
        if (0..view.n_pages()).contains(&index) {
            view.set_selected_page(&view.nth_page(index));
        }
    }

    pub fn reorder_tab(&self, back: bool) {
        if let Some(page) = self.current_page() {
            if back {
                self.tab_view().reorder_backward(&page);
            } else {
                self.tab_view().reorder_forward(&page);
            }
        }
    }

    /// Scroll the tab bar to the selected tab.
    ///
    /// The bar only scrolls when the selection changes, so change it and back.
    pub fn reveal_tab(&self) {
        let view = self.tab_view();
        let count = view.n_pages();
        if let Some(page) = self.current_page().filter(|_| count > 1) {
            let other = view.nth_page((view.page_position(&page) + 1) % count);
            self.imp().revealing.set(true);
            view.set_selected_page(&other);
            self.imp().revealing.set(false);
            view.set_selected_page(&page);
        }
    }

    pub fn toggle_pinned(&self, page: &adw::TabPage) -> bool {
        let pinned = !page.is_pinned();
        self.tab_view().set_page_pinned(page, pinned);
        update_icon(page);
        self.remember();
        pinned
    }

    pub fn set_font_scale(&self, scale: f64) -> f64 {
        let scale = ((scale * 100.0).round() / 100.0).clamp(0.5, 3.0);
        self.tabs().font_scale.set(scale);
        for session in self.sessions() {
            session.vte().set_font_scale(scale);
        }
        scale
    }

    /// A title chosen by the user. Empty goes back to the automatic one.
    pub fn set_tab_title(&self, page: &adw::TabPage, title: &str) {
        split_of(page).set_custom_title(title);
        self.update_page(page);
    }

    /// Put a dot on a tab whose command ended while it was not in view.
    pub(crate) fn note_finished(&self, split: &Split, ok: bool) {
        if let Some(page) = self.page_of(split) {
            if self.current_page().as_ref() != Some(&page) {
                split.set_finished(Some(ok));
                update_icon(&page);
            }
        }
    }

    // Closing

    /// Close the focused pane. False if the tab is not split.
    pub fn close_pane(&self) -> bool {
        let Some(split) = self.current_split().filter(Split::is_divided) else {
            return false;
        };
        let session = split.focused();
        let close = glib::clone!(
            #[weak(rename_to = window)]
            self,
            #[weak]
            split,
            #[weak]
            session,
            move || {
                if !split.is_closed() {
                    split.close_pane(&session);
                    window.remember();
                }
            }
        );
        if session.has_jobs() {
            let body = still_running(session.running_command());
            self.confirm("Close this pane?", &body, "Close", false, close, || {});
        } else {
            close();
        }
        true
    }

    pub fn close_current_tab(&self) {
        if let Some(page) = self.current_page() {
            self.tab_view().close_page(&page);
        }
    }

    pub fn close_other_tabs(&self, keep: &adw::TabPage) {
        for page in self.pages().iter().filter(|page| *page != keep) {
            let split = split_of(page);
            self.record_closed(&split);
            split.close();
            self.tab_view().close_page(page);
        }
    }

    pub fn close_every_split(&self) {
        for split in self.splits() {
            split.close();
        }
    }

    /// Keep what is needed to open the tab again.
    fn record_closed(&self, split: &Split) {
        if !split.is_closed() {
            self.app().remember_closed(SavedTab {
                title: split.custom_title(),
                layout: split.layout(),
                pinned: false,
                focused: 0,
            });
        }
    }

    fn finish_closing(&self, page: &adw::TabPage) {
        let split = split_of(page);
        self.record_closed(&split);
        split.close();
        self.tab_view().close_page_finish(page, true);
    }

    fn take_question(&self, page: &adw::TabPage) -> Option<adw::AlertDialog> {
        let mut asking = self.tabs().asking.borrow_mut();
        let at = asking.iter().position(|(asked, _)| asked == page)?;
        Some(asking.remove(at).1)
    }

    fn close_requested(&self, page: &adw::TabPage) {
        let split = split_of(page);
        if split.is_closed() || !split.has_jobs() {
            return self.finish_closing(page);
        }
        let yes = glib::clone!(
            #[weak(rename_to = window)]
            self,
            #[weak]
            page,
            move || {
                if window.take_question(&page).is_some() {
                    window.finish_closing(&page);
                }
            }
        );
        let no = glib::clone!(
            #[weak(rename_to = window)]
            self,
            #[weak]
            page,
            move || {
                if window.take_question(&page).is_some() {
                    window.tab_view().close_page_finish(&page, false);
                }
            }
        );
        let body = still_running(split.running_command());
        let dialog = self.confirm("Close this tab?", &body, "Close", false, yes, no);
        let question = (page.clone(), dialog);
        self.tabs().asking.borrow_mut().push(question);
    }

    /// A shell has ended.
    fn shell_exited(&self, split: &Split, session: &Session) {
        let Some(page) = self.page_of(split) else {
            return;
        };
        if split.is_divided() {
            split.close_pane(session);
            self.remember();
            return;
        }
        self.record_closed(split);
        session.close();
        match self.take_question(&page) {
            None => self.tab_view().close_page(&page),
            Some(dialog) => {
                // It ended while we were asking about it.
                dialog.force_close();
                self.tab_view().close_page_finish(&page, true);
            }
        }
    }

    // What the terminals report

    pub fn on_terminal_event(&self, split: &Split, session: &Session, event: Event) {
        match event {
            Event::Changed => {
                if let Some(page) = self.page_of(split) {
                    self.update_page(&page);
                }
            }
            Event::Exited => self.shell_exited(split, session),
            Event::CommandFinished { ok, seconds } => {
                self.command_finished(split, session, ok, seconds);
            }
            Event::Zoom(step) => {
                self.set_zoom(self.tabs().font_scale.get() + 0.1 * f64::from(step));
            }
            Event::PasteRequest(selection) => self.paste(selection),
            Event::Typed(_) => {}
        }
    }

    /// Show a tab's title, folder and markers as they are now.
    fn update_page(&self, page: &adw::TabPage) {
        let split = split_of(page);
        let pane = split.focused();
        let label = split.label();
        if page.title() != label {
            page.set_title(&label);
        }
        page.set_tooltip(&glib::markup_escape_text(&pane.folder().to_string_lossy()));
        pane.look_who_is_in_front();
        let (icon, tip) = if pane.is_read_only() {
            ("changes-prevent-symbolic", "Read-only".to_string())
        } else if pane.is_root() {
            ("security-high-symbolic", "Running as administrator".into())
        } else if let Some(host) = pane.ssh_host() {
            ("network-server-symbolic", format!("On {host}"))
        } else {
            ("", String::new())
        };
        let icon = (!icon.is_empty()).then(|| gio::ThemedIcon::new(icon));
        if page.indicator_icon().is_some() || icon.is_some() {
            page.set_indicator_icon(icon.as_ref());
            page.set_indicator_tooltip(&tip);
        }
        if self.current_page().as_ref() == Some(page) {
            self.current_changed();
            self.output_changed();
        }
        self.remember();
    }

    fn tab_selected(&self) {
        if self.imp().revealing.get() {
            return;
        }
        if let Some(page) = self.current_page() {
            split_of(&page).set_finished(None);
            update_icon(&page);
            split_of(&page).focused().vte().grab_focus();
            self.current_changed();
            self.remember();
        }
        self.follow_tab_with_search();
    }
}

fn still_running(program: Option<String>) -> String {
    let program = program.unwrap_or_else(|| "A background job".into());
    format!("{program} is still running and will be ended.")
}

/// A status dot comes first; a pinned tab always needs some icon.
fn update_icon(page: &adw::TabPage) {
    let picture = match split_of(page).finished() {
        Some(true) => Some(Picture::Finished),
        Some(false) => Some(Picture::Failed),
        None if page.is_pinned() => Some(Picture::Pin),
        None => None,
    };
    page.set_icon(picture.and_then(theme::picture).as_ref());
}
