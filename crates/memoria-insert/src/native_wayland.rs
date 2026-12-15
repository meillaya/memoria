//! Native Wayland synthetic keyboard via `zwp_virtual_keyboard_manager_v1`.
//!
//! Each injection builds a one-level XKB keymap assigning every unique input
//! character to its own keycode with the corresponding keysym (Unicode keysyms
//! for non-Latin-1), uploads it through a memfd, sends key press/release pairs
//! in one batch, and syncs once. Paste chords use a single `v` key with the
//! Control (/Shift) modifier applied through the protocol's `modifiers` request.

use std::collections::HashMap;
use std::os::fd::AsFd;

use memoria_platform::memfd;
use wayland_client::Connection;
use wayland_client::Dispatch;
use wayland_client::EventQueue;
use wayland_client::QueueHandle;
use wayland_client::delegate_noop;
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_registry::{self, WlRegistry};
use wayland_client::protocol::wl_seat::WlSeat;

use crate::virtual_keyboard::zwp_virtual_keyboard_manager_v1::ZwpVirtualKeyboardManagerV1;
use crate::virtual_keyboard::zwp_virtual_keyboard_v1::ZwpVirtualKeyboardV1;

struct State;

impl Dispatch<WlRegistry, GlobalListContents> for State {
    fn event(
        _state: &mut Self,
        _proxy: &WlRegistry,
        _event: wl_registry::Event,
        _data: &GlobalListContents,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

delegate_noop!(State: ignore WlSeat);
delegate_noop!(State: ignore ZwpVirtualKeyboardManagerV1);
delegate_noop!(State: ignore ZwpVirtualKeyboardV1);

const KEYMAP_FORMAT_XKB_V1: u32 = 1;
const KEY_STATE_PRESSED: u32 = 1;
const KEY_STATE_RELEASED: u32 = 0;
const MOD_SHIFT: u32 = 1;
const MOD_CONTROL: u32 = 4;

struct Keyboard {
    conn: Connection,
    keyboard: ZwpVirtualKeyboardV1,
    #[allow(dead_code)]
    manager: ZwpVirtualKeyboardManagerV1,
    #[allow(dead_code)]
    seat: WlSeat,
    #[allow(dead_code)]
    queue: EventQueue<State>,
}

impl Keyboard {
    fn connect() -> Result<Self, String> {
        let conn = Connection::connect_to_env().map_err(|e| format!("wayland connect: {e}"))?;
        let (globals, event_queue) =
            registry_queue_init::<State>(&conn).map_err(|e| format!("wayland registry: {e}"))?;
        let qh = event_queue.handle();
        let manager: ZwpVirtualKeyboardManagerV1 = globals
            .bind(&qh, 1..=1, ())
            .map_err(|e| format!("virtual keyboard manager unavailable: {e}"))?;
        let seat: WlSeat = globals
            .bind(&qh, 1..=9, ())
            .map_err(|e| format!("no wl_seat: {e}"))?;
        let keyboard = manager.create_virtual_keyboard(&seat, &qh, ());
        Ok(Self {
            conn,
            keyboard,
            manager,
            seat,
            queue: event_queue,
        })
    }

    fn sync(&self) -> Result<(), String> {
        // The event queue belongs to the connection; a roundtrip dispatches
        // events into the no-op state and waits for the compositor.
        self.conn
            .roundtrip()
            .map(|_| ())
            .map_err(|e| format!("wayland roundtrip: {e}"))
    }

    fn upload(&self, keymap: &str) -> Result<(), String> {
        let mut data = keymap.as_bytes().to_vec();
        data.push(0);
        let len = data.len() as u32;
        let fd = memfd::bytes("memoria-keymap", &data).map_err(|e| format!("memfd: {e}"))?;
        self.keyboard.keymap(KEYMAP_FORMAT_XKB_V1, fd.as_fd(), len);
        self.sync()
    }
}

impl Drop for Keyboard {
    fn drop(&mut self) {
        self.keyboard.destroy();
        let _ = self.conn.flush();
    }
}

fn keysym(c: char) -> u32 {
    match c {
        '\n' | '\r' => 0xff0d,
        '\t' => 0xff09,
        '\x1b' => 0xff1b,
        c if (c as u32) < 0x100 => c as u32,
        c => 0x0100_0000 + c as u32,
    }
}

/// Build a one-level keymap mapping each unique char to keycodes 8, 9, ...
/// Returns the keymap text and the keycode assigned to each unique char.
fn build_keymap(chars: &[char]) -> (String, HashMap<char, u32>) {
    // Wayland `wl_keyboard.key` carries Linux evdev keycodes, while XKB keycodes
    // are evdev + 8. Keymap entries therefore map <K{evdev}> to evdev + 8 and
    // key events send the evdev number.
    const EVDEV_START: u32 = 2;
    let mut map: HashMap<char, u32> = HashMap::new();
    let mut unique: Vec<char> = Vec::new();
    for &c in chars {
        if let std::collections::hash_map::Entry::Vacant(slot) = map.entry(c) {
            let evdev = EVDEV_START + unique.len() as u32;
            slot.insert(evdev);
            unique.push(c);
        }
    }
    let last = EVDEV_START + unique.len().saturating_sub(1) as u32;
    let mut out = String::new();
    out.push_str("xkb_keymap {\n");
    out.push_str("  xkb_keycodes \"memoria\" {\n");
    out.push_str(&format!("    minimum = {};\n", EVDEV_START + 8));
    out.push_str(&format!("    maximum = {};\n", last + 8));
    for (i, _) in unique.iter().enumerate() {
        let evdev = EVDEV_START + i as u32;
        out.push_str(&format!("    <K{evdev}> = {};\n", evdev + 8));
    }
    out.push_str("  };\n");
    out.push_str("  xkb_types \"memoria\" {\n");
    out.push_str("    type \"ONE_LEVEL\" {\n");
    out.push_str("      modifiers = none;\n");
    out.push_str("      level_name[Level1] = \"Any\";\n");
    out.push_str("    };\n");
    out.push_str("  };\n");
    out.push_str("  xkb_symbols \"memoria\" {\n");
    for (i, c) in unique.iter().enumerate() {
        let evdev = EVDEV_START + i as u32;
        out.push_str(&format!(
            "    key <K{evdev}> {{ [ 0x{:x} ] }};\n",
            keysym(*c)
        ));
    }
    out.push_str("  };\n");
    out.push_str("};\n");
    (out, map)
}

/// Type `text` through the compositor's virtual keyboard. Returns an error when
/// the compositor lacks the protocol or anything in the Wayland exchange fails,
/// so callers can fall back to `wtype`.
pub fn type_text(text: &str) -> Result<(), String> {
    let chars: Vec<char> = text.chars().collect();
    if chars.is_empty() {
        return Ok(());
    }
    let (keymap, map) = build_keymap(&chars);
    let kb = Keyboard::connect()?;
    kb.upload(&keymap)?;
    for c in &chars {
        let code = map[c];
        kb.keyboard.key(0, code, KEY_STATE_PRESSED);
        kb.keyboard.key(0, code, KEY_STATE_RELEASED);
    }
    kb.conn.flush().map_err(|e| format!("wayland flush: {e}"))?;
    kb.sync()
}

/// Send Ctrl+V (or Ctrl+Shift+V) through the virtual keyboard.
pub fn paste_chord(ctrl_shift: bool) -> Result<(), String> {
    let (keymap, map) = build_keymap(&['v']);
    let kb = Keyboard::connect()?;
    kb.upload(&keymap)?;
    let code = map[&'v'];
    let mods = if ctrl_shift {
        MOD_CONTROL | MOD_SHIFT
    } else {
        MOD_CONTROL
    };
    kb.keyboard.modifiers(mods, 0, 0, 0);
    kb.keyboard.key(0, code, KEY_STATE_PRESSED);
    kb.keyboard.key(0, code, KEY_STATE_RELEASED);
    kb.keyboard.modifiers(0, 0, 0, 0);
    kb.conn.flush().map_err(|e| format!("wayland flush: {e}"))?;
    kb.sync()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keymap_has_one_key_per_unique_char() {
        let (km, map) = build_keymap(&['a', 'b', 'a', ' ', '!']);
        // evdev 2..5 map to XKB keycodes 10..13; key events carry evdev.
        assert!(km.contains("minimum = 10;"));
        assert!(km.contains("maximum = 13;"));
        assert!(km.contains("<K2> = 10;"));
        assert!(km.contains("key <K2> { [ 0x61 ] };"));
        assert!(km.contains("key <K5> { [ 0x21 ] };"));
        assert_eq!(map[&'a'], 2);
        assert_eq!(map[&'b'], 3);
        assert_eq!(map[&' '], 4);
        assert_eq!(map[&'!'], 5);
    }

    #[test]
    fn unicode_keysyms_use_supplementary_range() {
        assert_eq!(keysym('a'), 0x61);
        assert_eq!(keysym('\n'), 0xff0d);
        assert_eq!(keysym('é'), 0xe9);
        assert_eq!(keysym('中'), 0x0100_4e2d);
    }
}
