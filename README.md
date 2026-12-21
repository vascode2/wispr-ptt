# wispr-ptt

Hold Ctrl+Super (the Windows key) to dictate with the official Wispr Flow for
Linux.

```bash
cargo build --release
install -m 755 target/release/wispr-ptt ~/.local/bin/
cp contrib/wispr-ptt.service ~/.config/systemd/user/
systemctl --user daemon-reload && systemctl --user enable --now wispr-ptt
```

PTT stands for push-to-talk: dictation runs while the keys are held and ends
when they are released, like a walkie-talkie.

## Why it exists

The official app cannot use a modifier-only chord on GNOME, so it cannot use
Ctrl+Super for push-to-talk. GNOME custom shortcuts need a regular key, and the
official app binds keys only through the GlobalShortcuts portal, an X11 grab or
GNOME custom keybindings. Flow's Shortcuts dialog refuses the chord with "GNOME
can't add this shortcut."

This daemon reads the keyboards directly (evdev) and drives Flow over D-Bus,
the desktop's channel for programs to send each other commands:

- Ctrl+Super down calls `ai.wispr.Flow.Dictation.Start`, which Flow treats as a
  push-to-talk press.
- Releasing either key calls `Stop`, and Flow inserts the text.
- Another key joining the chord, such as Ctrl+Super+Left, calls `Cancel`: it
  was a desktop shortcut, not dictation.

## How it relates to wispr-flow-linux

[`vascode2/wispr-flow-linux`](https://github.com/vascode2/wispr-flow-linux) was
a full rebuild of Wispr Flow for Linux, made by patching the Windows installer.
It was used until 2026-12-20 and is now archived. Wispr's own Linux app
replaces it, and this repo adds back the one thing that was lost, Ctrl+Super
push-to-talk.

| | wispr-flow-linux (archived) | wispr-ptt (this repo) |
|---|---|---|
| Does | Repackages and patches the whole app | Sends Start/Stop to the official app |
| Size | Build scripts, patches, tests, CI | One Rust file |
| Wispr app | Its own patched build, frozen at 1.6.1209 | The official app, auto-updating |

To go back to the custom build, see the `archive/custom-build-1.6.1209` branch
of that repo and its `fallback/restore.sh`.

## Notes

- Your user must be in the `input` group. Keys are only observed, never
  grabbed.
- Keyboards are rescanned every 2 seconds, so one plugged in later is picked
  up.
- Logs: `journalctl --user -u wispr-ptt -f`. A `Start: ...` error means Flow was
  not running on the session bus.
