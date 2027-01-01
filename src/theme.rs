//! The single, fixed look of the application.
//!
//! Every colour and the terminal font live here. Nothing is read from a
//! settings file, so the look cannot change between runs. Surfaces and text are
//! the ones khavishauckaloo.github.io uses, with a muted green accent.

use adw::prelude::*;
use gtk::{gdk, glib, pango};
use vte::prelude::*;

const BG: &str = "#131313"; // window and header
const CARD: &str = "#181818"; // terminal surface, menus, dialogs
const FG: &str = "#eeeeee";
const ACCENT: &str = "#c45cff";
const ON_ACCENT: &str = "#111111";
const SELECTION: &str = "#3d2552";

const COLORS: [(&str, &str); 9] = [
    ("bg", BG),
    ("card", CARD),
    ("fg", FG),
    ("muted", "#a0a0a0"),
    ("line", "#47285f"),
    ("accent", ACCENT),
    ("accent_hover", "#d385ff"),
    ("accent_soft", "#2b1c3a"),
    ("on_accent", ON_ACCENT),
];

/// ANSI 0 to 15: black, red, green, yellow, blue, magenta, cyan, white, then
/// bright. Muted so they sit with the interface but keep every hue distinct.
const ANSI: [&str; 16] = [
    "#4a4a4a", "#dd8b7c", "#8fbf9f", "#d6b97a", "#8fb0d6", "#c79ac0", "#86c2c4", "#c4c4c4",
    "#808080", "#eda294", "#a8d4b6", "#e8ce93", "#a9c6e8", "#dab1d4", "#a0d8da", "#ffffff",
];

const FONT: &str = "Liberation Mono,Ubuntu Mono,monospace 11.5";
const LINE_HEIGHT: f64 = 1.18;
const SCROLLBACK_LINES: i64 = 10_000;

const STYLESHEET: &str = include_str!("../styles/application.css");

/// The pictures drawn inside the window. They are PNG because GTK reads that by
/// itself. For SVG it starts a separate, sandboxed loader, which some systems
/// do not allow.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Picture {
    App,
    Finished,
    Failed,
    Pin,
}

thread_local! {
    static PICTURES: [Option<gdk::Texture>; 4] = {
        let read = |bytes: &'static [u8]| {
            gdk::Texture::from_bytes(&glib::Bytes::from_static(bytes)).ok()
        };
        [
            read(include_bytes!("../assets/icons/xorez-terminal.png")),
            read(include_bytes!("../assets/icons/dot-ok.png")),
            read(include_bytes!("../assets/icons/dot-fail.png")),
            read(include_bytes!("../assets/icons/dot-pin.png")),
        ]
    };
}

pub fn picture(which: Picture) -> Option<gdk::Texture> {
    PICTURES.with(|pictures| pictures[which as usize].clone())
}

fn color(value: &str) -> gdk::RGBA {
    value.parse().expect("colours in this file are valid")
}

pub fn css() -> String {
    let mut css = String::new();
    for (name, value) in COLORS {
        css += &format!("@define-color xorez_{name} {value};\n");
    }
    // libadwaita reads these names. Set here, the desktop's accent is ignored.
    for (name, value) in [
        ("accent_bg_color", ACCENT),
        ("accent_color", ACCENT),
        ("accent_fg_color", ON_ACCENT),
    ] {
        css += &format!("@define-color {name} {value};\n");
    }
    if gtk::minor_version() >= 16 {
        css += &format!(
            ":root{{--accent-bg-color:{ACCENT};--accent-color:{ACCENT};\
             --accent-fg-color:{ON_ACCENT};}}\n"
        );
    }
    css + STYLESHEET
}

/// Apply the look to this process only. The desktop theme is not touched.
pub fn install() {
    adw::StyleManager::default().set_color_scheme(adw::ColorScheme::ForceDark);
    let provider = gtk::CssProvider::new();
    provider.load_from_string(&css());
    if let Some(display) = gdk::Display::default() {
        // Above the user's own gtk.css, so personal tweaks cannot restyle it.
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_USER + 1,
        );
    }
}

pub fn style_terminal(terminal: &vte::Terminal) {
    let palette = ANSI.map(color);
    let palette: Vec<&gdk::RGBA> = palette.iter().collect();
    terminal.set_colors(Some(&color(FG)), Some(&color(CARD)), &palette);
    terminal.set_color_cursor(Some(&color(ACCENT)));
    terminal.set_color_cursor_foreground(Some(&color(ON_ACCENT)));
    terminal.set_color_highlight(Some(&color(SELECTION)));
    terminal.set_color_highlight_foreground(Some(&color(FG)));
    terminal.set_color_bold(None);
    terminal.set_bold_is_bright(false);
    terminal.set_font(Some(&pango::FontDescription::from_string(FONT)));
    terminal.set_cell_height_scale(LINE_HEIGHT);
    terminal.set_cursor_shape(vte::CursorShape::Block);
    terminal.set_cursor_blink_mode(vte::CursorBlinkMode::On);
    terminal.set_scrollback_lines(SCROLLBACK_LINES as _);
}

// Small builders used all over the window.

pub fn label(text: &str, class: &str) -> gtk::Label {
    let label = gtk::Label::builder().label(text).build();
    label.add_css_class(class);
    label
}

/// Say what a widget is for a screen reader.
pub fn name_widget(widget: &impl IsA<gtk::Accessible>, name: &str) {
    widget.update_property(&[gtk::accessible::Property::Label(name)]);
}

/// A button with only an icon, named for the mouse and for screen readers.
pub fn icon_button(icon: &str, tip: &str) -> gtk::Button {
    let button = gtk::Button::builder()
        .icon_name(icon)
        .tooltip_text(tip)
        .valign(gtk::Align::Center)
        .build();
    name_widget(&button, tip);
    button
}
