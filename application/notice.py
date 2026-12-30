"""A small message over the terminal that fades out by itself."""

from gi.repository import GLib, Gtk


class Notice(Gtk.Revealer):
    def __init__(self):
        super().__init__(transition_type=Gtk.RevealerTransitionType.CROSSFADE,
                         transition_duration=160, can_target=False,
                         halign=Gtk.Align.CENTER, valign=Gtk.Align.END)
        self.label = Gtk.Label()
        self.label.add_css_class("notice")
        self.set_child(self.label)
        self._source = 0

    def show_message(self, text):
        """Replace whatever is showing, so repeated actions never queue up."""
        self.label.set_text(text)
        self.set_reveal_child(True)
        self.cancel()
        self._source = GLib.timeout_add(1600, self._hide)

    def cancel(self):
        if self._source:
            GLib.source_remove(self._source)
            self._source = 0

    def _hide(self):
        self._source = 0
        self.set_reveal_child(False)
        return GLib.SOURCE_REMOVE
