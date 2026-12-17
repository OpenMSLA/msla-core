use anyhow::{Result, anyhow};
use tokio::process::Command;
use tracing::debug;

use crate::control_display::wifi::ConnectedWiFi;

/// Get current WiFi connection
/// TODO: Rewrite this, cuz wifi_scan::scan() causing thread block
pub async fn get_connected_wifi() -> Result<Option<ConnectedWiFi>> {
    let res = Command::new("netsh")
        .args(["wlan", "show", "interfaces"])
        .output()
        .await?;

    if !res.status.success() {
        anyhow::bail!(
            "Cannot get current network: {}",
            String::from_utf8_lossy(&res.stderr)
        );
    }

    let out = String::from_utf8_lossy_owned(res.stdout);
    let Some(bssid_line) = out
        .split('\n')
        .find(|l| l.contains("BSSID"))
        .map(|l| l.chars().filter(|c| c.is_ascii()).collect::<String>())
    else {
        return Ok(None);
    };

    let bssid_line = bssid_line
        .trim()
        .split(':')
        .skip(1)
        .collect::<Vec<&str>>()
        .join(":");

    let bssid = bssid_line.trim();
    let available_wifis = wifi_scan::scan().map_err(|e| anyhow!(e))?;
    let Some(current_wifi) = available_wifis
        .iter()
        .find(|wifi| wifi.mac.to_lowercase().eq(bssid))
    else {
        debug!("Wifi not connected");
        return Ok(None);
    };

    Ok(Some(ConnectedWiFi {
        ssid: current_wifi.ssid.clone(),
        signal: current_wifi.signal_level as i8,
    }))
}
