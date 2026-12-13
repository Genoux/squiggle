# Squiggle

Write anywhere; mistakes get underlined where you typed them. Hover one to see
the fix, click **Accept**, or take them all at once.

Squiggle is a grammar checker for the text field you already have open - Mail,
Notes, Slack, a browser, anything that tells macOS what it is showing. Spelling
and grammar are checked on your Mac by [Harper](https://github.com/Automattic/harper);
the subtler mistakes go to Gemini 3.5 Flash-Lite through your own
[OpenRouter](https://openrouter.ai) key, for about a dollar a month of heavy use.

## Requirements

| | |
|---|---|
| macOS | 13 or later, Apple silicon |
| Access | Accessibility, granted once in System Settings |
| Account | An OpenRouter key, only for AI suggestions |

Linux is supported on Hyprland only; see [Linux](#linux).

## Install

```bash
curl -fsSL https://github.com/Genoux/squiggle/releases/latest/download/install.sh | bash
```

That downloads the latest release and installs it; nothing is built. To build
from source instead, clone the repository and run `./packaging/install.sh`.

The installer puts **Squiggle.app** in `~/Applications` and starts it.
You can turn off **Start at login** in Settings. Everything stays in your
home directory and installation needs no `sudo`.

The first time you launch Squiggle, grant Accessibility access so it can
read the field you’re typing in and apply fixes. For optional AI suggestions,
click the menu bar icon and choose **Settings → OpenRouter key**.

Choose **Check for updates** beside the version at the bottom of the widget.
When a signed release is available, choose **Update and restart** or run
`squiggle update` in a terminal. To remove Squiggle, run
`./packaging/uninstall.sh`. Your settings and dictionary stay in place.

## Linux

Hyprland on Wayland, and only Hyprland: Wayland tells an app nothing about
where other windows or the pointer are, and Hyprland's socket does. On
another compositor Squiggle refuses to install rather than underline nothing.

| | |
|---|---|
| Session | Hyprland, with a tray that speaks StatusNotifierItem (Waybar, Quickshell, ...) |
| Libraries | GTK 4 and `gtk4-layer-shell` (`pacman -S gtk4 gtk4-layer-shell`); Rust as well to build from source |

```bash
curl -fsSL https://github.com/Genoux/squiggle/releases/latest/download/install.sh | bash
```

That installs `~/.local/bin/squiggle` and a systemd user unit that starts with
your graphical session; nothing needs `sudo`. The unit relies on the session
having `WAYLAND_DISPLAY` and `HYPRLAND_INSTANCE_SIGNATURE` in systemd's user
environment (uwsm does that); the installer checks and tells you if not.
Removing it is `./packaging/uninstall.sh`.

**Chrome and Electron apps need a flag.** They build no accessibility tree
unless started with `--force-renderer-accessibility`, so without it Squiggle
sees no text field in them. The installer offers to add it to
`~/.config/chrome-flags.conf` and `~/.config/electron-flags.conf`, which
Chrome and the Arch `electron` packages read, and restart the app afterwards.
Slack, ChatGPT, Orca and other apps that bundle their own Electron read no
flag file; add the flag to the `Exec` line of a copy of their `.desktop`
file in `~/.local/share/applications`.

Click the tray icon to open the same widget as on macOS. If your tray
opens the context menu, choose **Settings** and use the back arrow.

## Daily use

| | |
|---|---|
| Red underline | A mistake - spelling, grammar, a wrong word |
| Blue underline | Correct, but could read better |
| Hover an underline | Your sentence with the fix in place, then **Accept** / **Dismiss** / **Add to dictionary**; **⋯** → **Don't suggest in this field** |
| Click the menu bar or tray icon | Checking status, Pause, AI suggestions, excluded fields, Settings and updates |
| Right-click the icon | Pause or Resume, Settings and Quit |
| `squiggle doctor` | What Squiggle can see in the field you click into |
| `squiggle check < file.txt` | The same suggestions, printed |
| `squiggle check --improve < file.txt` | The clearer wording the app proposes, printed |

Terminals are skipped on purpose, as are password fields.

## Configuration

Squiggle saves your settings in `~/.config/squiggle/config.toml`.

```toml
ai = true
dialect = "american"   # british, canadian, australian, indian
openrouter_key = "sk-or-..."
```

Open **Settings → Spelling** to choose an English spelling preference.
Squiggle detects French automatically.

Open **Settings → Personal dictionary** to manage your words. The list
lives in `~/.config/squiggle/dictionary.txt`, one word per line. A word
in it is never flagged and never changed, by the on-device pass or the AI.

## Privacy

The on-device pass never leaves the Mac. With AI suggestions on, the paragraph
you are editing is sent to OpenRouter, which routes it to Anthropic; nothing is
stored by Squiggle. Password fields are never read.

Once a day Squiggle asks GitHub whether a newer release exists. Nothing about
you or your text is sent with that.

## Developing

```bash
./dev            # run from this checkout, restart on save
cargo test --workspace
SQUIGGLE_OPENROUTER_KEY=sk-or-... cargo test -p squiggle-core -- --ignored   # live model
cargo run -- lab          # accept fixes in real text fields, off screen, and audit them
cargo run -- preview      # draw every card and the dictionary to target/preview, light and dark
./sandbox                 # every release check, with a report; --ai, --models, --screen, --all
```

main takes no direct commits: work on a branch and open a pull request,
which merges once CI passes. Once per clone, `git config core.hooksPath
.githooks` makes git refuse a commit on main before GitHub refuses the push.

See [AGENTS.md](AGENTS.md) for why things are built the way they are,
[DESIGN.md](DESIGN.md) for how the card and the dictionary look (the full
design system is `design/index.html`, its values `design/tokens.json`), and
[TROUBLESHOOTING.md](TROUBLESHOOTING.md) when something does not underline.

The bundled font, Atkinson Hyperlegible Next, is under the SIL Open Font
License ([assets/fonts/OFL.txt](assets/fonts/OFL.txt)).
