use crate::{
    config::get_config,
    peripheral::PhysicalState,
    uart::{Uart, packet::UARTPacket, uart_client::UARTClient},
};
use anyhow::{Result, anyhow};
use msla_core::types::peripheral::StepperPositioning;
use std::{sync::Arc, time::Duration};
use tokio::sync::Mutex;
use tracing::debug;

#[derive(Clone)]
pub struct PeripheralController {
    pub uart: Arc<UARTClient>,

    /// Last z pos
    /// Needed for timeout calculating
    pub latest_z_pos: Arc<Mutex<f64>>,
}

impl PeripheralController {
    /// Creates new peripheral controller
    pub async fn new() -> Result<Self> {
        let config = get_config().await;
        let controller = Self {
            uart: UARTClient::new(Uart::open(
                config.peripheral.uart.clone(),
                config.peripheral.baud_rate,
            )?)?,
            latest_z_pos: Arc::new(Mutex::new(0.0)),
        };

        controller.init().await?;
        Ok(controller)
    }

    /// Initialize/start code
    async fn init(&self) -> Result<()> {
        self.disable_steppers().await?;
        self.turn_uv(false).await?;

        Ok(())
    }

    /// Home Z axis and precise to a offset
    pub async fn home_z(&self, offset: f64) -> Result<()> {
        self.uart
            .request(UARTPacket::new(56, &[]), Duration::from_secs(150), 3)
            .await?;

        *self.latest_z_pos.lock().await = 0.0;

        debug!("Precising Z pos to a {offset}mm...");
        self.move_z_to(offset, 30.0, StepperPositioning::Absolute)
            .await
    }

    /// Moves Z axis to a provided pos and with provided speed
    pub async fn move_z_to(
        &self,
        pos: f64,
        speed: f64,
        positioning: StepperPositioning,
    ) -> Result<()> {
        let mut buf: Vec<u8> = Vec::new();

        buf.extend(pos.to_le_bytes());
        buf.extend(speed.to_le_bytes());

        match positioning {
            StepperPositioning::Absolute => buf.push(0),
            StepperPositioning::Relative => buf.push(1),
        }

        let delta_pos = { *self.latest_z_pos.lock().await - pos }.abs();
        let timeout = Duration::from_secs_f64((delta_pos / (speed.abs() / 60.0)) + 30.0);
        debug!("Motor waiting timeout is: {:?}", timeout);

        let mut packet = self
            .uart
            .request(UARTPacket::new(50, &buf), timeout, 3)
            .await?;

        match packet.read_u8() {
            Some(0) => {
                *self.latest_z_pos.lock().await = pos;
                Ok(())
            },
            Some(n) => anyhow::bail!(format!("Peripheral returned error {n}")),
            None => anyhow::bail!(format!("Peripheral returned unknown error")),
        }
    }

    /// Turn UV backlight
    pub async fn turn_uv(&self, state: bool) -> Result<()> {
        self.uart
            .request(
                UARTPacket::new(40, &[state.into()]),
                Duration::from_millis(500),
                3,
            )
            .await?;

        Ok(())
    }

    /// Sets a motor current and returns a current current
    pub async fn set_motor_current(&self, current: u16) -> Result<u16> {
        let mut packet = UARTPacket::new_empty(52);
        packet.write_u16(current);

        let mut packet = self
            .uart
            .request(packet, Duration::from_millis(500), 3)
            .await?;

        packet
            .read_u16()
            .ok_or(anyhow!("Current in packet not found"))
    }

    /// Disable stepper (driver EN pin)
    pub async fn disable_steppers(&self) -> Result<()> {
        self.uart
            .request(UARTPacket::new(58, &[]), Duration::from_millis(500), 3)
            .await?;

        Ok(())
    }

    /// Enable stepper (driver EN pin)
    pub async fn enable_steppers(&self) -> Result<()> {
        self.uart
            .request(UARTPacket::new(60, &[]), Duration::from_millis(500), 3)
            .await?;

        Ok(())
    }

    /// Get stepper pos (mm)
    pub async fn get_physical_state(&self) -> Result<PhysicalState> {
        let mut res = self
            .uart
            .request(UARTPacket::new(62, &[]), Duration::from_millis(1000), 3)
            .await?;

        Ok(PhysicalState {
            uv_state: res.read_bool().ok_or(anyhow!("Cannot extract uv state"))?,
            z_pos: res
                .read_f64()
                .ok_or(anyhow!("Cannot extract stepper pos"))?,
        })
    }

    /// Set system fan speed
    pub async fn set_sys_fan_speed(&self, speed: u8) -> Result<()> {
        let mut packet = UARTPacket::new_empty(70);
        packet.write_u8(speed);

        self.uart.send(packet).await?;

        Ok(())
    }

    pub async fn reset_client(&self) {
        self.uart.reset_client().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::uart::{
        UARTCommand,
        uart_client::tests::{client, reply},
    };
    use futures_util::poll;
    use std::sync::mpsc::Receiver;

    fn peripheral() -> (PeripheralController, Receiver<UARTCommand>) {
        let (uart, commands) = client();
        (
            PeripheralController {
                uart: Arc::new(uart),
                latest_z_pos: Arc::new(Mutex::new(0.0)),
            },
            commands,
        )
    }

    #[tokio::test]
    async fn enables_uv_with_the_hardware_opcode_and_waits_for_ack() {
        let (peripheral, commands) = peripheral();
        let mut request = std::pin::pin!(peripheral.turn_uv(true));
        assert!(poll!(&mut request).is_pending());
        assert!(
            matches!(commands.try_recv().unwrap(), UARTCommand::Send(packet) if packet.packet_id == 40 && packet.payload == [1])
        );
        reply(&peripheral.uart, 41, &[]).await;
        request.await.unwrap();
    }

    #[tokio::test]
    async fn physical_state_requires_a_complete_hardware_reply() {
        let (peripheral, commands) = peripheral();
        let mut request = std::pin::pin!(peripheral.get_physical_state());
        assert!(poll!(&mut request).is_pending());
        assert!(
            matches!(commands.try_recv().unwrap(), UARTCommand::Send(packet) if packet.packet_id == 62 && packet.payload.is_empty())
        );
        reply(&peripheral.uart, 63, &[1]).await;
        assert!(request.await.is_err());
    }

    #[tokio::test]
    async fn failed_move_does_not_update_cached_position() {
        let (peripheral, commands) = peripheral();
        *peripheral.latest_z_pos.lock().await = 4.0;
        let mut request =
            std::pin::pin!(peripheral.move_z_to(2.0, 60.0, StepperPositioning::Relative));
        assert!(poll!(&mut request).is_pending());
        let UARTCommand::Send(packet) = commands.try_recv().unwrap() else {
            panic!("missing move packet")
        };
        assert_eq!(packet.packet_id, 50);
        assert_eq!(
            packet.payload,
            b"\x00\x00\x00\x00\x00\x00\x00\x40\x00\x00\x00\x00\x00\x00\x4e\x40\x01"
        );
        reply(&peripheral.uart, 51, &[1]).await;
        assert!(request.await.is_err());
        assert_eq!(*peripheral.latest_z_pos.lock().await, 4.0);
    }
}
