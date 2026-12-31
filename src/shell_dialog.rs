//! Choose the shell for new tabs, or for the whole account.

use std::cell::{Cell, RefCell};
use std::ffi::OsString;
use std::path::PathBuf;
use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;

use crate::shells::{self, Shell, State};
use crate::system;
use crate::theme::label;
use crate::window::Window;

/// What `chsh` runs in, so that its question and answer stay on screen.
const CHANGE: &str = r#""$1" -s "$2" && echo "Login shell changed." || echo "Login shell not changed."
printf 'Press Enter to close this tab. '
read -r answer"#;

const BASIC: &str = "Blank lines between commands, tab markers, long-command \
notifications, jumping between commands, Copy Last Output and history need bash, \
fish or zsh.";

pub struct ShellDialog {
    window: glib::WeakRef<Window>,
    dialog: adw::Dialog,
    list: gtk::ListBox,
    pub login_row: adw::SwitchRow,
    note: gtk::Label,
    pub open: gtk::Button,
    pub reset: gtk::Button,
    pub cancel: gtk::Button,
    pub save: gtk::Button,
    state: RefCell<State>,
    selected: RefCell<PathBuf>,
    filling: Cell<bool>,
}

impl ShellDialog {
    pub fn show(window: &Window) -> Rc<Self> {
        let list = gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .valign(gtk::Align::Start)
            .build();
        list.add_css_class("boxed-list");
        let login_row = adw::SwitchRow::builder()
            .title("Also make it my login shell")
            .build();
        let option = gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .build();
        option.add_css_class("boxed-list");
        option.append(&login_row);
        let note = label("", "dim");
        note.set_wrap(true);
        // Wrap to the dialog's width instead of widening it.
        note.set_max_width_chars(40);
        note.set_xalign(0.0);

        let body = gtk::Box::new(gtk::Orientation::Vertical, 12);
        for side in [
            gtk::Box::set_margin_start,
            gtk::Box::set_margin_end,
            gtk::Box::set_margin_bottom,
        ] {
            side(&body, 16);
        }
        body.set_margin_top(4);
        body.set_width_request(488);
        // The list scrolls on its own, so the switch below it is always in view.
        let scroller = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .propagate_natural_height(true)
            .max_content_height(320)
            .child(&list)
            .build();
        body.append(&scroller);
        body.append(&option);
        body.append(&note);

        let open = gtk::Button::with_label("Open in New Tab");
        let reset = gtk::Button::with_label("Reset");
        let cancel = gtk::Button::with_label("Cancel");
        let save = gtk::Button::with_label("Save");
        save.add_css_class("suggested-action");
        let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        buttons.add_css_class("overview-footer");
        let space = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        space.set_hexpand(true);
        buttons.append(&open);
        buttons.append(&reset);
        buttons.append(&space);
        buttons.append(&cancel);
        buttons.append(&save);

        let view = adw::ToolbarView::builder().content(&body).build();
        view.add_top_bar(&adw::HeaderBar::new());
        view.add_bottom_bar(&buttons);
        let dialog = adw::Dialog::builder()
            .title("Shell")
            .child(&view)
            .follows_content_size(true)
            .build();

        let state = State::now(&window.environment());
        let selected = shells::for_new_tabs(&window.environment());
        let this = Rc::new(ShellDialog {
            window: window.downgrade(),
            dialog,
            list,
            login_row,
            note,
            open,
            reset,
            cancel,
            save,
            state: RefCell::new(state),
            selected: RefCell::new(selected),
            filling: Cell::new(false),
        });
        this.connect();
        this.fill();
        this.dialog.present(Some(window));
        this
    }

    fn connect(self: &Rc<Self>) {
        let button = |button: &gtk::Button, run: fn(&Rc<Self>)| {
            button.connect_clicked(glib::clone!(
                #[weak(rename_to = this)]
                self,
                move |_| run(&this)
            ));
        };
        button(&self.open, Self::open_tab);
        button(&self.reset, Self::ask_to_reset);
        button(&self.save, Self::ask_to_save);
        button(&self.cancel, |this| {
            this.dialog.close();
        });
        self.login_row.connect_active_notify(glib::clone!(
            #[weak(rename_to = this)]
            self,
            move |_| this.describe()
        ));
    }

    /// Read the shells again, keeping what is selected if it is still there.
    pub fn refresh(self: &Rc<Self>) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        self.state.replace(State::now(&window.environment()));
        let selected = self.selected.borrow().clone();
        let there = |shell: &Shell| shells::same(&shell.path, &selected);
        if !self.state.borrow().shells.iter().any(there) {
            self.selected
                .replace(shells::for_new_tabs(&window.environment()));
            self.login_row.set_active(false);
        }
        self.fill();
    }

    /// The names in the list, as shown.
    pub fn names(&self) -> Vec<String> {
        let state = self.state.borrow();
        state
            .shells
            .iter()
            .map(|shell| shell.name.clone())
            .collect()
    }

    pub fn note(&self) -> String {
        self.note.text().into()
    }

    pub fn is_open(&self) -> bool {
        self.dialog.parent().is_some()
    }

    /// The shell picked in the list.
    pub fn picked(&self) -> Option<Shell> {
        let selected = self.selected.borrow();
        let state = self.state.borrow();
        let mut shells = state.shells.iter();
        shells
            .find(|shell| shells::same(&shell.path, &selected))
            .cloned()
    }

    /// Pick a shell, as a click on its row would.
    pub fn pick(&self, name: &str) {
        let state = self.state.borrow();
        let found = state.shells.iter().find(|shell| shell.name == name);
        let Some(path) = found.map(|shell| shell.path.clone()) else {
            return;
        };
        drop(state);
        self.selected.replace(path);
        self.login_row.set_active(false);
        self.describe();
    }

    fn fill(self: &Rc<Self>) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        self.filling.set(true);
        self.list.remove_all();
        let state = self.state.borrow().clone();
        let new_tabs = shells::for_new_tabs(&window.environment());
        let selected = self.selected.borrow().clone();
        let mut group: Option<gtk::CheckButton> = None;
        for shell in &state.shells {
            let check = gtk::CheckButton::new();
            check.set_group(group.as_ref());
            group.get_or_insert_with(|| check.clone());
            check.set_active(shells::same(&shell.path, &selected));
            let name = shell.name.clone();
            check.connect_toggled(glib::clone!(
                #[weak(rename_to = this)]
                self,
                move |check| {
                    if check.is_active() && !this.filling.get() {
                        this.pick(&name);
                    }
                }
            ));
            let row = adw::ActionRow::builder()
                .title(&shell.name)
                .subtitle(shell.path.to_string_lossy())
                .use_markup(false)
                .activatable_widget(&check)
                .build();
            row.add_prefix(&check);
            let mut tags = Vec::new();
            if shells::same(&shell.path, &new_tabs) {
                tags.push("New tabs");
            }
            if shells::same(&shell.path, &state.login) {
                tags.push("Login shell");
            }
            if !shells::full_support(&shell.name) {
                tags.push("Basic");
            }
            row.add_suffix(&label(&tags.join(" · "), "dim"));
            self.list.append(&row);
        }
        self.filling.set(false);
        self.describe();
    }

    /// Bring the switch, the buttons and the note in line with what is picked.
    fn describe(&self) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let picked = self.picked();
        let login = self.state.borrow().login.clone();
        let is_login = picked
            .as_ref()
            .is_some_and(|shell| shells::same(&shell.path, &login));
        let can = picked.as_ref().is_some_and(|shell| shell.listed)
            && !is_login
            && system::change_shell().is_some();
        self.login_row.set_sensitive(can);
        if !can {
            self.login_row.set_active(false);
        }
        self.login_row.set_subtitle(if is_login {
            "It already is"
        } else if picked.as_ref().is_some_and(|shell| !shell.listed) {
            "Not listed in /etc/shells, so it cannot be one"
        } else {
            "For other terminals and logins too. Asks for your password"
        });
        let new_tabs = shells::for_new_tabs(&window.environment());
        let changes = picked
            .as_ref()
            .is_some_and(|shell| !shells::same(&shell.path, &new_tabs));
        self.save
            .set_sensitive(changes || self.login_row.is_active());
        self.open.set_sensitive(picked.is_some());
        let basic = picked.is_some_and(|shell| !shells::full_support(&shell.name));
        self.note.set_text(if basic { BASIC } else { "" });
        self.note.set_visible(basic);
    }

    fn open_tab(self: &Rc<Self>) {
        let (Some(window), Some(shell)) = (self.window.upgrade(), self.picked()) else {
            return;
        };
        self.dialog.force_close();
        window.open_shell_tab(shell.path);
    }

    fn ask_to_save(self: &Rc<Self>) {
        let (Some(window), Some(shell)) = (self.window.upgrade(), self.picked()) else {
            return;
        };
        let account = self.login_row.is_active();
        let name = &shell.name;
        let (heading, mut body, button) = if account {
            (
                format!("Make {name} your login shell?"),
                "1. A new tab opens and asks for your password.\n\
                 2. Type it there and press Enter.\n\
                 3. Log out and back in, so that other terminals use it too.\n\n\
                 New tabs here use it straight away. Open tabs keep their shell."
                    .to_string(),
                "Continue",
            )
        } else {
            (
                format!("Use {name} for new tabs?"),
                "New tabs and panes will run it. Open tabs keep their shell, so nothing \
                 running is closed. No password or restart is needed."
                    .to_string(),
                "Save",
            )
        };
        if !shells::full_support(name) {
            body = format!("{body}\n\n{BASIC}");
        }
        let this = self.clone();
        let yes = move || this.apply(&shell, account);
        window.confirm(&heading, &body, button, false, yes, || {});
    }

    fn apply(&self, shell: &Shell, account: bool) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let login = shells::login(&window.environment());
        let follows = shells::same(&shell.path, &login);
        shells::choose((!follows).then_some(shell.path.as_path()));
        self.dialog.force_close();
        window.notice(&format!("New tabs use {}", shell.name));
        let Some(chsh) = system::change_shell().filter(|_| account) else {
            return;
        };
        let command: Vec<OsString> = vec![
            "/bin/sh".into(),
            "-c".into(),
            CHANGE.into(),
            "sh".into(),
            chsh.into(),
            shell.path.clone().into(),
        ];
        window.open_tab(
            &window.environment(),
            None,
            Some(command),
            "Change login shell",
        );
    }

    fn ask_to_reset(self: &Rc<Self>) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        if shells::chosen().is_none() {
            return window.notice("Already following your login shell");
        }
        let login = shells::name_of(&shells::login(&window.environment()));
        let body = format!("New tabs will run {login}, your login shell. Open tabs keep theirs.");
        let this = self.clone();
        let yes = move || {
            shells::choose(None);
            this.login_row.set_active(false);
            if let Some(window) = this.window.upgrade() {
                this.selected
                    .replace(shells::for_new_tabs(&window.environment()));
                this.fill();
                window.notice(&format!("New tabs use {login}"));
            }
        };
        window.confirm(
            "Follow your login shell?",
            &body,
            "Reset",
            false,
            yes,
            || {},
        );
    }
}
