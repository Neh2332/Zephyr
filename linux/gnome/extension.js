import Clutter from 'gi://Clutter';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import Meta from 'gi://Meta';
import Shell from 'gi://Shell';

import * as Main from 'resource:///org/gnome/shell/ui/main.js';

const NAME = 'org.zephyr.Shell';
const FACE = `<node><interface name="${NAME}">
  <method name="Hello"><arg type="s" direction="in"/><arg type="b" direction="out"/></method>
  <method name="Ask"><arg type="s" direction="in"/><arg type="s" direction="out"/></method>
  <method name="Shot"><arg type="s" direction="in"/><arg type="ay" direction="out"/></method>
</interface></node>`;

const SETTLE = 25;
const pause = long => new Promise(done => GLib.timeout_add(GLib.PRIORITY_DEFAULT, long, () => {
    done();
    return GLib.SOURCE_REMOVE;
}));
const place = rect => [rect.x, rect.y, rect.x + rect.width, rect.y + rect.height];
const actors = () => global.get_window_actors().filter(actor => actor.meta_window);
const find = id => actors().find(actor => actor.meta_window.get_id() === id);

function maximize(window, on) {
    const how = on ? 'maximize' : 'unmaximize';
    try {
        window[how](Meta.MaximizeFlags.BOTH);
    } catch {
        window[how]();
    }
}

function sort(window) {
    switch (window.get_window_type()) {
    case Meta.WindowType.DESKTOP:
        return 'desktop';
    case Meta.WindowType.DOCK:
        return 'dock';
    case Meta.WindowType.DIALOG:
    case Meta.WindowType.MODAL_DIALOG:
        return 'dialog';
    case Meta.WindowType.NORMAL:
    case Meta.WindowType.UTILITY:
        return 'normal';
    default:
        return 'popup';
    }
}

function about(actor) {
    const window = actor.meta_window;
    return {
        id: window.get_id(),
        title: window.get_title() ?? '',
        class: window.get_wm_class() ?? window.get_gtk_application_id() ?? '',
        pid: window.get_pid(),
        kind: sort(window),
        rect: place(window.get_frame_rect()),
        buffer: place(window.get_buffer_rect()),
        max: window.maximized_horizontally && window.maximized_vertically,
        min: window.minimized,
        full: window.is_fullscreen(),
        parent: window.get_transient_for()?.get_id() ?? 0,
        here: window.located_on_workspace(global.workspace_manager.get_active_workspace()),
    };
}

class Hands {
    constructor() {
        this.last = 0;
        const seat = Clutter.get_default_backend().get_default_seat();
        this.pointer = seat.create_virtual_device(Clutter.InputDeviceType.POINTER_DEVICE);
        this.keyboard = seat.create_virtual_device(Clutter.InputDeviceType.KEYBOARD_DEVICE);
    }

    async perform(list) {
        let pressed = GLib.get_monotonic_time() - this.last < SETTLE * 1000;
        for (const one of list) {
            if (one[0] === 'text' && pressed)
                await pause(SETTLE);
            pressed = one[0] !== 'text';
            this.play(one);
        }
        if (pressed)
            this.last = GLib.get_monotonic_time();
    }

    play([what, one, two]) {
        const now = GLib.get_monotonic_time();
        if (what === 'move') {
            this.pointer.notify_absolute_motion(now, one, two);
        } else if (what === 'button' && one > 3) {
            if (two)
                this.pointer.notify_discrete_scroll(now, one === 4 ? Clutter.ScrollDirection.UP : Clutter.ScrollDirection.DOWN, Clutter.ScrollSource.WHEEL);
        } else if (what === 'button') {
            this.pointer.notify_button(now, one, two ? Clutter.ButtonState.PRESSED : Clutter.ButtonState.RELEASED);
        } else if (what === 'key') {
            this.keyboard.notify_keyval(now, one, two ? Clutter.KeyState.PRESSED : Clutter.KeyState.RELEASED);
        } else if (what === 'text') {
            Main.inputMethod.commit(one);
        }
    }
}

const BOARD = Meta.SelectionType.SELECTION_CLIPBOARD;
const PNG = 'image/png';
const TEXT = 'text/plain;charset=utf-8';
const board = () => global.display.get_selection();
const bytes = text => new TextEncoder().encode(text);
const put = (kind, data) => board().set_owner(BOARD, Meta.SelectionSourceMemory.new(kind, new GLib.Bytes(data)));
const taken = kind => new Promise(done => {
    if (!board().get_mimetypes(BOARD).includes(kind)) {
        done(null);
        return;
    }
    const stream = Gio.MemoryOutputStream.new_resizable();
    board().transfer_async(BOARD, kind, -1, stream, null, (_, result) => {
        try {
            board().transfer_finish(result);
            stream.close(null);
            done(stream.steal_as_bytes().toArray());
        } catch {
            done(null);
        }
    });
});
const words = async () => {
    const held = await taken(TEXT) ?? await taken('UTF8_STRING') ?? await taken('text/plain');
    return held ? new TextDecoder().decode(held) : '';
};
const same = (one, other) => one?.length === other.length && one.every((byte, at) => byte === other[at]);
let kept = null;

class Taps {
    constructor() {
        this.names = new Map();
        this.waiting = [];
        this.wake = null;
        this.signal = global.display.connect('accelerator-activated', (_, action) => {
            const name = this.names.get(action);
            if (!name)
                return;
            this.waiting.push(name);
            this.wake?.();
        });
    }

    grab(list) {
        if (list.join() === [...this.names.values()].join())
            return;
        this.release();
        for (const name of list) {
            const action = global.display.grab_accelerator(name, Meta.KeyBindingFlags.IGNORE_AUTOREPEAT);
            if (action === Meta.KeyBindingAction.NONE)
                continue;
            Main.wm.allowKeybinding(Meta.external_binding_name_for_action(action), Shell.ActionMode.ALL);
            this.names.set(action, name);
        }
    }

    release() {
        for (const action of this.names.keys())
            global.display.ungrab_accelerator(action);
        this.names.clear();
    }

    async next(list) {
        this.grab(list);
        if (!this.waiting.length)
            await Promise.race([pause(2500), new Promise(done => (this.wake = done))]);
        return this.waiting.shift() ?? '';
    }

    end() {
        this.release();
        global.display.disconnect(this.signal);
    }
}

let taps = null;

const work = {
    async copied() {
        return await words();
    },
    copy({text}) {
        put(TEXT, bytes(text));
        return true;
    },
    async lend({png}) {
        const lent = GLib.base64_decode(png);
        kept = {lent, text: await words(), image: await taken(PNG)};
        put(PNG, lent);
        return true;
    },
    async back() {
        const held = kept;
        kept = null;
        if (!held || !same(await taken(PNG), held.lent))
            return;
        if (held.image)
            put(PNG, held.image);
        else
            put(TEXT, bytes(held.text));
    },
    state() {
        const [x, y, held] = global.get_pointer();
        const main = Main.layoutManager.primaryIndex;
        return {
            windows: actors().map(about).reverse(),
            front: global.display.focus_window?.get_id() ?? 0,
            screens: Main.layoutManager.monitors.map((one, at) => ({rect: place(one), work: place(Main.layoutManager.getWorkAreaForMonitor(at)), main: at === main})),
            cursor: [x, y],
            held,
            idle: global.backend.get_core_idle_monitor().get_idletime(),
            writes: Main.inputMethod.currentFocus !== null,
        };
    },
    raise({id}) {
        const window = find(id)?.meta_window;
        if (window)
            Main.activateWindow(window);
    },
    reveal({id}) {
        find(id)?.meta_window.unminimize();
    },
    minimize({id}) {
        find(id)?.meta_window.minimize();
    },
    maximize({id, on}) {
        const window = find(id)?.meta_window;
        if (window)
            maximize(window, on);
    },
    close({id}) {
        find(id)?.meta_window.delete(global.get_current_time());
    },
    place({id, rect}) {
        find(id)?.meta_window.move_resize_frame(true, rect[0], rect[1], rect[2] - rect[0], rect[3] - rect[1]);
    },
    async taps({list}) {
        return await taps.next(list);
    },
    launch({id}) {
        const app = Shell.AppSystem.get_default().lookup_app(id);
        app?.open_new_window(-1);
        return Boolean(app);
    },
};

const finished = (made, stream) => new Promise((done, failed) => {
    made(stream, (_, result) => {
        try {
            stream.close(null);
            done([result, stream.steal_as_bytes().get_data()]);
        } catch (error) {
            failed(error);
        }
    });
});

function photograph({id, area}) {
    const stream = Gio.MemoryOutputStream.new_resizable();
    if (area)
        return finished((into, done) => new Shell.Screenshot().screenshot_area(area[0], area[1], area[2] - area[0], area[3] - area[1], into, done), stream);
    const texture = find(id)?.paint_to_content(null)?.get_texture();
    if (!texture)
        throw new Error('no such window');
    return finished((into, done) => Shell.Screenshot.composite_to_stream(texture, 0, 0, texture.get_width(), texture.get_height(), 1, null, 0, 0, 1, into, done), stream);
}

export default class Zephyr {
    enable() {
        this.known = new Set();
        this.hands = new Hands();
        taps = new Taps();
        this.face = Gio.DBusExportedObject.wrapJSObject(FACE, this);
        this.face.export(Gio.DBus.session, '/org/zephyr/Shell');
        this.name = Gio.bus_own_name(Gio.BusType.SESSION, NAME, Gio.BusNameOwnerFlags.NONE, null, null, null);
    }

    disable() {
        Gio.bus_unown_name(this.name);
        this.face.unexport();
        taps.end();
        taps = null;
        this.face = this.hands = this.known = null;
    }

    HelloAsync([key], call) {
        let good = false;
        try {
            const path = GLib.build_filenamev([GLib.get_user_data_dir(), 'Zephyr', 'shell.key']);
            const held = new TextDecoder().decode(GLib.file_get_contents(path)[1]).trim();
            good = held.length >= 32 && held === key;
        } catch {
            good = false;
        }
        if (good)
            this.known.add(call.get_sender());
        call.return_value(new GLib.Variant('(b)', [good]));
    }

    refused(call) {
        if (this.known.has(call.get_sender()))
            return false;
        call.return_dbus_error(`${NAME}.Refused`, 'Say hello first');
        return true;
    }

    async AskAsync([text], call) {
        if (this.refused(call))
            return;
        try {
            const {what, ...given} = JSON.parse(text);
            let told = null;
            if (what === 'play')
                await this.hands.perform(given.list);
            else
                told = await work[what](given) ?? null;
            call.return_value(new GLib.Variant('(s)', [JSON.stringify(told)]));
        } catch (error) {
            call.return_dbus_error(`${NAME}.Failed`, `${error}`);
        }
    }

    async ShotAsync([text], call) {
        if (this.refused(call))
            return;
        try {
            const [, bytes] = await photograph(JSON.parse(text));
            call.return_value(new GLib.Variant('(ay)', [bytes]));
        } catch (error) {
            call.return_dbus_error(`${NAME}.Failed`, `${error}`);
        }
    }
}
