#![cfg_attr(target_os = "windows", allow(unused))]

use std::time::Duration;

use anyhow::Result;
use tokio::time::sleep;
use tracing::error;

use crate::{peripheral::PeripheralController, sys_fan::therm::get_temp};
mod therm;

/// Start sys fan
pub async fn start_fan(peripheral_controller: PeripheralController) -> Result<()> {
    #[cfg(target_os = "linux")]
    loop {
        if let Err(e) = fan_loop(&peripheral_controller).await {
            error!("System fan error: {}", e);
            sleep(Duration::from_secs(5)).await;
        }
    }

    #[cfg(not(target_os = "linux"))]
    Ok(())
}

#[allow(unused)]
async fn fan_loop(peripheral_controller: &PeripheralController) -> Result<()> {
    loop {
        let temp = get_temp().await?;

        peripheral_controller
            .set_sys_fan_speed(fan_pwm(temp))
            .await?;

        sleep(Duration::from_secs(3)).await;
    }
}

fn fan_pwm(temp: i32) -> u8 {
    let duty = ((f64::from(temp) - 40.0) / 20.0).clamp(0.0, 1.0);
    (duty * 255.0).round() as u8
}

#[cfg(test)]
mod tests {
    use super::fan_pwm;

    #[test]
    fn fan_is_off_at_and_below_forty_degrees() {
        assert_eq!(fan_pwm(25), 0);
        assert_eq!(fan_pwm(40), 0);
    }

    #[test]
    fn fan_ramps_linearly_and_saturates_at_sixty_degrees() {
        for (temp, expected) in [(45, 64), (50, 128), (55, 191), (60, 255), (85, 255)] {
            assert_eq!(fan_pwm(temp), expected, "{temp}°C");
        }
    }
}
