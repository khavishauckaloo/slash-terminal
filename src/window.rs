//! A window: header, tabs, find bar and the questions it asks.

use std::cell::{Cell, OnceCell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::{gdk, gio, glib, pango};

use crate::app::Application;
use crate::options::Environment;
use crate::overview::Overview;
use crate::palette::Palette;
use crate::pickers::FindAll;
use crate::store::{SavedTab, SavedWindow};
use crate::system::{self, Effect};
use crate::tabs::{split_of, Tabs};
use crate::terminal::Session;
use crate::theme::{self, icon_button, name_widget, Picture};
use crate::timer::Timer;
use crate::{identity, menu, notice::Notice, search::SearchBar, split::Split};

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Window {
        pub environment: RefCell<Rc<Environment>>,
        /// Whether these tabs are remembered.
        pub persist: Cell<bool>,
        pub force_close: Cell<bool>,
        pub question: RefCell<Option<adw::AlertDialog>>,

        pub tabs: Tabs,
        pub search: SearchBar,
        pub notice: Notice,
        pub banner: adw::Banner,
        pub header: OnceCell<gtk::WindowHandle>,
        /// The title shown instead of the tab bar when there is one tab.
        pub single: gtk::Box,
        pub single_label: gtk::Label,
        pub lock: gtk::Image,
        pub zoom_label: gtk::Label,
        pub zoom_section: OnceCell<gio::Menu>,

        pub revealing: Cell<bool>,
        pub resize_timer: Timer,
        pub focus_timer: Timer,

        // Open dialogs, kept so that their buttons keep working
        pub palette: RefCell<Option<Rc<Palette>>>,
        pub overview: RefCell<Option<Rc<Overview>>>,
        pub find_all: RefCell<Option<Rc<FindAll>>>,
        pub shell_dialog: RefCell<Option<Rc<crate::shell_dialog::ShellDialog>>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Window {
        const NAME: &'static str = "XorezWindow";
        type Type = super::Window;
        type ParentType = adw::ApplicationWindow;
    }

    impl ObjectImpl for Window {}
    impl WidgetImpl for Window {}
    impl WindowImpl for Window {}
    impl ApplicationWindowImpl for Window {}
    impl AdwApplicationWindowImpl for Window {}
}

glib::wrapper! {
    pub struct Window(ObjectSubclass<imp::Window>)
        @extends adw::ApplicationWindow, gtk::ApplicationWindow, gtk::Window, gtk::Widget,
        @implements gio::ActionGroup, gio::ActionMap, gtk::Accessible, gtk::Buildable,
            gtk::ConstraintTarget, gtk::Native, gtk::Root, gtk::ShortcutManager;
}

/// "3 min 5 s"
pub fn duration(seconds: f64) -> String {
    let seconds = seconds.round() as u64;
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    match (hours, minutes) {
        (0, 0) => format!("{seconds} s"),
        (0, _) => format!("{minutes} min {seconds} s"),
        _ => format!("{hours} h {minutes} min"),
    }
}

impl Window {
    pub fn new(app: &Application, environment: Rc<Environment>, persist: bool) -> Self {
        let window: Self = glib::Object::builder()
            .property("application", app)
            .property("title", identity::NAME)
            .property("default-width", 940)
            .property("default-height", 600)
            .build();
        window.set_size_request(560, 300);
        window.add_css_class("xorez");
        let imp = window.imp();
        imp.environment.replace(environment);
        imp.persist.set(persist);

        window.connect_tabs();
        window.connect_search();
        window.build_header();

        imp.banner
            .set_title(&format!("{} was updated", identity::NAME));
        imp.banner.set_button_label(Some("Restart"));
        imp.banner.connect_button_clicked(glib::clone!(
            #[weak]
            window,
            move |_| window.app().restart(&window)
        ));

        let content = gtk::Overlay::new();
        content.set_child(Some(&imp.tabs.view));
        content.add_overlay(&imp.notice.widget);
        let view = adw::ToolbarView::new();
        view.add_top_bar(window.header());
        view.add_top_bar(&imp.banner);
        view.add_top_bar(&imp.search.widget);
        view.set_content(Some(&content));
        window.set_content(Some(&view));

        window.add_window_actions();
        window.connect_window();
        window.sync_actions();
        window
    }

    fn connect_window(&self) {
        self.connect_visible_dialog_notify(|window| {
            window.sync_actions();
            window.keep_focus_on_terminal();
        });
        self.connect_focus_widget_notify(|window| window.keep_focus_on_terminal());
        self.connect_default_width_notify(|window| window.resized());
        self.connect_maximized_notify(|window| window.resized());
        self.connect_fullscreened_notify(|window| window.resized());
        self.connect_close_request(|window| {
            if window.may_close() {
                window.app().window_closing(window);
                window.close_every_split();
                glib::Propagation::Proceed
            } else {
                glib::Propagation::Stop
            }
        });
    }

    pub fn app(&self) -> Application {
        Application::get()
    }

    pub fn environment(&self) -> Rc<Environment> {
        self.imp().environment.borrow().clone()
    }

    pub fn is_remembered(&self) -> bool {
        self.imp().persist.get()
    }

    pub fn notice(&self, text: &str) {
        self.imp().notice.show(text);
    }

    pub fn header(&self) -> &gtk::WindowHandle {
        self.imp().header.get().expect("made in new()")
    }

    /// The message last shown.
    pub fn last_notice(&self) -> String {
        self.imp().notice.text()
    }

    /// The palette last opened.
    pub fn palette(&self) -> Option<Rc<Palette>> {
        self.imp().palette.borrow().clone()
    }

    pub fn overview(&self) -> Option<Rc<Overview>> {
        self.imp().overview.borrow().clone()
    }

    pub fn finder(&self) -> Option<Rc<FindAll>> {
        self.imp().find_all.borrow().clone()
    }

    /// The shell dialog last opened.
    pub fn shell_dialog(&self) -> Option<Rc<crate::shell_dialog::ShellDialog>> {
        self.imp().shell_dialog.borrow().clone()
    }

    /// "120%", as the menu shows it.
    pub fn zoom_text(&self) -> String {
        self.imp().zoom_label.text().into()
    }

    /// "Full Screen" or "Exit Full Screen", as the menu shows it.
    pub fn full_screen_text(&self) -> Option<String> {
        let section = self.imp().zoom_section.get()?;
        let label = section.item_attribute_value(section.n_items() - 1, "label", None)?;
        label.get()
    }

    pub fn shows_title(&self) -> bool {
        self.imp().single.is_visible()
    }

    pub fn shows_lock(&self) -> bool {
        self.imp().lock.is_visible()
    }

    pub fn shows_update_banner(&self) -> bool {
        self.imp().banner.is_revealed()
    }

    pub fn show_update_banner(&self, shown: bool) {
        self.imp().banner.set_revealed(shown);
    }

    pub(crate) fn forget_overview(&self) {
        self.imp().overview.take();
    }

    pub fn has_dialog(&self) -> bool {
        self.visible_dialog().is_some()
    }

    // The header

    fn build_header(&self) {
        let imp = self.imp();
        let mark = gtk::Image::from_paintable(theme::picture(Picture::App).as_ref());
        mark.set_pixel_size(28);
        mark.add_css_class("app-mark");

        // With one tab there is nothing to reorder, so its title is an ordinary
        // part of the header and dragging it moves the window.
        let single = &imp.single;
        single.set_hexpand(true);
        single.set_valign(gtk::Align::Center);
        single.add_css_class("single-tab");
        imp.lock.set_icon_name(Some("changes-prevent-symbolic"));
        imp.lock.set_tooltip_text(Some("Read-only"));
        imp.lock.set_visible(false);
        imp.single_label.set_text("~");
        imp.single_label.set_hexpand(true);
        imp.single_label.set_ellipsize(pango::EllipsizeMode::Middle);
        single.append(&imp.lock);
        single.append(&imp.single_label);
        imp.tabs.bar.set_visible(false);
        self.add_title_gestures();

        // Space that always stays free for dragging when there are many tabs.
        let grip = gtk::Box::builder()
            .width_request(56)
            .tooltip_text("Drag to move the window")
            .build();
        let new_tab = icon_button("list-add-symbolic", "New tab (Ctrl+Shift+T)");
        new_tab.set_action_name(Some("win.new-tab"));
        let all_tabs = icon_button("view-list-symbolic", "All tabs (Ctrl+Shift+O)");
        all_tabs.set_action_name(Some("win.all-tabs"));

        let (model, zoom_section) = menu::main_menu();
        let popover = gtk::PopoverMenu::from_model(Some(&model));
        popover.add_child(&self.zoom_row(), "zoom");
        let _ = imp.zoom_section.set(zoom_section);
        let menu_button = gtk::MenuButton::builder()
            .icon_name("open-menu-symbolic")
            .tooltip_text("Menu")
            .popover(&popover)
            .valign(gtk::Align::Center)
            .build();
        name_widget(&menu_button, "Menu");
        let controls = gtk::WindowControls::builder()
            .side(gtk::PackType::End)
            .decoration_layout(":minimize,maximize,close")
            .valign(gtk::Align::Center)
            .build();
        self.connect_fullscreened_notify(glib::clone!(
            #[weak]
            controls,
            move |window| {
                let full = window.is_fullscreen();
                controls.set_visible(!full);
                if let Some(section) = window.imp().zoom_section.get() {
                    menu::show_fullscreen_state(section, full);
                }
            }
        ));

        let row = gtk::Box::builder().spacing(4).build();
        row.add_css_class("xorez-header");
        row.append(&mark);
        row.append(single);
        row.append(&imp.tabs.bar);
        row.append(&grip);
        row.append(&new_tab);
        row.append(&all_tabs);
        row.append(&menu_button);
        row.append(&controls);
        // Drag to move, double-click to maximise
        let handle = gtk::WindowHandle::builder().child(&row).build();
        let _ = imp.header.set(handle);
    }

    fn add_title_gestures(&self) {
        let imp = self.imp();
        let popover = gtk::PopoverMenu::from_model(Some(&menu::tab_menu()));
        popover.set_parent(&imp.single);
        popover.set_has_arrow(false);
        imp.single.connect_destroy(glib::clone!(
            #[weak]
            popover,
            move |_| popover.unparent()
        ));

        let right = gtk::GestureClick::builder()
            .button(gdk::BUTTON_SECONDARY)
            .build();
        right.connect_pressed(glib::clone!(
            #[weak(rename_to = window)]
            self,
            #[weak]
            popover,
            move |gesture, _, x, y| {
                gesture.set_state(gtk::EventSequenceState::Claimed);
                window.tabs().menu_page.replace(window.current_page());
                let spot = gdk::Rectangle::new(x as i32, y as i32, 1, 1);
                popover.set_pointing_to(Some(&spot));
                popover.popup();
            }
        ));
        imp.single.add_controller(right);

        let widgets: [&gtk::Widget; 2] = [imp.single.upcast_ref(), imp.tabs.bar.upcast_ref()];
        for widget in widgets {
            let double = gtk::GestureClick::builder()
                .button(gdk::BUTTON_PRIMARY)
                .propagation_phase(gtk::PropagationPhase::Capture)
                .build();
            double.connect_pressed(glib::clone!(
                #[weak(rename_to = window)]
                self,
                move |gesture, presses, _, _| {
                    if presses == 2 {
                        // Stops the header from maximising instead
                        gesture.set_state(gtk::EventSequenceState::Claimed);
                        window.rename_tab(window.current_page());
                    }
                }
            ));
            widget.add_controller(double);
        }
    }

    fn zoom_row(&self) -> gtk::Box {
        let row = gtk::Box::builder().spacing(4).build();
        row.add_css_class("zoom-row");
        let title = gtk::Label::builder()
            .label("Zoom")
            .xalign(0.0)
            .hexpand(true)
            .build();
        let step = |icon: &str, tip: &str, action: &str| {
            let button = icon_button(icon, tip);
            button.set_valign(gtk::Align::Fill);
            button.set_action_name(Some(action));
            button
        };
        let value = &self.imp().zoom_label;
        value.set_text("100%");
        value.set_width_chars(5);
        let reset = gtk::Button::builder()
            .child(value)
            .action_name("win.zoom-reset")
            .tooltip_text("Reset zoom (Ctrl+Shift+0)")
            .build();
        reset.add_css_class("zoom-value");
        row.append(&title);
        row.append(&step(
            "zoom-out-symbolic",
            "Zoom out (Ctrl+Shift+-)",
            "win.zoom-out",
        ));
        row.append(&reset);
        row.append(&step(
            "zoom-in-symbolic",
            "Zoom in (Ctrl+Shift++)",
            "win.zoom-in",
        ));
        row
    }

    fn show_zoom(&self, scale: f64) -> String {
        let scale = self.set_font_scale(scale);
        let percent = format!("{}%", (scale * 100.0).round());
        self.imp().zoom_label.set_text(&percent);
        percent
    }

    pub fn set_zoom(&self, scale: f64) {
        let percent = self.show_zoom(scale);
        self.notice(&format!("Zoom {percent}"));
    }

    pub fn reset_zoom(&self) {
        self.show_zoom(1.0);
        self.notice("Zoom reset to 100%");
    }

    pub(crate) fn sync_tab_count(&self) {
        let many = self.tab_view().n_pages() > 1;
        self.tabs().bar.set_visible(many);
        self.imp().single.set_visible(!many);
    }

    // Keeping up with the terminals

    /// The tab in view, its title or its folder is different now.
    pub(crate) fn current_changed(&self) {
        self.sync_actions();
        self.sync_broadcast();
        self.follow_pane_with_search();
        let Some(page) = self.current_page() else {
            return;
        };
        let title = page.title();
        let imp = self.imp();
        if imp.single_label.text() != title {
            imp.single_label.set_text(&title);
        }
        let folder = split_of(&page).focused().folder();
        imp.single.set_tooltip_text(Some(&folder.to_string_lossy()));
        self.sync_read_only();
        let title = format!("{title} - {}", identity::NAME);
        if self.title().as_deref() != Some(title.as_str()) {
            self.set_title(Some(&title));
        }
    }

    pub(crate) fn output_changed(&self) {
        if self.is_searching() {
            self.update_search_count();
        }
    }

    pub(crate) fn command_finished(
        &self,
        split: &Split,
        session: &Session,
        ok: bool,
        seconds: f64,
    ) {
        self.note_finished(split, ok);
        let code = session.last_status();
        let long = seconds >= system::long_command();
        let in_view = self.current_split().as_ref() == Some(split);
        // 130 is Ctrl+C: the user knows
        if in_view && (long || !matches!(code, 0 | 130)) {
            let what = match code {
                0 => "Finished".to_string(),
                code => format!("Exit {code}"),
            };
            self.notice(&format!("{what} after {}", duration(seconds)));
        }
        if !long || (in_view && system::is_looking_at(self.upcast_ref())) {
            return;
        }
        let mut body = format!("{}, after {}", split.label(), duration(seconds));
        if code != 0 {
            body += &format!(", exit {code}");
        }
        let title = if ok {
            "Command finished"
        } else {
            "Command failed"
        };
        system::perform(
            Effect::Notify {
                id: format!("command-{}", session.number()),
                title: title.into(),
                body,
                terminal: session.number(),
            },
            Some(self.upcast_ref()),
        );
    }

    /// Bring the terminal with this number to the front.
    pub fn show_session(&self, number: u32) -> bool {
        for page in self.pages() {
            let split = split_of(&page);
            let pane = split.panes().into_iter().find(|p| p.number() == number);
            if let Some(pane) = pane {
                self.tab_view().set_selected_page(&page);
                self.present();
                split.focus_pane(&pane);
                return true;
            }
        }
        false
    }

    /// What is needed to open these tabs again.
    pub fn snapshot(&self) -> SavedWindow {
        let tabs = self.pages().into_iter().filter_map(|page| {
            let split = split_of(&page);
            (!split.is_closed()).then(|| SavedTab {
                title: split.custom_title(),
                layout: split.layout(),
                pinned: page.is_pinned(),
                focused: split.focused_index(),
            })
        });
        let selected = self
            .current_page()
            .map_or(0, |page| self.tab_view().page_position(&page));
        let (width, height) = self.default_size();
        SavedWindow {
            tabs: tabs.collect(),
            selected: usize::try_from(selected).unwrap_or(0),
            width,
            height,
        }
    }

    pub(crate) fn remember(&self) {
        if self.is_remembered() && !self.imp().force_close.get() {
            self.app().schedule_save();
        }
    }

    /// Closing a menu or dialog leaves focus on the button or tab that opened
    /// it, where typing goes nowhere. Hand it back to the terminal.
    fn keep_focus_on_terminal(&self) {
        let give_back = glib::clone!(
            #[weak(rename_to = window)]
            self,
            move || {
                if window.has_dialog() || window.imp().force_close.get() {
                    return;
                }
                let stray = match GtkWindowExt::focus(&window) {
                    None => true,
                    Some(widget) => {
                        widget.is_ancestor(window.header())
                            && widget.ancestor(gtk::Popover::static_type()).is_none()
                    }
                };
                if let Some(session) = window.current().filter(|_| stray) {
                    session.vte().grab_focus();
                }
            }
        );
        self.imp().focus_timer.start(60, give_back);
    }

    fn resized(&self) {
        self.imp().resize_timer.start(
            250,
            glib::clone!(
                #[weak(rename_to = window)]
                self,
                move || window.reveal_tab()
            ),
        );
        self.remember();
    }

    // Questions and messages

    /// Ask something with two answers. Cancel, Escape and closing mean no.
    pub fn confirm(
        &self,
        heading: &str,
        body: &str,
        label: &str,
        destructive: bool,
        yes: impl FnOnce() + 'static,
        no: impl FnOnce() + 'static,
    ) -> adw::AlertDialog {
        let dialog = adw::AlertDialog::new(Some(heading), Some(body));
        dialog.add_response("cancel", "Cancel");
        dialog.add_response("yes", label);
        dialog.set_response_appearance(
            "yes",
            if destructive {
                adw::ResponseAppearance::Destructive
            } else {
                adw::ResponseAppearance::Suggested
            },
        );
        dialog.set_default_response(Some("cancel"));
        dialog.set_close_response("cancel");
        let answers = Cell::new(Some((yes, no)));
        dialog.connect_response(None, move |_, response| {
            if let Some((yes, no)) = answers.take() {
                if response == "yes" {
                    yes();
                } else {
                    no();
                }
            }
        });
        dialog.present(Some(self));
        dialog
    }

    /// Ask before closing something. Only one such question at a time, however
    /// often the close button or shortcut is used.
    pub fn ask_to_close(
        &self,
        heading: &str,
        body: &str,
        label: &str,
        yes: impl FnOnce() + 'static,
    ) {
        if self.imp().question.borrow().is_some() {
            return;
        }
        let done = glib::clone!(
            #[weak(rename_to = window)]
            self,
            move || {
                window.imp().question.take();
            }
        );
        let also_done = done.clone();
        let accepted = move || {
            done();
            yes();
        };
        let dialog = self.confirm(heading, body, label, false, accepted, also_done);
        self.imp().question.replace(Some(dialog));
    }

    pub fn message(&self, heading: &str, body: &str, then: impl FnOnce() + 'static) {
        let dialog = adw::AlertDialog::new(Some(heading), Some(body));
        dialog.add_response("ok", "OK");
        dialog.set_close_response("ok");
        let then = Cell::new(Some(then));
        dialog.connect_response(None, move |_, _| {
            if let Some(then) = then.take() {
                then();
            }
        });
        dialog.present(Some(self));
    }

    /// Ask for a line of text.
    pub fn ask_text(
        &self,
        question: &TextQuestion,
        then: impl FnOnce(&Window, String) + 'static,
    ) -> adw::AlertDialog {
        let entry = gtk::Entry::builder()
            .text(question.text)
            .placeholder_text(question.placeholder)
            .max_length(question.limit)
            .activates_default(true)
            .build();
        name_widget(&entry, question.placeholder);
        let dialog = adw::AlertDialog::new(Some(question.heading), Some(question.body));
        dialog.set_extra_child(Some(&entry));
        dialog.add_response("cancel", "Cancel");
        dialog.add_response("save", "Save");
        dialog.set_response_appearance("save", adw::ResponseAppearance::Suggested);
        dialog.set_default_response(Some("save"));
        dialog.set_close_response("cancel");
        let then = Cell::new(Some(then));
        dialog.connect_response(
            None,
            glib::clone!(
                #[weak(rename_to = window)]
                self,
                #[weak]
                entry,
                move |_, response| {
                    if let Some(then) = then.take().filter(|_| response == "save") {
                        then(&window, entry.text().trim().to_string());
                    }
                }
            ),
        );
        dialog.present(Some(self));
        AdwDialogExt::set_focus(&dialog, Some(&entry));
        dialog
    }

    // Closing

    /// How many tabs run something besides an idle shell.
    pub fn busy_count(&self) -> usize {
        self.splits()
            .iter()
            .filter(|split| split.has_jobs())
            .count()
    }

    fn may_close(&self) -> bool {
        if self.imp().force_close.get() {
            return true;
        }
        let busy = self.busy_count();
        let count = self.tab_view().n_pages();
        let body = match (busy, count) {
            (0, 0 | 1) => return true,
            (0, count) => format!("{count} tabs are open."),
            (1, _) => "1 tab has a running process that will be ended.".into(),
            (busy, _) => format!("{busy} tabs have a running process that will be ended."),
        };
        self.ask_to_close(
            "Close this window?",
            &body,
            "Close",
            glib::clone!(
                #[weak(rename_to = window)]
                self,
                move || {
                    // Remember the tabs before ending them.
                    window.app().window_closing(&window);
                    window.destroy_now();
                }
            ),
        );
        false
    }

    /// Close without asking.
    pub fn destroy_now(&self) {
        let imp = self.imp();
        imp.force_close.set(true);
        imp.notice.cancel();
        imp.focus_timer.cancel();
        imp.resize_timer.cancel();
        self.close_every_split();
        self.destroy();
        self.app().schedule_save();
    }

    pub(crate) fn last_tab_closed(&self) {
        self.imp().force_close.set(true);
        // Let the tab view finish its own signal before the window goes away.
        glib::idle_add_local_once(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move || window.close()
        ));
    }

    pub(crate) fn new_window_for_tab(&self) -> Window {
        let window = self
            .app()
            .make_window(self.environment(), self.is_remembered());
        window.present();
        window
    }
}

/// What `ask_text` shows.
pub struct TextQuestion<'a> {
    pub heading: &'a str,
    pub body: &'a str,
    pub text: &'a str,
    pub placeholder: &'a str,
    pub limit: i32,
}
