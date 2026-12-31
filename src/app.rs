//! The application: windows, remembered tabs, and starting it again.

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashSet;
use std::ffi::OsString;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::{gio, glib};

use crate::integration::ShellFiles;
use crate::options::{self, Environment, Options};
use crate::store::{self, SavedTab, SavedWindow};
use crate::system::{self, Effect};
use crate::terminal::Session;
use crate::timer::Timer;
use crate::window::Window;
use crate::{dirs, identity, shells, shortcuts, theme, update, userdata};

type Fingerprint = Option<(u64, i64, u64)>;

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Application {
        pub environment: OnceCell<Rc<Environment>>,
        pub shell_files: RefCell<Option<ShellFiles>>,
        pub save_timer: Timer,
        pub saved: RefCell<Option<Vec<SavedWindow>>>,
        /// Set once the saved tabs must not change.
        pub frozen: Cell<bool>,
        /// A window worth saving has existed.
        pub remembering: Cell<bool>,
        /// Recently closed, newest last.
        pub closed_tabs: RefCell<Vec<SavedTab>>,
        pub closed_windows: RefCell<Vec<SavedWindow>>,
        /// Terminals already reported as waiting for a password.
        pub alerted: RefCell<HashSet<u32>>,
        pub program: OnceCell<PathBuf>,
        pub version_seen: Cell<Fingerprint>,
        pub updated: Cell<bool>,
        pub shells: RefCell<Option<shells::State>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Application {
        const NAME: &'static str = "SlashApplication";
        type Type = super::Application;
        type ParentType = adw::Application;
    }

    impl ObjectImpl for Application {}

    impl ApplicationImpl for Application {
        fn startup(&self) {
            self.parent_startup();
            self.obj().start();
        }

        fn command_line(&self, line: &gio::ApplicationCommandLine) -> glib::ExitCode {
            let environment = options::environment(line.environ());
            match self
                .obj()
                .launch(&line.arguments(), line.cwd(), environment)
            {
                Ok(()) => glib::ExitCode::SUCCESS,
                Err(message) => {
                    line.printerr_literal(&format!("{message}\n{}", options::usage()));
                    glib::ExitCode::from(2)
                }
            }
        }

        fn shutdown(&self) {
            self.obj().stop();
            self.parent_shutdown();
        }
    }

    impl GtkApplicationImpl for Application {}
    impl AdwApplicationImpl for Application {}
}

glib::wrapper! {
    pub struct Application(ObjectSubclass<imp::Application>)
        @extends adw::Application, gtk::Application, gio::Application,
        @implements gio::ActionGroup, gio::ActionMap;
}

/// The folder with the shell files, while the app runs.
pub fn shell_files() -> Option<PathBuf> {
    let app = Application::get();
    let files = app.imp().shell_files.borrow();
    files.as_ref().map(|files| files.folder().to_path_buf())
}

impl Application {
    pub fn new(id: &str) -> Self {
        glib::Object::builder()
            .property("application-id", id)
            .property("flags", gio::ApplicationFlags::HANDLES_COMMAND_LINE)
            .build()
    }

    /// The one application of this process.
    pub fn get() -> Self {
        gio::Application::default()
            .and_downcast()
            .expect("the application is made before anything else")
    }

    fn start(&self) {
        let imp = self.imp();
        glib::set_application_name(identity::NAME);
        gtk::Window::set_default_icon_name(identity::APP_ID);
        theme::install();
        imp.shell_files.replace(ShellFiles::write().ok());
        let own = options::restore_theme(std::env::vars_os().collect());
        let _ = imp.environment.set(Rc::new(own));
        let program = update::program();
        imp.version_seen.set(update::fingerprint(&program));
        let _ = imp.program.set(program);

        let every = |seconds, run: fn(&Self)| {
            let app = self.downgrade();
            glib::timeout_add_local(Duration::from_secs(seconds), move || {
                let Some(app) = app.upgrade() else {
                    return glib::ControlFlow::Break;
                };
                run(&app);
                glib::ControlFlow::Continue
            });
        };
        every(3, Self::check_for_update);
        every(2, Self::check_passwords);
        self.check_shells();
        every(2, Self::check_shells);
        let app = self.downgrade();
        glib::timeout_add_local_once(Duration::from_secs(20), move || {
            if let Some(window) = app.upgrade().and_then(|app| app.front_window()) {
                window.check_releases_daily();
            }
        });

        self.add_app_actions();
        shortcuts::register(self);
        for signal in [libc::SIGINT, libc::SIGTERM, libc::SIGHUP] {
            // Includes logging out and shutting down
            let app = self.downgrade();
            glib_unix::unix_signal_add_local(signal, move || {
                if let Some(app) = app.upgrade() {
                    app.finish();
                }
                glib::ControlFlow::Break
            });
        }
    }

    fn add_app_actions(&self) {
        let add = |name, run: fn(&Self)| {
            let action = gio::SimpleAction::new(name, None);
            action.connect_activate(glib::clone!(
                #[weak(rename_to = app)]
                self,
                move |_, _| run(&app)
            ));
            self.add_action(&action);
        };
        add("new-window", Self::new_window_here);
        add("quit", Self::request_quit);
        add("reopen-window", Self::reopen_window);
        let show = gio::SimpleAction::new("show-tab", Some(glib::VariantTy::UINT32));
        show.connect_activate(glib::clone!(
            #[weak(rename_to = app)]
            self,
            move |_, number| {
                if let Some(number) = number.and_then(|number| number.get::<u32>()) {
                    app.slash_windows().iter().any(|w| w.show_session(number));
                }
            }
        ));
        self.add_action(&show);
    }

    /// Whether windows opened in this process, and not in one already running.
    pub fn has_started(&self) -> bool {
        self.imp().environment.get().is_some()
    }

    fn stop(&self) {
        let imp = self.imp();
        imp.save_timer.cancel();
        for window in self.slash_windows() {
            window.close_every_split();
        }
        imp.shell_files.take();
    }

    /// The environment this process was started with.
    fn environment(&self) -> Rc<Environment> {
        self.imp().environment.get().cloned().unwrap_or_default()
    }

    // Starting

    /// Handle a command line, from this launch or from a later one.
    pub fn launch(
        &self,
        arguments: &[OsString],
        caller: Option<PathBuf>,
        environment: Environment,
    ) -> Result<(), String> {
        let mut options = options::parse(arguments.get(1..).unwrap_or_default())?;
        if let Some(folder) = options.directory.take() {
            let folder = dirs::expand(&folder);
            options.directory = Some(match caller {
                Some(caller) => dirs::normal(&caller.join(folder)),
                None => folder,
            });
        }
        // A second launch is handled here, so use that caller's environment.
        let environment = if environment.is_empty() {
            self.environment()
        } else {
            Rc::new(options::restore_theme(environment))
        };
        self.open(environment, options);
        Ok(())
    }

    fn open(&self, environment: Rc<Environment>, options: Options) {
        let window = self.front_window();
        if options.toggle {
            if let Some(window) = &window {
                return toggle(window, system::is_looking_at(window.upcast_ref()));
            }
        }
        let plain =
            options.directory.is_none() && options.command.is_none() && options.title.is_empty();
        let Options {
            directory,
            command,
            title,
            ..
        } = options;
        if let Some(window) = window.filter(|_| options.tab || options.split.is_some()) {
            if let Some(vertical) = options.split {
                let added =
                    window.split_tab(&environment, directory.clone(), vertical, command.clone());
                if added.is_some() {
                    return window.present();
                }
            }
            window.open_tab(&environment, directory, command, &title);
            return window.present();
        }
        if plain && self.slash_windows().is_empty() && self.restore(&environment) {
            return;
        }
        // Tabs opened for one task are not kept for the next time.
        let persist = directory.is_none() && command.is_none();
        let window = self.make_window(environment.clone(), persist);
        window.open_tab(&environment, directory, command, &title);
        window.present();
    }

    pub fn open_window(&self, folder: Option<PathBuf>) -> Window {
        let environment = self.environment();
        let window = self.make_window(environment.clone(), true);
        window.open_tab(&environment, folder, None, "");
        window.present();
        window
    }

    pub(crate) fn make_window(&self, environment: Rc<Environment>, persist: bool) -> Window {
        let imp = self.imp();
        if persist {
            imp.remembering.set(true);
            imp.frozen.set(false);
        }
        let window = Window::new(self, environment, persist);
        window.show_update_banner(imp.updated.get());
        window
    }

    fn new_window_here(&self) {
        let front = self.front_window();
        let environment = front
            .as_ref()
            .map_or_else(|| self.environment(), Window::environment);
        let persist = front.as_ref().is_none_or(Window::is_remembered);
        let folder = front.and_then(|w| w.current()).map(|s| s.folder());
        let window = self.make_window(environment.clone(), persist);
        window.open_tab(&environment, folder, None, "");
        window.present();
    }

    /// This app's windows, the last used first.
    pub fn slash_windows(&self) -> Vec<Window> {
        self.windows()
            .into_iter()
            .filter_map(|window| window.downcast().ok())
            .collect()
    }

    /// This app's windows, the oldest first.
    pub fn windows_in_order(&self) -> Vec<Window> {
        let mut windows = self.slash_windows();
        windows.sort_by_key(ApplicationWindowExt::id);
        windows
    }

    fn front_window(&self) -> Option<Window> {
        let active = self.active_window().and_downcast::<Window>();
        active.or_else(|| self.slash_windows().into_iter().next())
    }

    // Closed tabs and windows

    pub fn remember_closed(&self, tab: SavedTab) {
        let mut closed = self.imp().closed_tabs.borrow_mut();
        closed.push(tab);
        let extra = closed.len().saturating_sub(10);
        closed.drain(..extra);
    }

    pub fn take_closed(&self) -> Option<SavedTab> {
        self.imp().closed_tabs.borrow_mut().pop()
    }

    fn reopen_window(&self) {
        let window = self.imp().closed_windows.borrow_mut().pop();
        match (window, self.front_window()) {
            (Some(window), _) => self.open_layout(&self.environment(), &window),
            (None, Some(front)) => front.notice("No closed window to reopen"),
            (None, None) => {}
        }
    }

    // Password prompts out of view

    /// Tell once about each password prompt in a tab that is not in view.
    pub fn check_passwords(&self) {
        for window in self.slash_windows() {
            let looking = system::is_looking_at(window.upcast_ref());
            for split in window.splits() {
                let in_view = looking && window.current_split().as_ref() == Some(&split);
                for pane in split.panes() {
                    let mut alerted = self.imp().alerted.borrow_mut();
                    if !pane.is_asking_for_password() {
                        alerted.remove(&pane.number());
                    } else if !in_view && alerted.insert(pane.number()) {
                        drop(alerted);
                        tell_about_password(&window, &split.label(), &pane);
                    }
                }
            }
        }
    }

    // Shells

    /// Keep up with shells being installed, removed or made the login shell.
    pub fn check_shells(&self) {
        let now = shells::State::now(&self.environment());
        let before = self.imp().shells.replace(Some(now.clone()));
        let mut said = None;
        if let Some(saved) = userdata::load().shell.map(PathBuf::from) {
            if shells::chosen().is_none() {
                shells::choose(None);
                said = Some(format!(
                    "{} was removed. New tabs use {}",
                    shells::name_of(&saved),
                    shells::name_of(&now.login)
                ));
            } else if shells::same(&saved, &now.login) {
                shells::choose(None);
            }
        }
        let Some(before) = before else {
            return;
        };
        if said.is_none() && before.login != now.login {
            said = Some(format!(
                "Your login shell is now {}",
                shells::name_of(&now.login)
            ));
        }
        if before == now && said.is_none() {
            return;
        }
        for window in self.slash_windows() {
            if let Some(dialog) = window.shell_dialog() {
                dialog.refresh();
            }
        }
        if let (Some(text), Some(window)) = (said, self.front_window()) {
            window.notice(&text);
        }
    }

    // Updates

    pub fn check_for_update(&self) {
        let imp = self.imp();
        let Some(program) = imp.program.get() else {
            return;
        };
        let now = update::fingerprint(program);
        if now.is_some() && now != imp.version_seen.get() && !imp.updated.get() {
            self.set_updated(true);
        }
    }

    pub fn set_updated(&self, updated: bool) {
        self.imp().updated.set(updated);
        for window in self.slash_windows() {
            window.show_update_banner(updated);
        }
    }

    /// Close and start again, with the same tabs.
    pub fn restart(&self, window: &Window) {
        let app = self.clone();
        let now = move || {
            if !system::recorded(&Effect::Restart) {
                let program = app.imp().program.get().cloned().unwrap_or_default();
                let environment = app.environment();
                let pid = std::process::id();
                let _ = update::relaunch_command(&program, &environment, pid).spawn();
            }
            app.finish();
        };
        if self.busy_count() > 0 {
            window.ask_to_close(
                &format!("Restart {}?", identity::NAME),
                "Tabs and folders come back. Running processes will be ended.",
                "Restart",
                now,
            );
        } else {
            now();
        }
    }

    // Remembering tabs

    /// Open the tabs from last time. False if there are none.
    pub fn restore(&self, environment: &Rc<Environment>) -> bool {
        let saved = store::load(&store::path());
        for window in &saved {
            self.open_layout(environment, window);
        }
        !saved.is_empty()
    }

    fn open_layout(&self, environment: &Rc<Environment>, layout: &SavedWindow) {
        let window = self.make_window(environment.clone(), true);
        window.set_default_size(layout.width, layout.height);
        for tab in &layout.tabs {
            window.open_saved(environment, tab);
        }
        let selected = layout.selected.min(layout.tabs.len().saturating_sub(1));
        window.select_tab(selected as i32);
        window.present();
        // Once it has been drawn
        glib::timeout_add_local_once(
            Duration::from_millis(400),
            glib::clone!(
                #[weak]
                window,
                move || window.reveal_tab()
            ),
        );
    }

    /// Save soon, so a freeze or power cut loses very little.
    pub fn schedule_save(&self) {
        let imp = self.imp();
        if imp.frozen.get() || !imp.remembering.get() {
            return;
        }
        imp.save_timer.start_unless_waiting(
            1500,
            glib::clone!(
                #[weak(rename_to = app)]
                self,
                move || app.save_now()
            ),
        );
    }

    fn save_now(&self) {
        let imp = self.imp();
        if imp.frozen.get() || !imp.remembering.get() {
            return;
        }
        let windows: Vec<SavedWindow> = self
            .windows_in_order()
            .iter()
            .filter(|window| window.is_remembered())
            .map(Window::snapshot)
            .filter(|window| !window.tabs.is_empty())
            .collect();
        if imp.saved.borrow().as_ref() == Some(&windows) {
            return;
        }
        if windows.is_empty() {
            store::forget(&store::path());
        } else {
            store::save(&store::path(), &windows);
        }
        imp.saved.replace(Some(windows));
    }

    /// A window is about to close, with its tabs still open.
    pub(crate) fn window_closing(&self, window: &Window) {
        let layout = window.snapshot();
        if !layout.tabs.is_empty() {
            let mut closed = self.imp().closed_windows.borrow_mut();
            closed.push(layout);
            let extra = closed.len().saturating_sub(5);
            closed.drain(..extra);
        }
        let others = self
            .slash_windows()
            .iter()
            .any(|other| other != window && other.is_remembered() && !other.pages().is_empty());
        if window.is_remembered() && !others {
            // The last one: keep its tabs, or forget them if it has none left.
            self.save_now();
            self.imp().frozen.set(true);
        }
    }

    pub fn forget_tabs(&self) {
        self.imp().frozen.set(true);
        self.imp().saved.take();
        store::forget(&store::path());
    }

    // Leaving

    fn busy_count(&self) -> usize {
        self.slash_windows().iter().map(Window::busy_count).sum()
    }

    pub fn request_quit(&self) {
        let busy = self.busy_count();
        let Some(window) = self.front_window().filter(|_| busy > 0) else {
            return self.finish();
        };
        let what = match busy {
            1 => "1 running process".to_string(),
            busy => format!("{busy} tabs with running processes"),
        };
        let app = self.clone();
        window.ask_to_close(
            &format!("Quit {}?", identity::NAME),
            &format!("Quitting will end {what}."),
            "Quit",
            move || app.finish(),
        );
    }

    /// Keep the tabs for next time, then leave.
    pub fn finish(&self) {
        self.save_now();
        self.imp().frozen.set(true);
        self.leave();
    }

    pub(crate) fn leave(&self) {
        for window in self.slash_windows() {
            window.destroy_now();
        }
        system::perform(Effect::Quit, None);
    }
}

/// Show a window, or minimise it if it is the one in front.
pub fn toggle(window: &Window, in_front: bool) {
    if in_front {
        window.minimize();
    } else {
        window.unminimize();
        window.present();
    }
}

fn tell_about_password(window: &Window, label: &str, pane: &Session) {
    system::perform(
        Effect::Notify {
            id: format!("password-{}", pane.number()),
            title: "Waiting for a password".into(),
            body: label.into(),
            terminal: pane.number(),
        },
        Some(window.upcast_ref()),
    );
}
