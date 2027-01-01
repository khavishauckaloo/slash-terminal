//! What the menus, keys and palette can do in a window.

use std::path::Path;
use std::rc::Rc;

use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::{gio, glib, pango};
use vte::prelude::*;

use crate::overview::Overview;
use crate::palette::{Entry, Palette, Run};
use crate::pickers::{self, FindAll};
use crate::shell_dialog::ShellDialog;
use crate::system::{self, Effect};
use crate::tabs::split_of;
use crate::terminal::is_full_screen;
use crate::theme::label;
use crate::uninstall::{Kind, Outcome};
use crate::window::{TextQuestion, Window};
use crate::{defaultterm, identity, paste, releases, shells, shortcuts, userdata};

type Action = (&'static str, fn(&Window));

const ACTIONS: &[Action] = &[
    // Tabs
    ("new-tab", |w| {
        w.open_tab(&w.environment(), None, None, "");
    }),
    ("close-tab", Window::close_current_tab),
    ("next-tab", |w| w.step_tab(1)),
    ("previous-tab", |w| w.step_tab(-1)),
    ("reopen-tab", Window::reopen_tab),
    ("all-tabs", Window::show_all_tabs),
    ("set-title", |w| w.rename_tab(w.current_page())),
    ("move-tab", |w| w.move_tab(w.current_page())),
    ("close-others", |w| w.close_others(w.current_page())),
    ("duplicate-tab", |w| w.duplicate_tab(w.current_page())),
    ("pin-tab", |w| w.pin_tab(w.current_page())),
    ("move-tab-left", |w| w.reorder_tab(true)),
    ("move-tab-right", |w| w.reorder_tab(false)),
    ("save-group", Window::save_group),
    // The right-clicked tab
    ("tab-rename", |w| w.rename_tab(w.target_page())),
    ("tab-move", |w| w.move_tab(w.target_page())),
    ("tab-duplicate", |w| w.duplicate_tab(w.target_page())),
    ("tab-pin", |w| w.pin_tab(w.target_page())),
    ("tab-close-others", |w| w.close_others(w.target_page())),
    ("tab-close", |w| {
        if let Some(page) = w.target_page() {
            w.tab_view().close_page(&page);
        }
    }),
    // Panes
    ("split", |w| w.split_view(false)),
    ("split-down", |w| w.split_view(true)),
    ("close-split", |w| {
        w.close_pane();
    }),
    ("pane-left", |w| w.step_pane(false)),
    ("pane-right", |w| w.step_pane(true)),
    ("zoom-pane", Window::enlarge_pane),
    ("swap-panes", Window::swap_panes),
    ("resize-left", |w| {
        w.resize_pane(gtk::Orientation::Horizontal, -1);
    }),
    ("resize-right", |w| {
        w.resize_pane(gtk::Orientation::Horizontal, 1);
    }),
    ("resize-up", |w| {
        w.resize_pane(gtk::Orientation::Vertical, -1);
    }),
    ("resize-down", |w| {
        w.resize_pane(gtk::Orientation::Vertical, 1);
    }),
    // Commands
    ("history", Window::show_history),
    ("run-last", Window::run_last),
    ("previous-command", |w| w.jump_command(true)),
    ("next-command", |w| w.jump_command(false)),
    ("previous-failure", |w| w.jump_failure(true)),
    ("next-failure", |w| w.jump_failure(false)),
    ("save-command", Window::save_last_command),
    ("add-command", Window::add_command),
    // Text
    ("copy", Window::copy_selection),
    ("paste", |w| w.paste(false)),
    ("select-all", |w| {
        if let Some(session) = w.current() {
            session.vte().select_all();
        }
    }),
    ("select-mode", Window::show_select_text),
    ("copy-output", |w| w.copy_output(false)),
    ("copy-command", |w| w.copy_output(true)),
    ("save-output", |w| w.save_output(false)),
    ("export-html", |w| w.save_output(true)),
    ("find", Window::show_search),
    ("find-all", Window::show_find_all),
    ("open-link", |w| {
        if let Some(session) = w.current() {
            if let Some(link) = session.menu_link() {
                session.open_link(&link);
            }
        }
    }),
    ("copy-link", |w| {
        if let Some(link) = w.current().and_then(|session| session.menu_link()) {
            w.clipboard().set_text(&link);
            w.notice("Link copied");
        }
    }),
    // View
    ("zoom-in", |w| w.set_zoom(w.tabs().font_scale.get() + 0.1)),
    ("zoom-out", |w| w.set_zoom(w.tabs().font_scale.get() - 0.1)),
    ("zoom-reset", Window::reset_zoom),
    ("fullscreen", |w| w.set_fullscreened(!w.is_fullscreen())),
    ("clear-scrollback", |w| {
        if let Some(session) = w.current() {
            session.clear_scrollback();
        }
    }),
    ("reset", |w| w.reset_terminal(false)),
    ("reset-clear", |w| w.reset_terminal(true)),
    // App
    ("close-window", |w| w.close()),
    ("open-folder", Window::open_folder),
    ("palette", Window::show_palette),
    ("default-terminal", Window::make_default),
    ("check-updates", |w| w.check_releases(true)),
    ("shortcuts", |w| {
        if !w.has_dialog() {
            shortcuts::dialog().present(Some(w));
        }
    }),
    ("shell", Window::show_shells),
    ("about", Window::show_about),
    ("uninstall", Window::ask_to_uninstall),
];

impl Window {
    pub(crate) fn add_window_actions(&self) {
        let add = |action: gio::SimpleAction, run: fn(&Window)| {
            action.connect_activate(glib::clone!(
                #[weak(rename_to = window)]
                self,
                move |_, _| run(&window)
            ));
            self.add_action(&action);
        };
        for (name, run) in ACTIONS {
            add(gio::SimpleAction::new(name, None), *run);
        }
        let checks = userdata::load().update_check;
        let switch = |name, state: bool, run| {
            add(
                gio::SimpleAction::new_stateful(name, None, &state.to_variant()),
                run,
            );
        };
        switch("read-only", false, Window::toggle_read_only);
        switch("broadcast", false, Window::toggle_broadcast);
        switch("auto-update-check", checks, Window::toggle_update_check);
        let go_to = gio::SimpleAction::new("go-to-tab", Some(glib::VariantTy::INT32));
        go_to.connect_activate(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |_, index| {
                if let Some(index) = index.and_then(|index| index.get::<i32>()) {
                    window.select_tab(index);
                }
            }
        ));
        self.add_action(&go_to);
    }

    fn simple_action(&self, name: &str) -> Option<gio::SimpleAction> {
        self.lookup_action(name).and_downcast()
    }

    fn set_switch(&self, name: &str, on: bool) {
        if let Some(action) = self.simple_action(name) {
            action.set_state(&on.to_variant());
        }
    }

    pub fn can_run(&self, action: &str) -> bool {
        let action = match action.split_once('.') {
            Some(("app", name)) => self.app().lookup_action(name),
            Some((_, name)) => self.lookup_action(name),
            None => None,
        };
        action.is_some_and(|action| action.is_enabled())
    }

    /// Run an action by its full name, such as "win.copy".
    pub fn run(&self, action: &str) {
        let _ = WidgetExt::activate_action(self, action, None);
    }

    /// Turn off what makes no sense now, so the keys reach the program.
    pub(crate) fn sync_actions(&self) {
        let free = !self.has_dialog();
        let divided = self.current_split().is_some_and(|split| split.is_divided());
        let program = self.current().and_then(|session| session.running_command());
        let full_screen = is_full_screen(program.as_deref());
        for name in self.list_actions() {
            let useful = match name.as_str() {
                "pane-left" | "pane-right" | "close-split" | "zoom-pane" | "swap-panes"
                | "broadcast" => divided,
                "previous-command" | "next-command" => !full_screen,
                name if name.starts_with("resize-") => divided,
                _ => true,
            };
            if let Some(action) = self.simple_action(&name) {
                action.set_enabled(free && useful);
            }
        }
    }

    // Copy and paste

    fn copy_selection(&self) {
        if let Some(session) = self.current() {
            self.notice(if session.copy() {
                "Copied to clipboard"
            } else {
                "Select some text to copy"
            });
        }
    }

    pub(crate) fn paste(&self, selection: bool) {
        let Some(session) = self.current().filter(|_| !self.has_dialog()) else {
            return;
        };
        if session.is_read_only() {
            return self.notice("This tab is read-only");
        }
        let clipboard = session.clipboard_or_selection(selection);
        let window = self.downgrade();
        let session = session.downgrade();
        glib::spawn_future_local(async move {
            let text = clipboard.read_text_future().await.ok().flatten();
            let (Some(window), Some(session)) = (window.upgrade(), session.upgrade()) else {
                return;
            };
            let Some(text) = text.filter(|text| !text.is_empty()) else {
                return window.notice("The clipboard has no text");
            };
            let paste_now = glib::clone!(
                #[weak]
                window,
                #[weak]
                session,
                #[strong]
                text,
                move || {
                    if !session.is_closed() && !session.is_read_only() {
                        session.vte().paste_text(&text);
                        window.notice("Pasted from clipboard");
                    }
                }
            );
            match paste::warning(&text, session.running_command().as_deref()) {
                Some(reason) => window.ask_to_paste(&text, &reason, paste_now),
                None => paste_now(),
            }
        });
    }

    fn ask_to_paste(&self, text: &str, reason: &str, paste_now: impl FnOnce() + 'static) {
        let sample = label(&paste::preview(text), "paste-preview");
        sample.set_xalign(0.0);
        sample.set_wrap(true);
        sample.set_wrap_mode(pango::WrapMode::WordChar);
        let dialog = self.confirm("Paste this text?", reason, "Paste", false, paste_now, || {});
        dialog.set_extra_child(Some(&sample));
    }

    fn copy_output(&self, command: bool) {
        let output = self.current().and_then(|s| s.last_output(command));
        match output {
            Some(text) => {
                self.clipboard().set_text(&text);
                self.notice(if command {
                    "Command and output copied"
                } else {
                    "Last output copied"
                });
            }
            None => self.notice("No command output to copy"),
        }
    }

    fn save_output(&self, html: bool) {
        let Some(session) = self.current().filter(|_| !self.has_dialog()) else {
            return;
        };
        let text = session.export(html); // as it is now, not after the dialog
        let (title, name) = if html {
            ("Export as HTML", "terminal-output.html")
        } else {
            ("Save Output", "terminal-output.txt")
        };
        let chooser = gtk::FileDialog::builder()
            .title(title)
            .initial_name(name)
            .initial_folder(&gio::File::for_path(session.folder()))
            .build();
        chooser.save(
            Some(self),
            gio::Cancellable::NONE,
            glib::clone!(
                #[weak(rename_to = window)]
                self,
                move |chosen| {
                    // An error means the user cancelled.
                    if let Some(path) = chosen.ok().and_then(|file| file.path()) {
                        window.write_output(&path, &text);
                    }
                }
            ),
        );
    }

    pub fn write_output(&self, path: &Path, text: &str) -> bool {
        match std::fs::write(path, text) {
            Ok(()) => {
                self.notice("Output saved");
                true
            }
            Err(error) => {
                self.message("Could not save", &error.to_string(), || {});
                false
            }
        }
    }

    // The terminal

    fn toggle_read_only(&self) {
        if let Some(session) = self.current() {
            let locked = !session.is_read_only();
            session.set_read_only(locked);
            self.sync_read_only();
            self.notice(if locked {
                "Read-only on"
            } else {
                "Read-only off"
            });
        }
    }

    pub(crate) fn sync_read_only(&self) {
        let locked = self.current().is_some_and(|session| session.is_read_only());
        self.set_switch("read-only", locked);
        self.imp().lock.set_visible(locked);
    }

    fn reset_terminal(&self, clear: bool) {
        if let Some(session) = self.current() {
            session.reset(clear);
            self.notice(if clear {
                "Terminal reset and cleared"
            } else {
                "Terminal reset"
            });
        }
    }

    fn open_folder(&self) {
        if let Some(session) = self.current() {
            let effect = Effect::OpenFolder(session.folder());
            system::perform(effect, Some(self.upcast_ref()));
        }
    }

    // Panes

    fn split_view(&self, vertical: bool) {
        if self.current().is_none() {
            return;
        }
        let added = self.split_tab(&self.environment(), None, vertical, None);
        if added.is_none() {
            self.notice("A tab holds up to four terminals");
        }
        self.sync_actions();
    }

    fn enlarge_pane(&self) {
        if let Some(split) = self.current_split().filter(|split| split.is_divided()) {
            self.notice(if split.toggle_enlarged() {
                "Pane enlarged"
            } else {
                "Panes restored"
            });
        }
    }

    fn swap_panes(&self) {
        if self.current_split().is_some_and(|split| split.swap()) {
            self.remember();
        }
    }

    fn resize_pane(&self, orientation: gtk::Orientation, steps: i32) {
        if let Some(split) = self.current_split() {
            split.resize(orientation, steps);
        }
    }

    fn toggle_broadcast(&self) {
        if let Some(split) = self.current_split() {
            split.set_broadcasting(!split.is_broadcasting());
            self.sync_broadcast();
            self.notice(if split.is_broadcasting() {
                "Typing goes to every pane"
            } else {
                "Typing goes to one pane"
            });
        }
    }

    pub(crate) fn sync_broadcast(&self) {
        let on = self
            .current_split()
            .is_some_and(|split| split.is_broadcasting());
        self.set_switch("broadcast", on);
    }

    // Tabs

    fn rename_tab_question<'a>(title: &'a str, automatic: &'a str) -> TextQuestion<'a> {
        TextQuestion {
            heading: "Set Tab Title",
            body: "Leave empty to show the folder or program name.",
            text: title,
            placeholder: automatic,
            limit: 60,
        }
    }

    pub fn rename_tab(&self, page: Option<adw::TabPage>) {
        let Some(page) = page.filter(|_| !self.has_dialog()) else {
            return;
        };
        let split = split_of(&page);
        let title = split.custom_title();
        let automatic = split.focused().automatic_label();
        let question = Self::rename_tab_question(&title, &automatic);
        self.ask_text(&question, move |window, title| {
            // The tab may have closed while the question was open.
            if !split.is_closed() {
                window.set_tab_title(&page, &title);
            }
        });
    }

    fn move_tab(&self, page: Option<adw::TabPage>) {
        if self.tab_view().n_pages() < 2 {
            return self.notice("This is the only tab");
        }
        if let Some(page) = page {
            let target = self.new_window_for_tab();
            self.tab_view().transfer_page(&page, target.tab_view(), 0);
        }
    }

    fn close_others(&self, keep: Option<adw::TabPage>) {
        let Some(keep) = keep else { return };
        let others: Vec<_> = self.pages().into_iter().filter(|p| *p != keep).collect();
        if others.is_empty() {
            return self.notice("There are no other tabs");
        }
        if !others.iter().any(|page| split_of(page).has_jobs()) {
            return self.close_other_tabs(&keep);
        }
        self.ask_to_close(
            "Close other tabs?",
            "Running processes in them will be ended.",
            "Close",
            glib::clone!(
                #[weak(rename_to = window)]
                self,
                move || window.close_other_tabs(&keep)
            ),
        );
    }

    fn reopen_tab(&self) {
        match self.app().take_closed() {
            Some(tab) => self.open_saved(&self.environment(), &tab),
            None => self.notice("No closed tab to reopen"),
        }
    }

    fn duplicate_tab(&self, page: Option<adw::TabPage>) {
        if let Some(split) = page.as_ref().map(split_of) {
            let folder = Some(split.focused().folder());
            self.open_tab(&self.environment(), folder, None, &split.custom_title());
        }
    }

    fn pin_tab(&self, page: Option<adw::TabPage>) {
        if let Some(page) = page {
            self.notice(if self.toggle_pinned(&page) {
                "Tab pinned"
            } else {
                "Tab unpinned"
            });
        }
    }

    fn save_group(&self) {
        if self.has_dialog() {
            return;
        }
        let question = TextQuestion {
            heading: "Save Tab Group",
            body: "The tabs in this window, to open again later.",
            text: "",
            placeholder: "Group name",
            limit: 40,
        };
        self.ask_text(&question, |window, name| {
            if !name.is_empty() {
                let tabs = window.snapshot().tabs;
                userdata::update(|data| data.set_group(&name, tabs));
                window.notice(&format!("Group “{name}” saved"));
            }
        });
    }

    pub fn open_group(&self, name: &str) {
        for tab in userdata::load().group(name) {
            self.open_saved(&self.environment(), &tab);
        }
    }

    pub fn remove_group(&self, name: &str) {
        userdata::update(|data| data.remove_group(name));
        self.notice(&format!("Group “{name}” removed"));
    }

    fn show_all_tabs(&self) {
        if !self.has_dialog() {
            self.imp().overview.replace(Some(Overview::show(self)));
        }
    }

    pub fn close_all_tabs(&self) {
        let windows = self.app().windows_in_order();
        let tabs: i32 = windows.iter().map(|w| w.tab_view().n_pages()).sum();
        let mut body = match tabs {
            1 => "1 tab will be closed.".to_string(),
            tabs => format!("{tabs} tabs will be closed."),
        };
        if windows.iter().any(|w| w.busy_count() > 0) {
            body += " Running processes will be ended.";
        }
        let app = self.app();
        self.ask_to_close("Close all tabs?", &body, "Close All", move || {
            app.forget_tabs();
            for window in app.windows_in_order() {
                window.destroy_now();
            }
        });
    }

    // Commands

    /// Put a command at the prompt for the user to check and run.
    pub fn type_command(&self, text: &str, enter: bool) {
        if let Some(session) = self.current() {
            if !session.run_command(text, enter) {
                self.notice("Wait for the prompt first");
            }
        }
    }

    fn last_command(&self) -> Option<String> {
        self.current().and_then(|session| session.last_command())
    }

    fn run_last(&self) {
        match self.last_command() {
            Some(text) => self.type_command(&text, true),
            None => self.notice("No command to run again"),
        }
    }

    fn jump_command(&self, back: bool) {
        if self.current().is_some_and(|s| !s.jump_command(back)) {
            self.notice(if back {
                "No earlier command"
            } else {
                "No later command"
            });
        }
    }

    fn jump_failure(&self, back: bool) {
        if self.current().is_some_and(|s| !s.jump_failure(back)) {
            self.notice(if back {
                "No earlier failed command"
            } else {
                "No later failed command"
            });
        }
    }

    fn keep_command(&self, text: &str) {
        self.notice(if userdata::update(|data| data.add_command(text)) {
            "Command saved"
        } else {
            "Already saved"
        });
    }

    fn save_last_command(&self) {
        match self.last_command() {
            Some(text) => self.keep_command(&text),
            None => self.notice("No command to save"),
        }
    }

    fn add_command(&self) {
        if self.has_dialog() {
            return;
        }
        let question = TextQuestion {
            heading: "Add Saved Command",
            body: "Find it later in the command palette.",
            text: "",
            placeholder: "Command",
            limit: 2000,
        };
        self.ask_text(&question, |window, text| {
            if !text.is_empty() {
                window.keep_command(&text);
            }
        });
    }

    fn call(&self, run: impl Fn(&Window) + 'static) -> Run {
        let window = self.downgrade();
        Run::Call(Rc::new(move || {
            if let Some(window) = window.upgrade() {
                run(&window);
            }
        }))
    }

    /// Past commands, newest first, each once. This terminal's come first, then
    /// the other open ones, then the history file, which most shells only write
    /// when they close.
    pub fn history_entries(&self) -> Vec<Entry> {
        let Some(session) = self.current() else {
            return Vec::new();
        };
        let windows = self.app().windows_in_order();
        let others = windows.iter().flat_map(Window::sessions);
        let open = [session.clone()]
            .into_iter()
            .chain(others.filter(|s| *s != session))
            .flat_map(|s| s.commands().into_iter().rev().map(|c| c.text));
        let shell = session.shell_name();
        let file = userdata::history_file(&shell, &crate::dirs::home(), &crate::dirs::data());
        let mut seen = std::collections::HashSet::new();
        // Other shells keep their history elsewhere. Never show bash's for them.
        let kept = if shells::full_support(&shell) {
            userdata::shell_history(&shell, &file, 2000)
        } else {
            Vec::new()
        };
        open.chain(kept)
            .filter(|text| !text.is_empty() && seen.insert(text.clone()))
            .take(500)
            .map(|text| {
                let command = text.clone();
                Entry::new(
                    "History",
                    text,
                    self.call(move |w| w.type_command(&command, false)),
                )
            })
            .collect()
    }

    fn show_shells(&self) {
        if self.has_dialog() {
            return;
        }
        let dialog = ShellDialog::show(self);
        self.imp().shell_dialog.replace(Some(dialog));
    }

    fn show_history(&self) {
        if self.has_dialog() {
            return;
        }
        let entries = self.history_entries();
        if entries.is_empty() {
            return self.notice("No command history yet");
        }
        let palette = Palette::show(self, "Command History", "Search history", entries);
        self.imp().palette.replace(Some(palette));
    }

    /// Palette entries for what the user has saved.
    pub fn saved_entries(&self) -> Vec<Entry> {
        let data = userdata::load();
        let mut entries = Vec::new();
        for text in data.commands {
            let group = "Saved commands";
            let (run, remove) = (text.clone(), text.clone());
            entries.push(Entry::new(
                group,
                format!("Run: {text}"),
                self.call(move |w| w.type_command(&run, false)),
            ));
            entries.push(Entry::new(
                group,
                format!("Remove saved command: {text}"),
                self.call(move |w| {
                    userdata::update(|data| data.remove_command(&remove));
                    w.notice("Saved command removed");
                }),
            ));
        }
        for (name, _) in data.groups {
            let group = "Tab groups";
            let (open, remove) = (name.clone(), name.clone());
            entries.push(Entry::new(
                group,
                format!("Open group: {name}"),
                self.call(move |w| w.open_group(&open)),
            ));
            entries.push(Entry::new(
                group,
                format!("Remove group: {name}"),
                self.call(move |w| w.remove_group(&remove)),
            ));
        }
        entries
    }

    fn show_palette(&self) {
        if self.has_dialog() {
            return;
        }
        let mut entries = Palette::actions(self);
        entries.extend(self.saved_entries());
        let palette = Palette::show(self, "Command Palette", "Type a command", entries);
        // Asking Podman and Distrobox can take a moment, so they come later.
        glib::spawn_future_local(glib::clone!(
            #[weak(rename_to = window)]
            self,
            #[weak]
            palette,
            async move {
                let found = gio::spawn_blocking(crate::containers::find).await;
                for container in found.unwrap_or_default() {
                    palette.add(window.container_entry(container));
                }
            }
        ));
        self.imp().palette.replace(Some(palette));
    }

    pub fn container_entry(&self, container: crate::containers::Container) -> Entry {
        let title = format!("Open {} container: {}", container.kind, container.name);
        let run = self.call(move |w| {
            let command = Some(container.command.clone());
            w.open_tab(&w.environment(), None, command, &container.name);
        });
        Entry::new("Containers", title, run)
    }

    fn show_find_all(&self) {
        if !self.has_dialog() {
            self.imp().find_all.replace(Some(FindAll::show(self)));
        }
    }

    fn show_select_text(&self) {
        if let Some(session) = self.current().filter(|_| !self.has_dialog()) {
            pickers::select_text(self, &session.all_text());
        }
    }

    // The app

    fn show_about(&self) {
        if self.has_dialog() {
            return;
        }
        let about = adw::AboutDialog::builder()
            .application_name(identity::NAME)
            .application_icon(identity::APP_ID)
            .version(identity::VERSION)
            .comments(format!(
                "{}\n\nPart of Xorez. Built by Khavish Auckaloo.",
                identity::SUMMARY
            ))
            .developer_name(identity::AUTHOR)
            .website(identity::WEBSITE)
            .license_type(gtk::License::Apache20)
            .build();
        about.add_link(
            "khavishauckaloo.github.io",
            "https://khavishauckaloo.github.io",
        );
        about.present(Some(self));
    }

    fn make_default(&self) {
        let name = identity::NAME;
        let body = format!(
            "This puts {name} first in your terminal lists in ~/.config. \
             Your other terminals stay installed."
        );
        let yes = glib::clone!(
            #[weak(rename_to = window)]
            self,
            move || match system::set_default_terminal() {
                Err(error) => window.message("Could not change it", &error, || {}),
                Ok(None) => window.message(
                    "Added to your terminal list",
                    "Could not check that your desktop will use it, because \
                     xdg-terminal-exec did not answer.",
                    || {}
                ),
                Ok(Some(now)) if defaultterm::is_this_app(&now) => {
                    window.notice("Set as your default terminal");
                }
                Ok(Some(now)) => window.message(
                    "Not the default yet",
                    &format!("Your lists name {name}, but the system still picks {now}."),
                    || {}
                ),
            }
        );
        self.confirm(
            "Use as default terminal?",
            &body,
            "Set as Default",
            false,
            yes,
            || {},
        );
    }

    fn check_releases(&self, asked: bool) {
        system::latest_release(glib::clone!(
            #[weak(rename_to = window)]
            self,
            move |tag| match tag {
                Some(tag) if releases::is_newer(&tag, identity::VERSION) => {
                    window.offer_release(tag.trim_start_matches('v'));
                }
                Some(_) if asked => window.notice("You have the newest version"),
                None if asked => window.notice("Could not check for updates"),
                _ => {}
            }
        ));
    }

    fn offer_release(&self, version: &str) {
        let heading = format!("Version {version} is available");
        if self.has_dialog() {
            return self.notice(&heading);
        }
        self.confirm(
            &heading,
            "Download it from the releases page, then install it from this terminal.",
            "Open Releases",
            false,
            glib::clone!(
                #[weak(rename_to = window)]
                self,
                move || {
                    let page = Effect::OpenLink(releases::PAGE.into());
                    system::perform(page, Some(window.upcast_ref()));
                }
            ),
            || {},
        );
    }

    /// Look for a new release if the last look was over a day ago.
    pub fn check_releases_daily(&self) -> bool {
        const DAY: f64 = 24.0 * 60.0 * 60.0;
        let now = glib::real_time() as f64 / 1e6;
        let data = userdata::load();
        let off = std::env::var_os("XOREZ_TERMINAL_NO_UPDATE_CHECK").is_some();
        // A clock that was wrong must not stop the checks for years.
        let recent = (0.0..DAY).contains(&(now - data.last_check));
        if off || !data.update_check || recent {
            return false;
        }
        userdata::update(|data| data.last_check = now);
        self.check_releases(false);
        true
    }

    fn toggle_update_check(&self) {
        let on = userdata::update(|data| {
            data.update_check = !data.update_check;
            data.update_check
        });
        for window in self.app().windows_in_order() {
            window.set_switch("auto-update-check", on);
        }
        self.notice(if on {
            "Daily update check on"
        } else {
            "Daily update check off"
        });
    }

    fn ask_to_uninstall(&self) {
        if self.has_dialog() {
            return;
        }
        let Some(kind) = system::installed_as() else {
            return self.notice("Running from source: nothing to uninstall");
        };
        let mut body = "The app will be removed from this computer and closed.".to_string();
        if kind == Kind::Package {
            body += " You will be asked for your password.";
        }
        if self
            .app()
            .windows_in_order()
            .iter()
            .any(|w| w.busy_count() > 0)
        {
            body += " Running processes will be ended.";
        }
        let window = self.clone();
        let yes = move || system::run_uninstall(kind, move |outcome| window.uninstalled(outcome));
        let heading = format!("Uninstall {}?", identity::NAME);
        self.confirm(&heading, &body, "Uninstall", true, yes, || {});
    }

    fn uninstalled(&self, outcome: Outcome) {
        match outcome {
            Outcome::Cancelled => self.notice("Uninstall cancelled"),
            Outcome::Failed(reason) => {
                let body = format!(
                    "{reason}\n\nYou can also run:\nsudo apt remove {}",
                    identity::SLUG
                );
                self.message("Uninstall failed", &body, || {});
            }
            Outcome::Done => {
                let app = self.app();
                app.forget_tabs();
                let heading = format!("{} has been uninstalled", identity::NAME);
                self.message(&heading, "The app will now close.", move || app.leave());
            }
        }
    }
}
