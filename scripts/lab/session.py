import errno
import os
import pathlib
import shutil
import subprocess
import sys
import tempfile
import time

browser = next((path for name in ("chromium", "google-chrome-stable", "google-chrome")
                if (path := shutil.which(name))), None)
if not browser:
    sys.exit("Install Chromium or Google Chrome for the rich editor lab")

# Keep the lab's bus, X selection, Chrome profile and accessibility settings private.
home = tempfile.mkdtemp(prefix="squiggle-lab-")
try:
    env = dict(HOME=home, XDG_RUNTIME_DIR=home, PATH=os.environ["PATH"],
               GTK_A11Y="atspi", GSK_RENDERER="cairo", GIO_USE_VFS="local", GDK_BACKEND="x11", GSETTINGS_BACKEND="memory",
               LANG="C.UTF-8", SQUIGGLE_LAB_BROWSER=browser)
    result = subprocess.run([
        "xvfb-run", "-a", "dbus-run-session", "--", "timeout", "40s",
        sys.argv[1], "--ignored", "--exact", "linux::lab::editors", "--nocapture"
    ], env=env)
    if result.returncode or not pathlib.Path(home, "passed").exists():
        sys.exit("Linux editor lab failed")
finally:
    # Chrome helpers can finish writing the profile after the browser exits.
    for attempt in range(6):
        try:
            shutil.rmtree(home)
            break
        except OSError as error:
            if error.errno != errno.ENOTEMPTY or attempt == 5:
                raise
            time.sleep(0.1)
