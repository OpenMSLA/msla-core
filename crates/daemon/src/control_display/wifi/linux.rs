use crate::control_display::wifi::{ConnectedWiFi, DeviceStruct};
use anyhow::Result;
use tokio::process::Command;
use tracing::debug;

/// Checks availability of `iw` network command
async fn check_iw_available() -> Result<bool> {
    let out = Command::new("iw").arg("--version").output().await?;

    if out.status.success() {
        debug!(
            "iw command available: {}",
            String::from_utf8_lossy(&out.stdout)
        );
        Ok(true)
    } else {
        debug!(
            "iw command not available: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        Ok(false)
    }
}

/// Get list of wifi devices
async fn get_iw_devices() -> Result<Vec<DeviceStruct>> {
    let iw_dev = Command::new("iw").arg("dev").output().await?;

    if !iw_dev.status.success() {
        anyhow::bail!(
            "Cannot get wifi device list: {}",
            String::from_utf8_lossy(&iw_dev.stderr)
        )
    }

    let iw_dev_string = String::from_utf8_lossy(&iw_dev.stdout);

    let mut devices: Vec<DeviceStruct> = Vec::new();
    let mut filled = false;
    let mut temp_dev = DeviceStruct::default();
    for line in iw_dev_string.lines() {
        let trimmed_line = line.trim_start();
        let depth = line.len() - trimmed_line.len();

        match depth {
            1 => {
                if filled {
                    devices.push(temp_dev);
                }
                temp_dev = DeviceStruct::default();
                let iface_name = trimmed_line.split_whitespace().last().unwrap_or_default();
                temp_dev.parent_interface = iface_name.to_string();

                filled = false;
            },

            2 => {
                filled = true;
                let mut kv = trimmed_line.split_whitespace();
                let (Some(key), Some(value)) = (kv.next(), kv.next()) else {
                    continue;
                };

                match key {
                    "wdev" => {
                        temp_dev.wdev = u32::from_str_radix(value.trim_start_matches("0x"), 16)
                            .unwrap_or_default();
                    },

                    "addr" => {
                        temp_dev.addr = value.to_string();
                    },

                    "ssid" => {
                        temp_dev.ssid = Some(value.to_string());
                    },

                    _ => {},
                }
            },

            _ => {},
        }
    }

    if filled {
        devices.push(temp_dev);
    }

    Ok(devices)
}

/// Get current wifi net by device name
async fn get_current_network(dev: String) -> Result<Option<ConnectedWiFi>> {
    let iw_dev = Command::new("iw")
        .args(["dev", &dev, "link"])
        .output()
        .await?;

    if !iw_dev.status.success() {
        anyhow::bail!(
            "Cannot get wifi device status: {}",
            String::from_utf8_lossy(&iw_dev.stderr)
        )
    }

    Ok(parse_link(&String::from_utf8_lossy(&iw_dev.stdout)))
}

fn parse_link(output: &str) -> Option<ConnectedWiFi> {
    if output.to_lowercase().contains("not connected") {
        return None;
    }

    let mut dev = ConnectedWiFi::default();
    for line in output.lines() {
        let trimmed_line = line.trim();
        let mut kv = trimmed_line.split(": ");
        let (Some(key), Some(value)) = (kv.next(), kv.next()) else {
            continue;
        };

        match key {
            "SSID" => dev.ssid = value.to_string(),
            "signal" => {
                let Some(val) = value.split_whitespace().next() else {
                    continue;
                };
                dev.signal = val.parse::<i8>().unwrap_or_default();
            },

            _ => {},
        }
    }

    debug!("Got connected WiFi network info: {:?}", dev);
    Some(dev)
}

#[cfg(test)]
mod tests {
    use super::parse_link;

    #[test]
    fn reads_ssid_and_signal_from_a_connected_interface() {
        let wifi = parse_link(
            "Connected to 00:11:22:33:44:55 (on wlan0)\n\tSSID: Print room\n\tsignal: -67 dBm\n",
        )
        .unwrap();
        assert_eq!(wifi.ssid, "Print room");
        assert_eq!(wifi.signal, -67);
    }

    #[test]
    fn disconnected_interface_has_no_network() {
        assert!(parse_link("Not connected.\n").is_none());
    }

    #[test]
    fn ssid_can_contain_colons_and_spaces() {
        let wifi = parse_link(
            "Connected to 00:11:22:33:44:55 (on wlan0)\n\tSSID: Lab: printers\n\tsignal: -67 dBm\n",
        )
        .unwrap();
        assert_eq!(wifi.ssid, "Lab: printers");
    }
}

/// Get current WiFi connection
pub async fn get_connected_wifi() -> Result<Option<ConnectedWiFi>> {
    let iw_available = check_iw_available().await?;

    if !iw_available {
        debug!("iw command not available! Network manager not available. Install iw packet");
        return Ok(None);
    }

    let devices = get_iw_devices().await?;
    let Some(connected) = devices
        .iter()
        .find(|dev| dev.ssid.is_some() && dev.parent_interface.ne("interface"))
    else {
        debug!("No devices connected");
        return Ok(None);
    };

    get_current_network(connected.parent_interface.clone()).await
}
