use anyhow::Result;
use windows::Win32::{
    Foundation::{ERROR_SUCCESS, HANDLE},
    NetworkManagement::WiFi::*,
};

use crate::control_display::wifi::ConnectedWiFi;
use std::{ffi::c_void, ptr, slice};

fn quality_to_dbm(quality: u32) -> i32 {
    let q = quality.min(100) as i32;
    (q / 2) - 100
}

/// Get current WiFi connection
pub async fn get_connected_wifi() -> Result<Option<ConnectedWiFi>> {
    unsafe {
        let mut ver = 0;
        let mut handle = HANDLE::default();
        if WlanOpenHandle(2, None, &mut ver, &mut handle) != ERROR_SUCCESS.0 {
            return Ok(None);
        }

        let mut list_ptr: *mut WLAN_INTERFACE_INFO_LIST = ptr::null_mut();
        if WlanEnumInterfaces(handle, None, &mut list_ptr) == ERROR_SUCCESS.0 {
            let count = (*list_ptr).dwNumberOfItems as usize;
            let ifaces = slice::from_raw_parts((*list_ptr).InterfaceInfo.as_ptr(), count);

            for iface in ifaces {
                let mut sz = 0;
                let mut raw_ptr: *mut c_void = ptr::null_mut();
                let res = WlanQueryInterface(
                    handle,
                    &iface.InterfaceGuid,
                    wlan_intf_opcode_current_connection,
                    None,
                    &mut sz,
                    &mut raw_ptr,
                    None,
                );

                if res == ERROR_SUCCESS.0 && !raw_ptr.is_null() {
                    let conn = &*(raw_ptr as *const WLAN_CONNECTION_ATTRIBUTES);
                    let assoc = &conn.wlanAssociationAttributes;
                    let ssid_bytes =
                        &assoc.dot11Ssid.ucSSID[..assoc.dot11Ssid.uSSIDLength as usize];
                    let ssid = String::from_utf8_lossy(ssid_bytes);

                    WlanFreeMemory(raw_ptr);

                    return Ok(Some(ConnectedWiFi {
                        ssid: ssid.to_string(),
                        signal: quality_to_dbm(assoc.wlanSignalQuality).abs() as i8,
                    }));
                }
            }
            WlanFreeMemory(list_ptr.cast());
        }
        WlanCloseHandle(handle, None);
    }

    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::quality_to_dbm;

    #[test]
    fn converts_windows_signal_quality_to_dbm() {
        for (quality, dbm) in [(0, -100), (50, -75), (100, -50), (500, -50)] {
            assert_eq!(quality_to_dbm(quality), dbm);
        }
    }
}
