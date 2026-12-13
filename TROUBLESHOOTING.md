# Troubleshooting

Start with `squiggle doctor` (on a Mac
`~/Applications/Squiggle.app/Contents/MacOS/squiggle doctor`), click into the field
that is misbehaving, and read what it says.

## Using the tray

Click the Squiggle icon in the menu bar or Linux tray to open the widget.
Pause checking or turn suggestions back on in **Excluded fields**. Open
**Settings** for **Spelling** and **Personal dictionary**. Click outside
to close the widget.

Right-click for **Pause** or **Resume**, **Settings** and **Quit Squiggle**.
If your panel always opens this menu, choose **Settings** and use the back
arrow to reach the widget. **Start at login** appears when Squiggle recognizes
its installed service. Changing it leaves the current session running.

## Checking for updates

Choose **Check for updates** beside the version in the widget or Settings.
Click **Up to date** to check again. If a release is available,
**What’s new** opens the release notes. Choose **Update and restart** to
install it. If the check or download fails, you can retry in the widget.

On 0.9.2, choose **Check for updates…** in the tray menu and reopen
the menu to see the result beside the version.

On versions through 0.9.1 the update option appears only after Squiggle
finds a release. It checks at startup and every six hours. To check and
install immediately on Linux, run `squiggle update`. On macOS, run
`~/Applications/Squiggle.app/Contents/MacOS/squiggle update`.
Pre-release builds skip stable updates.

## Nothing is underlined anywhere

- **Accessibility is not allowed.** Click *Grant Accessibility access…* in the widget.
  System Settings → Privacy & Security → Accessibility → enable Squiggle.
- **After an update it stopped working.** macOS ties the grant to the app's
  signature, and each install signs it anew. Remove Squiggle from the
  Accessibility list with **−**, then add it back (or toggle it off and on).
- **It is paused.** Click *Resume* beside *Paused until …*.

## Nothing is underlined in one app

`squiggle doctor` in that app:

- *focused field: none* - the app does not expose its text to Accessibility,
  or Squiggle skips that app. Squiggle intentionally skips terminals,
  password managers and code editors including VS Code on both platforms.
- *word positions: NOT reported* - the app gives the text but not where it is
  drawn, so there is nowhere to put an underline.
- **Chrome / Electron (Slack, Discord):** usually work, but some only
  expose text while an assistive app is running. If doctor finds no field,
  quit and reopen the app once Squiggle is running.

## Only spelling is caught, never the subtler mistakes

Open **Settings → OpenRouter key** to add or replace your key.
If OpenRouter refuses the key or you run out of credits, the widget
shows a shortcut to fix it. Local checking continues. For other failures,
use **Settings → Diagnostics → Copy recent log** and look for
“model check failed”.

## Nothing is underlined in one field

You may have turned off suggestions from a card’s ⋯ menu. Open
**Excluded fields** in the widget and select the field to turn them back on.

## Accept does nothing, or pastes something else

If the card says *Clipboard busy. Try again.*, Squiggle could not save the
whole clipboard. Wait a moment and click again. If it says *Couldn’t apply.
Try again.*, check that the same field still has focus and the text is unchanged.

Some editors take a moment to show a paste. Squiggle waits 250 ms before
restoring the clipboard and leaves a newer copy alone. It never automatically
repeats a paste. If the editor still shows the original text, the suggestion
can return after a minute. For a recurring problem, note the app and time
and use *Copy recent log*.

## Checking editors on Linux

Run `scripts/linux-lab` from a source checkout to test a GTK text view and
a Chromium editor with an interactive inline button. The lab uses synthetic
text, a private X display and an isolated clipboard. It needs GTK 4, Python 3
with PyGObject, AT-SPI, D-Bus, Xvfb, xauth, xdotool and Chromium or Chrome.
A live Hyprland session is still needed to test Wayland clipboard ownership,
shortcut delivery and overlay placement.

## Logs

`~/Library/Logs/squiggle.log`. The key is never logged.

## Linux

- **Nothing is underlined in Chrome, Slack or Discord.** Chromium and
  Electron build no accessibility tree unless started with
  `--force-renderer-accessibility`. `squiggle doctor` says so: *focused field:
  none: ... is Chromium with no accessibility tree; start it with
  --force-renderer-accessibility*. Add the flag to
  `~/.config/chrome-flags.conf` or `~/.config/electron-flags.conf` and restart
  the app. Apps that bundle their own Electron (Slack, ChatGPT, Orca) read no
  flag file: put it on the `Exec` line of a copy of their `.desktop` file in
  `~/.local/share/applications`.
- **Nothing happens on GNOME, KDE or Sway.** Squiggle is Hyprland only: it asks
  Hyprland's socket where windows and the pointer are, and Wayland offers no
  other way. `squiggle doctor` reports *front window: none* outside Hyprland.
- **No tray icon.** The panel needs a StatusNotifierItem host. Squiggle keeps
  running without one and the icon appears when the host does.
- **The service fails at login.** `systemctl --user status squiggle` and the
  log; usually `WAYLAND_DISPLAY` or `HYPRLAND_INSTANCE_SIGNATURE` is missing
  from systemd's user environment. Have Hyprland run
  `systemctl --user import-environment WAYLAND_DISPLAY HYPRLAND_INSTANCE_SIGNATURE`
  at startup.
- **Logs** are in `~/.local/state/squiggle/squiggle.log` (`$XDG_STATE_HOME`), and
  the tray's *Copy recent log* copies the end of it.
