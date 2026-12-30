"""The single, fixed look of the application.

Every colour and the terminal font live here. Nothing is read from a settings
file, so the look cannot change between runs. Surfaces and text are the ones
khavishauckaloo.github.io uses, with a muted green accent.
"""

from pathlib import Path

from gi.repository import Adw, Gdk, GLib, Gtk, Pango, Vte

COLORS = {
    "bg": "#131313",  # window and header
    "card": "#181818",  # terminal surface, menus, dialogs
    "fg": "#eeeeee",
    "muted": "#a0a0a0",
    "line": "#2c2c2c",
    "accent": "#7fb08f",
    "accent_hover": "#97c4a5",
    "accent_soft": "#242424",
    "selection": "#2f4236",
    "on_accent": "#111111",
}

# ANSI 0-15: black, red, green, yellow, blue, magenta, cyan, white, then bright.
# Muted so it sits with the monochrome interface but keeps every hue distinct.
ANSI = (
    "#4a4a4a", "#dd8b7c", "#8fbf9f", "#d6b97a",
    "#8fb0d6", "#c79ac0", "#86c2c4", "#c4c4c4",
    "#808080", "#eda294", "#a8d4b6", "#e8ce93",
    "#a9c6e8", "#dab1d4", "#a0d8da", "#ffffff",
)

FONT = "Liberation Mono,Ubuntu Mono,monospace 11.5"
LINE_HEIGHT = 1.18
SCROLLBACK_LINES = 10_000

ICONS = Path(__file__).resolve().parent.parent / "assets" / "icons"
STYLESHEET = Path(__file__).resolve().parent.parent / "styles" / "application.css"


def picture(name):
    """A picture from assets/icons, or None if it cannot be read.

    GTK reads PNG by itself. For SVG it starts a separate, sandboxed loader,
    which some systems do not allow.
    """
    try:
        return Gdk.Texture.new_from_filename(str(ICONS / f"{name}.png"))
    except GLib.Error:
        return None


def rgba(value):
    color = Gdk.RGBA()
    color.parse(value)
    return color


def install():
    """Apply the look to this process only. The desktop theme is not touched."""
    Adw.StyleManager.get_default().set_color_scheme(Adw.ColorScheme.FORCE_DARK)

    css = "".join(f"@define-color slash_{k} {v};\n" for k, v in COLORS.items())
    # libadwaita also reads the accent; pin it so the desktop accent is ignored.
    for name, key in (("accent_bg_color", "accent"), ("accent_color", "accent"),
                      ("accent_fg_color", "on_accent")):
        css += f"@define-color {name} {COLORS[key]};\n"
    if Gtk.get_minor_version() >= 16:
        css += (":root{"
                f"--accent-bg-color:{COLORS['accent']};"
                f"--accent-color:{COLORS['accent']};"
                f"--accent-fg-color:{COLORS['on_accent']};}}\n")
    css += STYLESHEET.read_text(encoding="utf-8")

    provider = Gtk.CssProvider()
    if hasattr(provider, "load_from_string"):
        provider.load_from_string(css)
    else:
        provider.load_from_data(css, -1)
    # Above the user's own gtk.css, so personal tweaks cannot restyle the app.
    Gtk.StyleContext.add_provider_for_display(
        Gdk.Display.get_default(), provider,
        Gtk.STYLE_PROVIDER_PRIORITY_USER + 1)


def style_terminal(terminal: Vte.Terminal):
    terminal.set_colors(rgba(COLORS["fg"]), rgba(COLORS["card"]),
                        [rgba(c) for c in ANSI])
    terminal.set_color_cursor(rgba(COLORS["accent"]))
    terminal.set_color_cursor_foreground(rgba(COLORS["on_accent"]))
    terminal.set_color_highlight(rgba(COLORS["selection"]))
    terminal.set_color_highlight_foreground(rgba(COLORS["fg"]))
    terminal.set_color_bold(None)
    terminal.set_bold_is_bright(False)
    terminal.set_font(Pango.FontDescription.from_string(FONT))
    terminal.set_cell_height_scale(LINE_HEIGHT)
    terminal.set_cursor_shape(Vte.CursorShape.BLOCK)
    terminal.set_cursor_blink_mode(Vte.CursorBlinkMode.ON)
