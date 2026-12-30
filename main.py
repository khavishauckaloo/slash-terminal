#!/usr/bin/python3
"""Entry point."""

import json
import os
import sys


def main():
    # Shells inherit the environment exactly as it was. The changes below only
    # stop a forced GTK theme from restyling this process.
    # They are kept aside under one name, so they also survive the trip from a
    # second launch to the running instance.
    saved = {name: os.environ.pop(name)
             for name in ("GTK_THEME", "ADW_DEBUG_COLOR_SCHEME",
                          "ADW_DEBUG_ACCENT_COLOR", "ADW_DEBUG_HIGH_CONTRAST")
             if name in os.environ}
    if saved:
        os.environ["SLASH_TERMINAL_SAVED_ENV"] = json.dumps(saved)

    try:
        import gi
        gi.require_version("Gtk", "4.0")
        gi.require_version("Adw", "1")
        gi.require_version("Vte", "3.91")
        from application import app
    except (ImportError, ValueError) as error:
        print(f"Missing dependency: {error}\n"
              "Install: sudo apt install python3-gi gir1.2-gtk-4.0 "
              "gir1.2-adw-1 gir1.2-vte-3.91", file=sys.stderr)
        return 1

    status = app.run(sys.argv)
    if status is not None:
        return status
    return app.Application().run(app.protect(sys.argv))


if __name__ == "__main__":
    sys.exit(main())
