//! Hold Ctrl+Super to dictate with the official Wispr Flow for Linux.
//!
//! GNOME will not bind a modifier-only chord, so this reads the keyboards
//! directly (evdev, needs the `input` group) and drives Flow over D-Bus:
//! chord down -> Dictation.Start, chord up -> Dictation.Stop. Another key
//! pressed while the chord is held (Ctrl+Super+Left, say) means the chord was
//! a desktop shortcut, so the dictation is cancelled instead. Keys are only
//! observed, never grabbed.

mod bar;

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use evdev::{Device, EventType, KeyCode};

const DEST: &str = "ai.wispr.Flow";
const PATH: &str = "/ai/wispr/Flow";
const IFACE: &str = "ai.wispr.Flow.Dictation";
const RESCAN: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Mod {
	Ctrl,
	Super,
}

fn modifier(key: KeyCode) -> Option<Mod> {
	match key {
		KeyCode::KEY_LEFTCTRL | KeyCode::KEY_RIGHTCTRL => Some(Mod::Ctrl),
		KeyCode::KEY_LEFTMETA | KeyCode::KEY_RIGHTMETA => Some(Mod::Super),
		_ => None,
	}
}

/// A key change, tagged with the device it came from so that one keyboard's
/// release cannot cancel another keyboard's held key.
struct KeyEvent {
	device: PathBuf,
	key: KeyCode,
	down: bool,
}

/// What the chord state machine asks Flow to do.
#[derive(Debug, PartialEq, Eq)]
enum Action {
	Start,
	Stop,
	Cancel,
}

#[derive(Default)]
struct Chord {
	/// Held keys, per device.
	held: HashSet<(PathBuf, KeyCode)>,
	/// Dictation was started by this chord and not yet stopped.
	active: bool,
	/// Another key joined the chord: stay quiet until every key is up.
	spoiled: bool,
}

impl Chord {
	fn has(&self, m: Mod) -> bool {
		self.held.iter().any(|(_, k)| modifier(*k) == Some(m))
	}

	fn others(&self) -> bool {
		self.held.iter().any(|(_, k)| modifier(*k).is_none())
	}

	fn feed(&mut self, ev: KeyEvent) -> Option<Action> {
		if ev.down {
			self.held.insert((ev.device, ev.key));
		} else {
			self.held.remove(&(ev.device, ev.key));
		}
		let chord = self.has(Mod::Ctrl) && self.has(Mod::Super);
		if self.active && self.others() {
			self.active = false;
			self.spoiled = true;
			return Some(Action::Cancel);
		}
		if self.held.is_empty() {
			self.spoiled = false;
		}
		if !self.active && chord && !self.others() && !self.spoiled {
			self.active = true;
			return Some(Action::Start);
		}
		if self.active && !chord {
			self.active = false;
			// Releasing one modifier ends it; the other is still down, so
			// wait for all keys up before a new chord counts.
			self.spoiled = !self.held.is_empty();
			return Some(Action::Stop);
		}
		None
	}

	/// A device went away: drop its keys as if released.
	fn forget(&mut self, device: &PathBuf) -> Option<Action> {
		let keys: Vec<_> = self
			.held
			.iter()
			.filter(|(d, _)| d == device)
			.map(|(_, k)| *k)
			.collect();
		let mut last = None;
		for key in keys {
			let ev = KeyEvent { device: device.clone(), key, down: false };
			last = self.feed(ev).or(last);
		}
		last
	}
}

enum Msg {
	Key(KeyEvent),
	Gone(PathBuf),
}

fn is_keyboard(dev: &Device) -> bool {
	dev.supported_keys().is_some_and(|k| {
		k.contains(KeyCode::KEY_LEFTCTRL)
			&& k.contains(KeyCode::KEY_LEFTMETA)
			&& k.contains(KeyCode::KEY_A)
	})
}

fn watch(path: PathBuf, mut dev: Device, tx: Sender<Msg>) {
	loop {
		let events = match dev.fetch_events() {
			Ok(events) => events,
			Err(e) => {
				eprintln!("{}: {e}; dropping it", path.display());
				let _ = tx.send(Msg::Gone(path));
				return;
			}
		};
		for ev in events {
			// 0 up, 1 down, 2 autorepeat (ignored).
			if ev.event_type() != EventType::KEY || ev.value() == 2 {
				continue;
			}
			let key = KeyEvent {
				device: path.clone(),
				key: KeyCode::new(ev.code()),
				down: ev.value() == 1,
			};
			if tx.send(Msg::Key(key)).is_err() {
				return;
			}
		}
	}
}

/// Open every keyboard not yet watched, now and every RESCAN (hotplug).
fn scan(watched: Arc<Mutex<HashSet<PathBuf>>>, tx: Sender<Msg>) {
	loop {
		for (path, dev) in evdev::enumerate() {
			if !is_keyboard(&dev) {
				continue;
			}
			if !watched.lock().unwrap().insert(path.clone()) {
				continue;
			}
			eprintln!(
				"watching {} ({})",
				path.display(),
				dev.name().unwrap_or("?")
			);
			let tx = tx.clone();
			thread::spawn(move || watch(path, dev, tx));
		}
		thread::sleep(RESCAN);
	}
}

fn session(
	bus: &mut Option<zbus::blocking::Connection>,
) -> Option<&zbus::blocking::Connection> {
	if bus.is_none() {
		match zbus::blocking::Connection::session() {
			Ok(c) => *bus = Some(c),
			Err(e) => {
				eprintln!("session bus: {e}");
				return None;
			}
		}
	}
	bus.as_ref()
}

fn call(conn: &zbus::blocking::Connection, method: &str) {
	let res =
		conn.call_method(Some(DEST), PATH, Some(IFACE), method, &());
	if let Err(e) = res {
		// Flow not running, or restarting: say so and carry on.
		eprintln!("{method}: {e}");
	}
}

fn main() {
	let (tx, rx) = mpsc::channel();
	let watched = Arc::new(Mutex::new(HashSet::new()));
	{
		let watched = watched.clone();
		thread::spawn(move || scan(watched, tx));
	}
	let mut chord = Chord::default();
	let mut bus = None;
	let mut bar = bar::Bar::default();
	for msg in rx {
		let action = match msg {
			Msg::Key(ev) => chord.feed(ev),
			Msg::Gone(path) => {
				watched.lock().unwrap().remove(&path);
				chord.forget(&path)
			}
		};
		let method = match action {
			Some(Action::Start) => "Start",
			Some(Action::Stop) => "Stop",
			Some(Action::Cancel) => "Cancel",
			None => continue,
		};
		let Some(conn) = session(&mut bus) else { continue };
		if method == "Start"
			&& let Some(area) = bar::focused_area(conn)
		{
			bar.move_to(area);
		}
		call(conn, method);
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn ev(key: KeyCode, down: bool) -> KeyEvent {
		KeyEvent { device: PathBuf::from("/dev/input/event3"), key, down }
	}

	fn run(chord: &mut Chord, seq: &[(KeyCode, bool)]) -> Vec<Action> {
		seq.iter().filter_map(|(k, d)| chord.feed(ev(*k, *d))).collect()
	}

	use KeyCode as K;

	#[test]
	fn hold_and_release_starts_then_stops() {
		let mut c = Chord::default();
		let got = run(
			&mut c,
			&[
				(K::KEY_LEFTCTRL, true),
				(K::KEY_LEFTMETA, true),
				(K::KEY_LEFTMETA, false),
				(K::KEY_LEFTCTRL, false),
			],
		);
		assert_eq!(got, vec![Action::Start, Action::Stop]);
	}

	#[test]
	fn super_first_and_right_ctrl_also_work() {
		let mut c = Chord::default();
		let got = run(
			&mut c,
			&[
				(K::KEY_LEFTMETA, true),
				(K::KEY_RIGHTCTRL, true),
				(K::KEY_RIGHTCTRL, false),
				(K::KEY_LEFTMETA, false),
			],
		);
		assert_eq!(got, vec![Action::Start, Action::Stop]);
	}

	#[test]
	fn desktop_shortcut_cancels_and_stays_quiet() {
		let mut c = Chord::default();
		let got = run(
			&mut c,
			&[
				(K::KEY_LEFTCTRL, true),
				(K::KEY_LEFTMETA, true),
				(K::KEY_LEFT, true),
				(K::KEY_LEFT, false),
				(K::KEY_LEFT, true),
				(K::KEY_LEFT, false),
				(K::KEY_LEFTMETA, false),
				(K::KEY_LEFTCTRL, false),
			],
		);
		assert_eq!(got, vec![Action::Start, Action::Cancel]);
	}

	#[test]
	fn other_key_held_first_never_starts() {
		let mut c = Chord::default();
		let got = run(
			&mut c,
			&[
				(K::KEY_LEFTSHIFT, true),
				(K::KEY_LEFTCTRL, true),
				(K::KEY_LEFTMETA, true),
				(K::KEY_LEFTMETA, false),
				(K::KEY_LEFTCTRL, false),
				(K::KEY_LEFTSHIFT, false),
			],
		);
		assert!(got.is_empty());
	}

	#[test]
	fn regrab_needs_full_release() {
		let mut c = Chord::default();
		let got = run(
			&mut c,
			&[
				(K::KEY_LEFTCTRL, true),
				(K::KEY_LEFTMETA, true),
				(K::KEY_LEFTMETA, false),
				// Super again while Ctrl is still down: not a new chord.
				(K::KEY_LEFTMETA, true),
				(K::KEY_LEFTMETA, false),
				(K::KEY_LEFTCTRL, false),
				(K::KEY_LEFTCTRL, true),
				(K::KEY_LEFTMETA, true),
			],
		);
		assert_eq!(got, vec![Action::Start, Action::Stop, Action::Start]);
	}

	#[test]
	fn unplug_mid_chord_stops() {
		let mut c = Chord::default();
		run(&mut c, &[(K::KEY_LEFTCTRL, true), (K::KEY_LEFTMETA, true)]);
		let got = c.forget(&PathBuf::from("/dev/input/event3"));
		assert_eq!(got, Some(Action::Stop));
	}
}
