use std::ffi::OsString;
use std::process::ExitCode;
use std::time::Duration;

use gtk::glib;
use gtk::prelude::*;
use xorez_terminal::{app::Application, defaultterm, dirs, identity, options};

fn main() -> ExitCode {
    let argv: Vec<OsString> = std::env::args_os().collect();
    if let Some(answer) = options::answer(&argv) {
        print!("{answer}");
        return ExitCode::SUCCESS;
    }
    xorez_terminal::migrate::run(&dirs::config(), &dirs::state());
    // Used by scripts/default-terminal.sh.
    match argv.get(1).and_then(|word| word.to_str()) {
        Some("--set-default") => return set_default(),
        Some("--unset-default") => {
            defaultterm::forget(&dirs::config());
            return ExitCode::SUCCESS;
        }
        _ => {}
    }
    options::put_theme_aside();
    let argv = options::protect(argv);
    let mut tries = 0;
    loop {
        let app = Application::new(identity::APP_ID);
        let code = app.run_with_args_os(&argv);
        // The window was handed to a copy that was just closing. Once that has
        // gone, this one can open it.
        let lost = code == glib::ExitCode::FAILURE && !app.has_started();
        if !lost || tries == 5 {
            return ExitCode::from(code.get());
        }
        tries += 1;
        std::thread::sleep(Duration::from_millis(200));
    }
}

fn set_default() -> ExitCode {
    if let Err(error) = defaultterm::set_default(&dirs::config(), &defaultterm::desktop()) {
        eprintln!("Could not change it: {error}");
        return ExitCode::FAILURE;
    }
    match defaultterm::current() {
        Some(now) if !defaultterm::is_this_app(&now) => {
            println!("Added to your lists, but {now} still opens first.");
            ExitCode::FAILURE
        }
        _ => {
            println!("{} is now your preferred terminal.", identity::NAME);
            ExitCode::SUCCESS
        }
    }
}
