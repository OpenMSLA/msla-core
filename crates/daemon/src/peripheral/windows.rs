#![allow(dead_code)]

use std::sync::Arc;

/// FICTIVE WINDOWS REALIZATION
use crate::peripheral::PhysicalState;
use anyhow::Result;
use msla_core::types::peripheral::StepperPositioning;
use tokio::sync::Mutex;

#[derive(Clone)]
pub struct PeripheralController {
    last_z: Arc<Mutex<f64>>,
    last_uv: Arc<Mutex<bool>>,
}

impl PeripheralController {
    /// Creates new peripheral controller
    pub async fn new() -> Result<Self> {
        let s = Self {
            last_uv: Arc::new(Mutex::new(false)),
            last_z: Arc::new(Mutex::new(0f64)),
        };
        s.init().await?;
        Ok(s)
    }

    /// Initialize/start code
    async fn init(&self) -> Result<()> {
        Ok(())
    }

    /// Home Z axis
    pub async fn home_z(&self, offset: f64) -> Result<()> {
        *self.last_z.lock().await = offset;
        Ok(())
    }

    /// Moves Z axis to a provided pos and with provided speed
    pub async fn move_z_to(
        &self,
        pos: f64,
        _speed: f64,
        positioning: StepperPositioning,
    ) -> Result<()> {
        match positioning {
            StepperPositioning::Absolute => *self.last_z.lock().await = pos,
            StepperPositioning::Relative => *self.last_z.lock().await += pos,
        }
        Ok(())
    }

    /// Turn UV backlight
    pub async fn turn_uv(&self, state: bool) -> Result<()> {
        *self.last_uv.lock().await = state;
        Ok(())
    }

    /// Sets a motor current and returns a current current
    pub async fn set_motor_current(&self, _current: u16) -> Result<u16> {
        Ok(500)
    }

    /// Disable stepper (driver EN pin)
    pub async fn disable_steppers(&self) -> Result<()> {
        Ok(())
    }

    /// Enable stepper (driver EN pin)
    pub async fn enable_steppers(&self) -> Result<()> {
        Ok(())
    }

    /// Get stepper pos (mm)
    pub async fn get_physical_state(&self) -> Result<PhysicalState> {
        Ok(PhysicalState {
            uv_state: *self.last_uv.lock().await,
            z_pos: *self.last_z.lock().await,
        })
    }

    /// Set system fan speed
    pub async fn set_sys_fan_speed(&self, _speed: u8) -> Result<()> {
        Ok(())
    }

    pub async fn reset_client(&self) {}
}
