#[derive(Default, Debug)]
#[allow(dead_code)]
struct DeviceStruct {
    pub parent_interface: String,
    pub wdev: u32,
    pub addr: String, // mac
    pub ssid: Option<String>,
}

#[derive(Debug, Default)]
pub struct ConnectedWiFi {
    pub ssid: String,
    pub signal: i8,
}

#[cfg(target_os = "linux")]
pub mod linux;

#[cfg(target_os = "linux")]
pub use crate::control_display::wifi::linux::get_connected_wifi;

#[cfg(not(target_os = "linux"))]
pub mod windows;

#[cfg(not(target_os = "linux"))]
pub use crate::control_display::wifi::windows::get_connected_wifi;
