import gi
import sys

gi.require_version("Gtk", "4.0")
from gi.repository import GLib, Gtk

window = Gtk.Window(title="Squiggle native lab", default_width=500, default_height=100)
field = Gtk.TextView()
buffer = field.get_buffer()
buffer.set_text("Hello 😀 wrold")
window.set_child(field)
window.present()
field.grab_focus()
buffer.place_cursor(buffer.get_start_iter())
clipboard = field.get_clipboard()
clipboard.set("saved clipboard")
loop = GLib.MainLoop()


def respond(_, condition):
    line = sys.stdin.readline()
    if not line:
        loop.quit()
        return False
    command = line.rstrip("\n")
    if command == "native":
        print(buffer.get_text(*buffer.get_bounds(), False), int(not buffer.get_has_selection()), flush=True)
    elif command == "clipboard":
        clipboard.read_text_async(None, lambda c, r: print(c.read_text_finish(r), flush=True))
    else:
        clipboard.set(command)
        print("ok", flush=True)
    return True


GLib.io_add_watch(sys.stdin, GLib.IO_IN | GLib.IO_HUP, respond)
loop.run()
