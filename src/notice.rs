//! A small message over the terminal that fades out by itself.

use gtk::glib;

use crate::theme::label;
use crate::timer::Timer;

pub struct Notice {
    pub widget: gtk::Revealer,
    label: gtk::Label,
    timer: Timer,
}

impl Default for Notice {
    fn default() -> Self {
        let label = label("", "notice");
        let widget = gtk::Revealer::builder()
            .transition_type(gtk::RevealerTransitionType::Crossfade)
            .transition_duration(160)
            .can_target(false)
            .halign(gtk::Align::Center)
            .valign(gtk::Align::End)
            .child(&label)
            .build();
        Notice {
            widget,
            label,
            timer: Timer::default(),
        }
    }
}

impl Notice {
    /// Replace whatever is showing, so repeated actions never queue up.
    pub fn show(&self, text: &str) {
        self.label.set_text(text);
        self.widget.set_reveal_child(true);
        self.timer.start(
            1600,
            glib::clone!(
                #[weak(rename_to = widget)]
                self.widget,
                move || widget.set_reveal_child(false)
            ),
        );
    }

    pub fn text(&self) -> String {
        self.label.text().into()
    }

    pub fn cancel(&self) {
        self.timer.cancel();
    }
}
