//! Actions in any order, and at awkward moments. A mistake in how the parts of
//! the app call each other would end the test here.

use xorez_terminal::app::Application;
use xorez_terminal::commands::GROUPS;
use xorez_terminal::system::{stand_in, Effect};
use xorez_terminal::window::Window;

use crate::help::*;
use crate::Stage;

/// Numbers that look random but are the same on every run.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % sides as u64) as usize
    }
}

fn windows(app: &Application) -> Vec<Window> {
    let windows = app.windows_in_order();
    windows
        .into_iter()
        .filter(|w| w.current().is_some())
        .collect()
}

pub fn run(stage: &mut Stage) {
    // Saving asks with a dialog of the system, and the rest would end the test.
    let not_now = [
        "win.save-output",
        "win.export-html",
        "win.close-window",
        "app.quit",
    ];
    let actions: Vec<&str> = GROUPS
        .iter()
        .flat_map(|(_, commands)| commands.iter().filter_map(|command| command.action))
        .filter(|action| !not_now.contains(action))
        .collect();
    stand_in(|s| {
        s.release = Some(None);
        s.default_terminal = Some(None);
        s.installed_as = Some(None);
    });

    let mut dice = Dice(20_260_101);
    let mut tried = std::collections::BTreeSet::new();
    for step in 0..700 {
        let mut open = windows(&stage.app);
        if open.is_empty() {
            // The last tab was closed, and its window with it.
            open.push(stage.app.open_window(None));
            pump(0.5);
        }
        if !open.contains(&stage.window) {
            stage.window = open[0].clone();
        }
        let window = &open[dice.roll(open.len())];
        match dice.roll(12) {
            0 => close_dialog(window),
            1 => {
                if question(window).is_some() {
                    let choice = ["yes", "cancel", "save"][dice.roll(3)];
                    answer(window, choice);
                }
            }
            2 => {
                let typed = ["echo hi\n", "false\n", "sleep 1\n", "\x03", "\x1b[A\n"];
                send(&current(window), typed[dice.roll(typed.len())], 0.0);
            }
            _ => {
                let action = actions[dice.roll(actions.len())];
                tried.insert(action);
                window.run(action);
            }
        }
        if dice.roll(3) == 0 {
            pump(0.05);
        }
        // Keep the number of shells reasonable.
        if step % 40 == 39 {
            for other in others(&stage.app, &stage.window) {
                other.destroy_now();
            }
            stage.tidy();
        }
    }
    pump(1.0);
    stage.window = stage.app.open_window(None);
    pump(1.5);
    stage.tidy();
    let missed: Vec<_> = actions
        .iter()
        .filter(|action| !tried.contains(**action))
        .collect();
    check(
        "every action was tried in some order",
        missed.is_empty(),
        &missed,
    );
    send(&stage.tab(), "\x15echo still-'fine'\n", 1.0);
    let fine = expect(&stage.tab(), "still-fine");
    check(
        "still works after 700 random steps",
        fine,
        text(&stage.tab()),
    );
    let left = effects()
        .into_iter()
        .filter(|effect| *effect == Effect::Quit)
        .count();
    check("none of them left the app", left == 0, left);
    stand_in(|s| {
        s.release = None;
        s.default_terminal = None;
        s.installed_as = None;
    });
}
