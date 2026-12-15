//! Generated client bindings for `zwp_virtual_keyboard_manager_v1` (vendored
//! XML, MIT). Generated at compile time by wayland-scanner.

#[allow(unused_imports, clippy::single_component_path_imports)]
use wayland_client;
use wayland_client::protocol::*;

pub mod __interfaces {
    use wayland_client::protocol::__interfaces::*;
    wayland_scanner::generate_interfaces!("protocols/virtual-keyboard-unstable-v1.xml");
}

use self::__interfaces::*;
wayland_scanner::generate_client_code!("protocols/virtual-keyboard-unstable-v1.xml");
