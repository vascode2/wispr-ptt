# wispr-ptt

Hold Ctrl+Super to dictate with the official Wispr Flow for Linux.

```bash
cargo build --release
install -m 755 target/release/wispr-ptt ~/.local/bin/
cp contrib/wispr-ptt.service ~/.config/systemd/user/
systemctl --user daemon-reload && systemctl --user enable --now wispr-ptt
```

GNOME does not bind a modifier-only chord, and the official app binds keys only
through the GlobalShortcuts portal, an X11 grab or GNOME custom keybindings. So
Ctrl+Super cannot be set as push-to-talk inside Flow. This daemon reads the
keyboards over evdev and calls Flow's D-Bus interface instead:

- Ctrl+Super down calls `ai.wispr.Flow.Dictation.Start`, which Flow treats as a
  push-to-talk press.
- Releasing either key calls `Stop`, and Flow inserts the text.
- Another key joining the chord, such as Ctrl+Super+Left, calls `Cancel`: it
  was a desktop shortcut, not dictation.

Keys are only observed, never grabbed. Your user needs to be in the `input`
group. Keyboards are rescanned every 2 seconds, so a keyboard plugged in later
is picked up.

Logs: `journalctl --user -u wispr-ptt -f`. A `Start: ...` error means Flow was
not running on the session bus.
