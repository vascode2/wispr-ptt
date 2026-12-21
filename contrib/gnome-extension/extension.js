// wispr-ptt helper: exports the work area of the monitor the focused window
// is on (or, with no focused window, the monitor under the pointer).
//
//   bus object : /io/github/vascode2/WisprPtt on org.gnome.Shell
//   interface  : io.github.vascode2.WisprPtt
//     FocusedWorkArea() -> (iiii)  x, y, width, height in logical pixels
//
// Only geometry leaves the shell: no titles, app ids or pids.

import Gio from 'gi://Gio';
import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';

const PATH = '/io/github/vascode2/WisprPtt';
const XML = `
<node>
  <interface name="io.github.vascode2.WisprPtt">
    <method name="FocusedWorkArea">
      <arg type="i" direction="out" name="x"/>
      <arg type="i" direction="out" name="y"/>
      <arg type="i" direction="out" name="width"/>
      <arg type="i" direction="out" name="height"/>
    </method>
  </interface>
</node>`;

class Service {
	FocusedWorkArea() {
		const display = global.display;
		const win = display.focus_window;
		const monitor = win ? win.get_monitor() : display.get_current_monitor();
		const area = Main.layoutManager.getWorkAreaForMonitor(monitor);
		return [area.x, area.y, area.width, area.height];
	}
}

export default class WisprPttExtension extends Extension {
	enable() {
		this._object = Gio.DBusExportedObject.wrapJSObject(XML, new Service());
		this._object.export(Gio.DBus.session, PATH);
	}

	disable() {
		this._object?.unexport();
		this._object = null;
	}
}
