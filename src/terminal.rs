//! One terminal: a VTE widget, its PTY and its shell.

use std::cell::{Cell, OnceCell, RefCell};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, gio, glib};
use vte::prelude::*;

use crate::options::Environment;
use crate::split::Split;
use crate::system::{self, Effect};
use crate::timer::Timer;
use crate::{app, dirs, integration, menu, paths, process, shells, theme, vte_extra};

// PCRE2 compile flags.
const CASELESS: u32 = 0x0000_0008;
const MULTILINE: u32 = 0x0000_0400;
const UTF: u32 = 0x0008_0000;

/// Variables that describe whichever terminal launched us, not this one.
const STALE: [&str; 12] = [
    "COLUMNS",
    "LINES",
    "TERM",
    "TERMCAP",
    "WINDOWID",
    "VTE_VERSION",
    "TERM_PROGRAM",
    "TERM_PROGRAM_VERSION",
    "GNOME_TERMINAL_SCREEN",
    "GNOME_TERMINAL_SERVICE",
    "PTYXIS_PROFILE",
    "PTYXIS_VERSION",
];

/// A file or folder path, perhaps followed by :line
const PATH_PATTERN: &str = concat!(
    r"(?:~|\.{1,2})?/[\w.+@%=-]+(?:/[\w.+@%=-]+)*/?(?::\d+)?",
    r"|[\w+@=-]+(?:/[\w.+@=-]+)*\.[A-Za-z0-9]{1,8}(?::\d+)?"
);
const LINK_PATTERN: &str = concat!(
    r#"(?:https?|ftp)://[^\s<>"'`]*[^\s<>"'`.,;:!?)\]}]"#,
    r#"|mailto:[^\s<>"'`]*[^\s<>"'`.,;:!?)\]}]"#
);
/// Other schemes, such as file:, could start a program with one click.
const LINK_SCHEMES: [&str; 4] = ["http", "https", "ftp", "mailto"];

/// A shell without a prompt after this long is doing something.
const STARTING: Duration = Duration::from_secs(3);

/// Programs that use the mouse and keys themselves.
pub const FULL_SCREEN: [&str; 15] = [
    "tmux", "screen", "vim", "vi", "vim.tiny", "nvim", "nano", "emacs", "micro", "hx", "less",
    "man", "htop", "btop", "mc",
];

/// A command the shell has finished.
#[derive(Debug, Clone, PartialEq)]
pub struct Finished {
    pub text: String,
    pub code: u32,
    /// Where its prompt is, in VTE's rows.
    pub row: Option<i64>,
}

/// What a terminal tells the tab it is in.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// The label may be different now.
    Changed,
    /// The shell has ended.
    Exited,
    CommandFinished {
        ok: bool,
        seconds: f64,
    },
    Zoom(i32),
    /// True for the selection, false for the clipboard.
    PasteRequest(bool),
    Typed(String),
}

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Session {
        pub vte: OnceCell<vte::Terminal>,
        pub menu: OnceCell<gio::Menu>,
        pub path_tag: Cell<i32>,
        pub number: Cell<u32>,
        pub shell: RefCell<PathBuf>,
        pub start_folder: RefCell<PathBuf>,
        pub pid: Cell<i32>,
        pub closed: Cell<bool>,
        pub read_only: Cell<bool>,
        pub handlers: RefCell<Vec<glib::SignalHandlerId>>,
        pub focus: RefCell<Option<gtk::EventControllerFocus>>,

        // Finding
        pub needle: RefCell<String>,
        pub case: Cell<bool>,
        pub regex: Cell<bool>,
        /// Which matching line is selected, 0 if unknown.
        pub position: Cell<usize>,
        pub jumping: Cell<bool>,

        /// When the shell was started, until its first prompt.
        pub starting: Cell<Option<Instant>>,

        // Commands
        pub began: Cell<Option<Instant>>,
        /// Prompt texts seen, to find commands again.
        pub prompts: RefCell<Vec<String>>,
        pub commands: RefCell<Vec<Finished>>,
        /// The one that just ended, until the next prompt is drawn.
        pub pending: RefCell<Option<Finished>>,
        pub prompt_row: Cell<Option<i64>>,
        pub prompt_height: Cell<usize>,
        pub after_command: Cell<bool>,
        /// The failed command last jumped to.
        pub failure: Cell<Option<i64>>,
        pub status: Cell<u32>,

        // Who is in front
        pub ssh_host: RefCell<Option<String>>,
        pub is_root: Cell<bool>,

        // Mouse
        pub scrolled: Cell<f64>,
        pub click: Cell<Option<(f64, f64)>>,
        pub menu_link: RefCell<Option<String>>,
        pub is_split: Cell<bool>,

        pub spinner: gtk::Spinner,
        pub spinner_timer: Timer,
        pub refresh_timer: Timer,
        pub prompt_timer: Timer,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Session {
        const NAME: &'static str = "XorezSession";
        type Type = super::Session;
        type ParentType = gtk::Box;
    }

    impl ObjectImpl for Session {}
    impl WidgetImpl for Session {}
    impl BoxImpl for Session {}
}

glib::wrapper! {
    pub struct Session(ObjectSubclass<imp::Session>)
        @extends gtk::Box, gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget, gtk::Orientable;
}

impl Session {
    pub fn new(
        environment: &Environment,
        folder: Option<&Path>,
        command: Option<Vec<OsString>>,
    ) -> Self {
        Self::start(environment, folder, command, None)
    }

    /// A terminal running a particular shell, whatever new tabs use.
    pub fn with_shell(environment: &Environment, folder: Option<&Path>, shell: PathBuf) -> Self {
        Self::start(environment, folder, None, Some(shell))
    }

    fn start(
        environment: &Environment,
        folder: Option<&Path>,
        command: Option<Vec<OsString>>,
        shell: Option<PathBuf>,
    ) -> Self {
        thread_local!(static NUMBERS: Cell<u32> = const { Cell::new(1) });
        vte_extra::install_marks();
        let session: Self = glib::Object::builder()
            .property("hexpand", true)
            .property("vexpand", true)
            .build();
        session.add_css_class("terminal-area");
        let imp = session.imp();
        imp.number.set(NUMBERS.replace(NUMBERS.get() + 1));
        let folder = folder.filter(|folder| folder.is_dir());
        imp.start_folder
            .replace(folder.map_or_else(dirs::home, Path::to_path_buf));

        let vte = vte::Terminal::builder()
            .hexpand(true)
            .vexpand(true)
            .scroll_on_keystroke(true)
            .scroll_on_output(false)
            .audible_bell(false)
            .allow_hyperlink(true)
            .pointer_autohide(true)
            .build();
        theme::style_terminal(&vte);
        vte.search_set_wrap_around(true);
        // One model for the life of the terminal. Handing VTE a different one
        // while its menu is opening crashes it, so only the items change.
        let model = menu::context_menu(false, false);
        vte.set_context_menu_model(Some(&model));
        let _ = imp.menu.set(model);
        let _ = imp.vte.set(vte.clone());

        let area = gtk::Overlay::new();
        area.set_child(Some(
            &gtk::ScrolledWindow::builder()
                .hscrollbar_policy(gtk::PolicyType::Never)
                .child(&vte)
                .build(),
        ));
        // Shown only if the shell takes a noticeable moment to start.
        let spinner = &imp.spinner;
        spinner.set_halign(gtk::Align::Center);
        spinner.set_valign(gtk::Align::Center);
        spinner.set_visible(false);
        spinner.add_css_class("loading");
        area.add_overlay(spinner);
        session.append(&area);
        imp.spinner_timer.start(
            300,
            glib::clone!(
                #[weak]
                spinner,
                move || {
                    spinner.set_visible(true);
                    spinner.start();
                }
            ),
        );

        session.connect_terminal();
        session.connect_input();
        session.spawn(environment, command, shell);
        session
    }

    pub fn vte(&self) -> &vte::Terminal {
        self.imp().vte.get().expect("made in new()")
    }

    /// A number that is never used twice while the app runs.
    pub fn number(&self) -> u32 {
        self.imp().number.get()
    }

    pub fn pid(&self) -> i32 {
        self.imp().pid.get()
    }

    pub fn is_closed(&self) -> bool {
        self.imp().closed.get()
    }

    pub fn is_read_only(&self) -> bool {
        self.imp().read_only.get()
    }

    pub fn shell_name(&self) -> String {
        let shell = self.imp().shell.borrow();
        let name = shell.file_name().unwrap_or_default();
        name.to_string_lossy().into_owned()
    }

    fn tell(&self, event: Event) {
        let split = self.ancestor(Split::static_type()).and_downcast::<Split>();
        if let Some(split) = split {
            split.on_event(self, event);
        }
    }

    fn window(&self) -> Option<gtk::Window> {
        self.root().and_downcast()
    }

    // Signals from VTE

    fn connect_terminal(&self) {
        let vte = self.vte();
        let handlers = vec![
            vte.connect_contents_changed(glib::clone!(
                #[weak(rename_to = session)]
                self,
                move |_| session.queue_refresh()
            )),
            vte.connect_child_exited(glib::clone!(
                #[weak(rename_to = session)]
                self,
                move |_, _| {
                    session.imp().pid.set(0);
                    if !session.is_closed() {
                        session.tell(Event::Exited);
                    }
                }
            )),
            vte.connect_termprop_changed(
                None,
                glib::clone!(
                    #[weak(rename_to = session)]
                    self,
                    move |_, name| session.on_mark(name)
                ),
            ),
            vte.connect_commit(glib::clone!(
                #[weak(rename_to = session)]
                self,
                move |_, text, _| {
                    session.imp().jumping.set(false);
                    session.tell(Event::Typed(text.into()));
                }
            )),
            vte_extra::connect_menu_opening(
                vte,
                glib::clone!(
                    #[weak(rename_to = session)]
                    self,
                    move || {
                        // The menu key has no click, and so no link.
                        let click = session.imp().click.take();
                        let link = click.and_then(|(x, y)| session.link_at(x, y));
                        session.prepare_menu(link);
                    }
                ),
            ),
        ];
        self.imp().handlers.replace(handlers);
    }

    // Mouse and keys

    fn connect_input(&self) {
        let vte = self.vte();
        let imp = self.imp();
        let flags = UTF | MULTILINE;
        let link = vte::Regex::for_match(LINK_PATTERN, flags).expect("the pattern is valid");
        let tag = vte.match_add_regex(&link, 0);
        vte.match_set_cursor_name(tag, "pointer");
        let path = vte::Regex::for_match(PATH_PATTERN, flags).expect("the pattern is valid");
        imp.path_tag.set(vte.match_add_regex(&path, 0));

        let capture = gtk::PropagationPhase::Capture;
        let button = |number| {
            gtk::GestureClick::builder()
                .button(number)
                .propagation_phase(capture)
                .build()
        };
        let click = button(gdk::BUTTON_PRIMARY);
        click.connect_pressed(glib::clone!(
            #[weak(rename_to = session)]
            self,
            move |gesture, _, x, y| {
                let control = gdk::ModifierType::CONTROL_MASK;
                if gesture.current_event_state().contains(control) && session.open_at(x, y) {
                    gesture.set_state(gtk::EventSequenceState::Claimed);
                }
            }
        ));
        vte.add_controller(click);

        let middle = button(gdk::BUTTON_MIDDLE);
        middle.connect_pressed(glib::clone!(
            #[weak(rename_to = session)]
            self,
            move |gesture, _, _, _| {
                if session.middle_click() {
                    gesture.set_state(gtk::EventSequenceState::Claimed);
                }
            }
        ));
        vte.add_controller(middle);

        let right = button(gdk::BUTTON_SECONDARY);
        right.connect_pressed(glib::clone!(
            #[weak(rename_to = session)]
            self,
            move |_, _, x, y| session.imp().click.set(Some((x, y)))
        ));
        vte.add_controller(right);

        let keys = gtk::EventControllerKey::builder()
            .propagation_phase(capture)
            .build();
        keys.connect_key_pressed(glib::clone!(
            #[weak(rename_to = session)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_, key, _, state| session.key_pressed(key, state)
        ));
        vte.add_controller(keys);

        let scroll = gtk::EventControllerScroll::builder()
            .flags(gtk::EventControllerScrollFlags::VERTICAL)
            .propagation_phase(capture)
            .build();
        scroll.connect_scroll(glib::clone!(
            #[weak(rename_to = session)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |controller, _, dy| session.scrolled(controller.current_event_state(), dy)
        ));
        vte.add_controller(scroll);

        let drop = gtk::DropTarget::new(gdk::FileList::static_type(), gdk::DragAction::COPY);
        drop.connect_drop(glib::clone!(
            #[weak(rename_to = session)]
            self,
            #[upgrade_or]
            false,
            move |_, value, _, _| {
                let files = value.get::<gdk::FileList>();
                files.is_ok_and(|list| session.insert_paths(&list.files()))
            }
        ));
        self.add_controller(drop);
    }

    /// Set the right-click menu up for a link, or for none.
    pub fn prepare_menu(&self, link: Option<String>) {
        let imp = self.imp();
        if let Some(model) = imp.menu.get() {
            menu::update_context_menu(model, imp.is_split.get(), link.is_some());
        }
        imp.menu_link.replace(link);
    }

    pub fn set_is_split(&self, split: bool) {
        self.imp().is_split.set(split);
        self.prepare_menu(None);
    }

    pub fn menu_link(&self) -> Option<String> {
        self.imp().menu_link.borrow().clone()
    }

    pub fn link_at(&self, x: f64, y: f64) -> Option<String> {
        if let Some(uri) = self.vte().check_hyperlink_at(x, y) {
            return Some(uri.into());
        }
        let (text, tag) = self.vte().check_match_at(x, y);
        text.filter(|_| tag != self.imp().path_tag.get())
            .map(String::from)
    }

    /// An existing file under the pointer, and the line named after it.
    pub fn path_at(&self, x: f64, y: f64) -> Option<(PathBuf, Option<u32>)> {
        let (text, tag) = self.vte().check_match_at(x, y);
        let text = text.filter(|_| tag == self.imp().path_tag.get())?;
        paths::resolve(&text, &self.folder())
    }

    /// Open a link. False for a kind that is never opened.
    pub fn open_link(&self, uri: &str) -> bool {
        let scheme = glib::uri_parse_scheme(uri).unwrap_or_default();
        if !LINK_SCHEMES.contains(&scheme.to_lowercase().as_str()) {
            return false;
        }
        system::perform(Effect::OpenLink(uri.into()), self.window().as_ref())
    }

    /// Open the link or file at a point. False if there is none.
    pub fn open_at(&self, x: f64, y: f64) -> bool {
        if self.link_at(x, y).is_some_and(|uri| self.open_link(&uri)) {
            return true;
        }
        match self.path_at(x, y) {
            Some((path, line)) => {
                system::open_path(&path, line, self.window().as_ref());
                true
            }
            None => false,
        }
    }

    /// Ask to paste the selection. False to leave the click to the program.
    pub fn middle_click(&self) -> bool {
        let busy = self.running_command();
        let wanted =
            self.settings().is_gtk_enable_primary_paste() && !is_full_screen(busy.as_deref());
        if wanted {
            self.tell(Event::PasteRequest(true));
        }
        wanted
    }

    pub fn key_pressed(&self, key: gdk::Key, state: gdk::ModifierType) -> glib::Propagation {
        let insert = matches!(key, gdk::Key::Insert | gdk::Key::KP_Insert);
        let shift = state.contains(gdk::ModifierType::SHIFT_MASK);
        if insert && shift && !state.contains(gdk::ModifierType::CONTROL_MASK) {
            self.tell(Event::PasteRequest(false));
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    }

    pub fn scrolled(&self, state: gdk::ModifierType, dy: f64) -> glib::Propagation {
        if !state.contains(gdk::ModifierType::CONTROL_MASK) {
            return glib::Propagation::Proceed;
        }
        // Touchpads report fractions of a step.
        let mut left = self.imp().scrolled.get() + dy;
        while left.abs() >= 1.0 {
            let direction = left.signum();
            left -= direction;
            self.tell(Event::Zoom(-direction as i32));
        }
        self.imp().scrolled.set(left);
        glib::Propagation::Stop
    }

    /// Type the paths of dropped files, quoted for the shell.
    pub fn insert_paths(&self, files: &[gio::File]) -> bool {
        let words: Vec<String> = files
            .iter()
            .filter_map(|file| file.path())
            .map(|path| glib::shell_quote(path).to_string_lossy().into_owned())
            .collect();
        if words.is_empty() || self.is_read_only() {
            return false;
        }
        self.vte().paste_text(&(words.join(" ") + " "));
        self.vte().grab_focus();
        true
    }

    // Commands as the shell reports them

    fn on_mark(&self, name: &str) {
        let imp = self.imp();
        match name {
            vte_extra::RUN => imp.began.set(Some(Instant::now())),
            vte_extra::OK | vte_extra::FAIL => {
                let Some(began) = imp.began.take() else {
                    return;
                };
                let ok = name == vte_extra::OK;
                let vte = self.vte();
                let code = vte.termprop_uint(vte_extra::STATUS);
                let code = code.map_or(u32::from(!ok), |code| code as u32);
                let text = vte.termprop_data(vte_extra::COMMAND);
                let text = String::from_utf8_lossy(&text);
                imp.status.set(if ok { 0 } else { code });
                imp.after_command.set(true);
                imp.pending.replace(Some(Finished {
                    text: text.trim_matches('\n').to_string(),
                    code,
                    row: imp.prompt_row.get(),
                }));
                let seconds = began.elapsed().as_secs_f64();
                self.tell(Event::CommandFinished { ok, seconds });
            }
            vte_extra::FOLDER | vte_extra::TITLE => self.queue_refresh(),
            // The mark comes just before the prompt is drawn.
            vte_extra::PROMPT => {
                imp.starting.set(None);
                self.note_prompt_soon(150);
            }
            _ => {}
        }
    }

    /// The exit code of the last command.
    pub fn last_status(&self) -> u32 {
        self.imp().status.get()
    }

    pub fn commands(&self) -> Vec<Finished> {
        self.imp().commands.borrow().clone()
    }

    pub fn last_command(&self) -> Option<String> {
        let commands = self.imp().commands.borrow();
        let text = &commands.last()?.text;
        (!text.is_empty()).then(|| text.clone())
    }

    fn note_prompt_soon(&self, delay: u64) {
        self.imp().prompt_timer.start_unless_waiting(
            delay,
            glib::clone!(
                #[weak(rename_to = session)]
                self,
                move || session.note_prompt()
            ),
        );
    }

    fn rows_as_text(&self, from: i64, to: i64, columns: i64) -> String {
        let format = vte::Format::Text;
        let (text, _) = self
            .vte()
            .text_range_format(format, from.max(0), 0, to, columns);
        text.map(String::from).unwrap_or_default()
    }

    fn note_prompt(&self) {
        let imp = self.imp();
        let (column, row) = self.vte().cursor_position();
        let text = self.rows_as_text(row, row, column);
        let text = text.trim_matches('\n').trim_end();
        let above = |known: Option<i64>| known.is_some_and(|known| known < row);
        {
            let mut commands = imp.commands.borrow_mut();
            commands.retain(|command| above(command.row));
            commands.extend(imp.pending.take().filter(|command| above(command.row)));
            let extra = commands.len().saturating_sub(500);
            commands.drain(..extra);
        }
        imp.prompt_row.set(Some(row));
        imp.failure.set(None);
        // A prompt can have several lines. Right after a command it follows a
        // blank line (or an empty screen), so it is measured only then.
        if imp.after_command.take() {
            let block = self.rows_as_text(row - 8, row, column);
            let lines = block.trim_end_matches('\n').rsplit('\n');
            let height = lines.take_while(|line| !line.trim().is_empty()).count();
            imp.prompt_height.set(height);
        }
        let mut prompts = imp.prompts.borrow_mut();
        if !text.is_empty() && !prompts.iter().any(|known| known == text) {
            prompts.push(text.to_string());
            let extra = prompts.len().saturating_sub(200);
            prompts.drain(..extra);
        }
    }

    /// Send text as if it was typed.
    pub fn type_text(&self, text: &str) {
        if !self.is_read_only() && !self.is_closed() {
            self.vte().feed_child(text.as_bytes());
        }
    }

    /// Put a command at the prompt. False if something else is in front.
    pub fn run_command(&self, text: &str, enter: bool) -> bool {
        if self.is_read_only() || self.running_command().is_some() {
            return false;
        }
        self.vte().paste_text(text);
        if enter {
            self.vte().feed_child(b"\r");
        }
        self.vte().grab_focus();
        true
    }

    /// Scroll to the previous or next command that failed.
    pub fn jump_failure(&self, back: bool) -> bool {
        let imp = self.imp();
        let here = imp.failure.get();
        let row = {
            let commands = imp.commands.borrow();
            let mut failed = commands
                .iter()
                .filter(|command| command.code != 0)
                .filter_map(|command| command.row);
            if back {
                failed.rfind(|row| here.is_none_or(|here| *row < here))
            } else {
                failed.find(|row| here.is_some_and(|here| *row > here))
            }
        };
        let Some(row) = row else { return false };
        imp.failure.set(Some(row));
        self.scroll_to_row(row);
        true
    }

    fn adjustment(&self) -> gtk::Adjustment {
        self.vte().vadjustment().unwrap_or_default()
    }

    fn scroll_to_end(&self) {
        let adjustment = self.adjustment();
        adjustment.set_value(adjustment.upper() - adjustment.page_size());
    }

    fn scroll_to_row(&self, row: i64) {
        let adjustment = self.adjustment();
        let bottom = adjustment.upper() - adjustment.page_size();
        let cursor = self.vte().cursor_position().1;
        // The top row of the screen
        let first = (cursor - self.vte().row_count() + 1).max(0);
        let wanted = bottom - (first - row) as f64;
        adjustment.set_value(wanted.min(bottom).max(adjustment.lower()));
    }

    /// Scroll to the previous or next command.
    pub fn jump_command(&self, back: bool) -> bool {
        let imp = self.imp();
        let choices: Vec<String> = {
            let prompts = imp.prompts.borrow();
            let escaped = prompts
                .iter()
                .map(|p| glib::Regex::escape_string(p.as_str()));
            escaped.map(String::from).collect()
        };
        if choices.is_empty() {
            return false;
        }
        let vte = self.vte();
        let pattern = format!("^(?:{})", choices.join("|"));
        let Ok(regex) = vte::Regex::for_search(&pattern, UTF | MULTILINE) else {
            return false;
        };
        vte.search_set_regex(Some(&regex), 0);
        vte.search_set_wrap_around(false);
        if !imp.jumping.get() {
            vte.unselect_all();
            self.scroll_to_end();
            if back {
                // The first match is the prompt being typed at.
                vte.search_find_previous();
            }
        }
        let found = if back {
            vte.search_find_previous()
        } else {
            vte.search_find_next()
        };
        imp.jumping.set(true);
        vte.search_set_wrap_around(true);
        found
    }

    /// What the last finished command printed. With `command`, the line it was
    /// typed on is kept as well.
    pub fn last_output(&self, command: bool) -> Option<String> {
        let imp = self.imp();
        let text = self.all_text();
        let lines: Vec<&str> = text.split('\n').collect();
        let prompts = imp.prompts.borrow();
        let is_prompt = |line: &str| prompts.iter().any(|p| line.starts_with(p.as_str()));
        let mut starts = (0..lines.len()).rev().filter(|at| is_prompt(lines[*at]));
        let last = starts.next()?;
        let start = starts.next()? + usize::from(!command);
        let end = last.saturating_sub(imp.prompt_height.get().saturating_sub(1));
        let output = lines.get(start..end)?.join("\n");
        let output = output.trim_end();
        (!output.is_empty()).then(|| output.to_string())
    }

    pub fn set_read_only(&self, value: bool) {
        self.imp().read_only.set(value);
        self.vte().set_input_enabled(!value);
        self.queue_refresh();
    }

    /// Repair the display. With `clear`, erase it and the scrollback as well.
    pub fn reset(&self, clear: bool) {
        let imp = self.imp();
        self.vte().reset(true, clear);
        self.vte().search_set_wrap_around(true);
        if !clear {
            return;
        }
        if self.pid() != 0 && !self.is_read_only() && self.running_command().is_none() {
            self.vte().feed_child(b"\x0c"); // ask the shell to redraw its prompt
        }
        // Rows noted before no longer point at anything.
        imp.commands.borrow_mut().clear();
        imp.pending.take();
        imp.prompt_row.set(None);
        self.note_prompt_soon(300);
    }

    // The life of the shell

    fn spawn(
        &self,
        environment: &Environment,
        command: Option<Vec<OsString>>,
        shell: Option<PathBuf>,
    ) {
        let imp = self.imp();
        let mut environment = environment.clone();
        environment.retain(|name, _| !STALE.iter().any(|stale| name == stale));
        let shell = shell.unwrap_or_else(|| shells::for_new_tabs(&environment));
        environment.insert("SHELL".into(), shell.clone().into());
        environment.insert("COLORTERM".into(), "truecolor".into());
        environment.insert("TERM".into(), "xterm-256color".into());
        if command.is_none() {
            imp.starting.set(Some(Instant::now()));
        }
        let files = app::shell_files();
        let command = command
            .unwrap_or_else(|| integration::launch(&shell, files.as_deref(), &mut environment));
        imp.shell.replace(shell);
        let folder = imp.start_folder.borrow().clone();
        let session = self.downgrade();
        vte_extra::spawn(self.vte(), &folder, &command, &environment, move |result| {
            match (session.upgrade(), result) {
                (Some(session), result) => session.started(result),
                // The tab has gone. Do not leave its shell behind.
                (None, Ok(pid)) => process::hang_up(pid),
                (None, Err(_)) => {}
            }
        });
    }

    fn started(&self, result: Result<i32, String>) {
        self.stop_spinner();
        match result {
            Ok(pid) => {
                self.imp().pid.set(pid);
                if self.is_closed() {
                    process::hang_up(pid);
                }
                self.queue_refresh();
            }
            Err(message) => {
                let message = format!("\r\nCould not start the shell: {message}\r\n");
                self.vte().feed(message.as_bytes());
            }
        }
    }

    fn stop_spinner(&self) {
        let imp = self.imp();
        imp.spinner_timer.cancel();
        imp.spinner.stop();
        imp.spinner.set_visible(false);
    }

    pub fn close(&self) {
        let imp = self.imp();
        if imp.closed.replace(true) {
            return;
        }
        self.stop_spinner();
        imp.refresh_timer.cancel();
        imp.prompt_timer.cancel();
        process::hang_up(self.pid());
        // The PTY closes when the widget is dropped. Do not detach it by hand
        // with set_pty(None): VTE 0.84 crashes.
        for handler in imp.handlers.take() {
            self.vte().disconnect(handler);
        }
    }

    // State

    fn terminal_descriptor(&self) -> Option<i32> {
        use std::os::fd::AsRawFd;
        Some(self.vte().pty()?.fd().as_raw_fd())
    }

    /// The process group in front of the shell, or None at the prompt.
    fn front(&self) -> Option<i32> {
        let shell = self.pid();
        if shell == 0 {
            return None;
        }
        let group = process::foreground(self.terminal_descriptor()?);
        (group > 0 && group != shell).then_some(group)
    }

    /// Name of the program in front of the shell, or None at the prompt.
    pub fn running_command(&self) -> Option<String> {
        let group = self.front()?;
        Some(process::name(group).unwrap_or_else(|| "a process".into()))
    }

    /// Note whether the program in front is an ssh session or runs as root.
    pub fn look_who_is_in_front(&self) {
        let (mut host, mut root) = (None, false);
        if let Some(group) = self.front() {
            let name = process::name(group).unwrap_or_default();
            root = process::my_user() != 0
                && (["sudo", "su", "doas", "pkexec"].contains(&name.as_str())
                    || process::owner(group) == Some(0));
            if name == "ssh" || name == "mosh-client" {
                let words = process::arguments(group);
                host = paths::ssh_host(words.get(1..).unwrap_or_default());
            }
        }
        self.imp().ssh_host.replace(host);
        self.imp().is_root.set(root);
    }

    pub fn ssh_host(&self) -> Option<String> {
        self.imp().ssh_host.borrow().clone()
    }

    pub fn is_root(&self) -> bool {
        self.imp().is_root.get()
    }

    /// True while a program reads a line without showing what is typed.
    pub fn is_asking_for_password(&self) -> bool {
        self.front().is_some()
            && self
                .terminal_descriptor()
                .is_some_and(process::hides_typing)
    }

    /// True if closing would end something besides an idle shell.
    pub fn has_jobs(&self) -> bool {
        // What a shell runs while it starts is not the user's.
        let starting = self.imp().starting.get();
        if starting.is_some_and(|since| since.elapsed() < STARTING) {
            return false;
        }
        let shell = self.pid();
        shell != 0
            && process::session_members(shell)
                .iter()
                .any(|pid| *pid != shell)
    }

    pub fn folder(&self) -> PathBuf {
        // The shell reports its folder at each prompt. While a command runs
        // that report can be old (`cd x; make`), so ask the system instead.
        let reported = vte_extra::reported_folder(self.vte());
        if let Some(uri) = reported.filter(|_| self.front().is_none()) {
            if let Some(path) = gio::File::for_uri(&uri).path() {
                return path;
            }
        }
        let shell = self.pid();
        let known = if shell != 0 {
            process::folder(shell)
        } else {
            None
        };
        known.unwrap_or_else(|| self.imp().start_folder.borrow().clone())
    }

    /// The folder or program, short enough for a tab.
    pub fn automatic_label(&self) -> String {
        self.look_who_is_in_front();
        if let Some(command) = self.running_command() {
            if let Some(host) = self.ssh_host() {
                return format!("ssh: {host}");
            }
            if ["ssh", "tmux", "screen", "mosh-client"].contains(&command.as_str()) {
                let title = self.vte().dup_termprop_string(vte_extra::TITLE).0;
                let title = title.filter(|title| !title.is_empty());
                return title.map_or(command, String::from);
            }
            return command;
        }
        short_folder(&self.folder(), &dirs::home())
    }

    /// Join bursts of output into one update of the label.
    fn queue_refresh(&self) {
        if self.is_closed() {
            return;
        }
        self.imp().refresh_timer.start_unless_waiting(
            200,
            glib::clone!(
                #[weak(rename_to = session)]
                self,
                move || session.tell(Event::Changed)
            ),
        );
    }

    // Finding and copying

    /// Start a new search from the newest output. An error means the
    /// expression is not finished yet.
    pub fn search(&self, text: &str, case: bool, regex: bool) -> Result<bool, glib::Error> {
        let imp = self.imp();
        imp.case.set(case);
        imp.regex.set(regex);
        imp.position.set(0);
        imp.jumping.set(false);
        imp.needle.replace(text.to_string());
        self.vte().unselect_all();
        if text.is_empty() {
            self.vte().search_set_regex(None, 0);
            return Ok(false);
        }
        if let Err(error) = self.use_needle() {
            imp.needle.take();
            self.vte().search_set_regex(None, 0);
            return Err(error);
        }
        self.scroll_to_end();
        let found = self.vte().search_find_previous();
        if found {
            imp.position.set(self.match_count().1);
        }
        Ok(found)
    }

    pub fn stop_search(&self) {
        let _ = self.search("", false, false);
    }

    fn pattern(&self) -> String {
        let needle = self.imp().needle.borrow();
        if self.imp().regex.get() {
            needle.clone()
        } else {
            glib::Regex::escape_string(needle.as_str()).into()
        }
    }

    fn use_needle(&self) -> Result<(), glib::Error> {
        let mut flags = UTF | MULTILINE;
        if !self.imp().case.get() {
            flags |= CASELESS;
        }
        let regex = vte::Regex::for_search(&self.pattern(), flags)?;
        self.vte().search_set_regex(Some(&regex), 0);
        Ok(())
    }

    fn step(&self, newer: bool) -> bool {
        let imp = self.imp();
        // Jumping between commands replaced the expression.
        if imp.jumping.get() && !imp.needle.borrow().is_empty() {
            imp.jumping.set(false);
            let _ = self.use_needle();
        }
        let found = if newer {
            self.vte().search_find_next()
        } else {
            self.vte().search_find_previous()
        };
        let lines = self.match_count().1;
        let position = imp.position.get();
        if found && position > 0 && lines > 0 {
            imp.position.set(match (newer, position) {
                (true, at) if at >= lines => 1,
                (true, at) => at + 1,
                (false, 1) => lines,
                (false, at) => at - 1,
            });
        }
        found
    }

    pub fn find_next(&self) -> bool {
        self.step(true)
    }

    pub fn find_previous(&self) -> bool {
        self.step(false)
    }

    /// How often the text occurs, and on how many lines. VTE steps by line.
    pub fn match_count(&self) -> (usize, usize) {
        if self.imp().needle.borrow().is_empty() {
            return (0, 0);
        }
        count_matches(&self.pattern(), self.imp().case.get(), &self.all_text())
    }

    pub fn match_position(&self) -> usize {
        self.imp().position.get()
    }

    /// The first row kept and the last, in VTE's rows.
    fn kept_rows(&self) -> (i64, i64) {
        // The scrollbar counts from 0 but the text rows do not, so work
        // backwards from the cursor, which is reported in text rows.
        let adjustment = self.adjustment();
        let cursor = self.vte().cursor_position().1;
        let kept = (adjustment.upper() - adjustment.lower()) as i64;
        ((cursor - kept).max(0), cursor + self.vte().row_count())
    }

    /// Scrollback and screen, with wrapped lines joined.
    pub fn all_text(&self) -> String {
        let (first, last) = self.kept_rows();
        self.rows_as_text(first, last, self.vte().column_count())
    }

    /// Everything kept, as text or as a page with its colours.
    pub fn export(&self, html: bool) -> String {
        if !html {
            return self.all_text().trim_end_matches('\n').to_string() + "\n";
        }
        let (first, last) = self.kept_rows();
        let columns = self.vte().column_count();
        let format = vte::Format::Html;
        let (body, _) = self
            .vte()
            .text_range_format(format, first, 0, last, columns);
        format!(
            "<!doctype html>\n<meta charset=\"utf-8\">\n\
             <body style=\"background:#131313;color:#eeeeee\">\n{}\n",
            body.unwrap_or_default()
        )
    }

    /// Copy the selection. False if there was nothing selected.
    pub fn copy(&self) -> bool {
        let selected = self.vte().has_selection();
        if selected {
            self.vte().copy_clipboard_format(vte::Format::Text);
        }
        selected
    }

    pub fn clear_scrollback(&self) {
        self.vte().feed(b"\x1b[3J");
    }

    pub fn clipboard_or_selection(&self, selection: bool) -> gdk::Clipboard {
        if selection {
            self.vte().primary_clipboard()
        } else {
            self.vte().clipboard()
        }
    }
}

/// `~` for home, and only the last two parts of a long path.
pub fn short_folder(folder: &Path, home: &Path) -> String {
    let text = match folder.strip_prefix(home) {
        Ok(rest) if rest.as_os_str().is_empty() => return "~".into(),
        Ok(rest) => format!("~/{}", rest.display()),
        Err(_) => folder.display().to_string(),
    };
    let parts: Vec<&str> = text.split('/').collect();
    match parts.len() {
        0..=3 => text,
        long => parts[long - 2..].join("/"),
    }
}

/// Occurrences of a pattern in a text, and the lines that have one.
pub fn count_matches(pattern: &str, case: bool, text: &str) -> (usize, usize) {
    let mut flags = glib::RegexCompileFlags::OPTIMIZE;
    if !case {
        flags |= glib::RegexCompileFlags::CASELESS;
    }
    let none = glib::RegexMatchFlags::DEFAULT;
    let Ok(Some(regex)) = glib::Regex::new(pattern, flags, none) else {
        return (0, 0);
    };
    let (mut total, mut lines) = (0, 0);
    for line in text.split('\n') {
        let line = glib::GString::from(line);
        let Ok(found) = regex.match_(line.as_gstr(), none) else {
            continue;
        };
        let before = total;
        while found.matches() {
            // An expression can match nothing at all; that is not a find.
            if found.fetch_pos(0).is_some_and(|(from, to)| to > from) {
                total += 1;
            }
            if !matches!(found.next(), Ok(true)) {
                break;
            }
        }
        lines += usize::from(total > before);
    }
    (total, lines)
}

pub fn is_full_screen(program: Option<&str>) -> bool {
    program.is_some_and(|name| FULL_SCREEN.contains(&name))
}
