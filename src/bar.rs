//! Put Flow's bar (its "Status" window) on the monitor you are working on.
//!
//! Flow runs under XWayland and picks the bar's monitor from the pointer,
//! which XWayland only sees over X11 windows, so the bar often stays on the
//! wrong screen. The wispr-ptt GNOME extension reports the work area of the
//! focused window's monitor; the bar is moved to its bottom centre, where Flow
//! itself would put it.

use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
	AtomEnum, ConfigureWindowAux, ConnectionExt, Window,
};
use x11rb::rust_connection::RustConnection;

const SHELL: &str = "org.gnome.Shell";
const PATH: &str = "/io/github/vascode2/WisprPtt";
const IFACE: &str = "io.github.vascode2.WisprPtt";

/// A work area: x, y, width, height.
pub type Area = (i32, i32, i32, i32);

/// Where Flow puts its bar in a work area: bottom centre.
pub fn place(area: Area, width: i32, height: i32) -> (i32, i32) {
	let (x, y, w, h) = area;
	(x + (w - width) / 2, y + h - height)
}

pub fn focused_area(bus: &zbus::blocking::Connection) -> Option<Area> {
	let reply = bus
		.call_method(Some(SHELL), PATH, Some(IFACE), "FocusedWorkArea", &())
		.map_err(|e| eprintln!("bar: FocusedWorkArea: {e}"))
		.ok()?;
	reply.body().deserialize::<Area>().ok()
}

#[derive(Default)]
pub struct Bar {
	conn: Option<(RustConnection, Window)>,
	window: Option<Window>,
}

impl Bar {
	fn connect(&mut self) -> Option<&RustConnection> {
		if self.conn.is_none() {
			match x11rb::connect(None) {
				Ok((conn, screen)) => {
					let root = conn.setup().roots[screen].root;
					self.conn = Some((conn, root));
				}
				Err(e) => {
					eprintln!("bar: X11: {e}");
					return None;
				}
			}
		}
		self.conn.as_ref().map(|(c, _)| c)
	}

	fn find(&mut self) -> Option<Window> {
		let root = self.conn.as_ref()?.1;
		let conn = self.connect()?;
		let tree = conn.query_tree(root).ok()?.reply().ok()?;
		tree.children.into_iter().find(|&w| is_status(conn, w))
	}

	/// Move the bar to the bottom centre of `area`.
	pub fn move_to(&mut self, area: Area) {
		for _ in 0..2 {
			if self.try_move(area).is_some() {
				return;
			}
			// Stale window or connection (Flow or XWayland restarted).
			self.window = None;
			self.conn = None;
		}
		eprintln!("bar: Flow's Status window not found");
	}

	fn try_move(&mut self, area: Area) -> Option<()> {
		self.connect()?;
		let win = match self.window {
			Some(w) => w,
			None => {
				let w = self.find()?;
				self.window = Some(w);
				w
			}
		};
		let conn = self.connect()?;
		let geo = conn.get_geometry(win).ok()?.reply().ok()?;
		let (x, y) = place(area, geo.width.into(), geo.height.into());
		if (i32::from(geo.x), i32::from(geo.y)) == (x, y) {
			return Some(());
		}
		let aux = ConfigureWindowAux::new().x(x).y(y);
		conn.configure_window(win, &aux).ok()?.check().ok()?;
		conn.flush().ok()
	}
}

fn property(conn: &RustConnection, win: Window, atom: AtomEnum) -> Vec<u8> {
	// ANY: WM_NAME may be STRING or UTF8_STRING.
	conn.get_property(false, win, atom, AtomEnum::ANY, 0, 64)
		.ok()
		.and_then(|c| c.reply().ok())
		.map(|r| r.value)
		.unwrap_or_default()
}

fn is_status(conn: &RustConnection, win: Window) -> bool {
	property(conn, win, AtomEnum::WM_CLASS).starts_with(b"wispr-flow\0")
		&& property(conn, win, AtomEnum::WM_NAME) == b"Status"
}

#[cfg(test)]
mod tests {
	use super::place;

	#[test]
	fn bottom_centre_matches_flow() {
		// The built-in panel here: Flow put its 512x614 bar at 1344,1972.
		assert_eq!(place((640, 1506, 1920, 1080), 512, 614), (1344, 1972));
	}
}
