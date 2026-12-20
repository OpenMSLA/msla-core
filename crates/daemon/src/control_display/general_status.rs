use crate::{
    control_display::{
        response_builder::{CommandContext, DisplayUartResponse},
        wifi::get_connected_wifi,
    },
    uart::packet::UARTPacket,
};
use anyhow::Result;
use local_ip_address::local_ip;
use msla_core::types::printer_manager::PrinterState;
use std::net::IpAddr;
use tracing::error;

/// General printing info: State, state data, optional state flags
pub struct GeneralStatusResponse {
    packet: UARTPacket,
}

impl DisplayUartResponse for GeneralStatusResponse {
    fn build(context: CommandContext) -> Result<Self> {
        let mut p = UARTPacket::new_empty(context.get_response_packet_id());
        let st = context.state.borrow().clone();

        match &st {
            PrinterState::Idle => p.write_u8(0),
            PrinterState::Printing(s)
            | PrinterState::Paused(s)
            | PrinterState::Pausing(s)
            | PrinterState::Resuming(s) => {
                if let Some(model) = s.model.upgrade() {
                    let current_ir = model.ir.get(s.current_ir_index);
                    let est = current_ir
                        .map(|ir| ir.estimated_remaining)
                        .unwrap_or_default();

                    let current_ir_duration = current_ir
                        .map(|ir| ir.calc_command_duration())
                        .unwrap_or_default();

                    match st {
                        PrinterState::Printing(_) => p.write_u8(1),
                        PrinterState::Paused(_) => p.write_u8(2),
                        PrinterState::Pausing(_) => p.write_u8(7),
                        PrinterState::Resuming(_) => p.write_u8(8),
                        _ => unreachable!(),
                    }

                    // LAYERS
                    // current layer
                    p.write_u16(s.printing_layer as u16);
                    // total layers
                    p.write_u16(model.model_meta.total_layer_count as u16);

                    // IR
                    // current ir index
                    p.write_u32(s.current_ir_index as u32);
                    // total ir len
                    p.write_u32(model.ir.len() as u32);

                    // IR DURATION
                    // duration of current ir
                    p.write_u32(current_ir_duration.as_secs_f32() as u32);
                    // full estimated printing time
                    p.write_u32(model.model_meta.estimated_printing_time as u32);
                    // estimated finish time

                    if matches!(st, PrinterState::Printing(_)) {
                        p.write_u32(
                            est.checked_sub(s.current_ir_elapsed.elapsed())
                                .unwrap_or_default()
                                .as_secs() as u32,
                        );
                    } else {
                        p.write_u32(est.as_secs() as u32);
                    }

                    // total elapsed secs
                    p.write_u32(s.total_elapsed.elapsed().as_secs() as u32);
                } else {
                    p.write_u8(3);
                    p.write_string("Internal core error: Model lost");
                }
            },
            PrinterState::Error(e) => {
                p.write_u8(3);
                p.write_string(e.to_string());
            },
            PrinterState::Busy => p.write_u8(4),
            PrinterState::Aborted => p.write_u8(5),
            PrinterState::Finished { total_elapsed } => {
                p.write_u8(6);
                p.write_u32(total_elapsed.as_secs() as u32);
            },
        };

        Ok(Self { packet: p })
    }

    fn send(self: Box<Self>) -> Option<UARTPacket> {
        Some(self.packet)
    }
}

/// General mechanical printer info
pub struct MechanicalStatusResponse {
    packet: UARTPacket,
}

impl DisplayUartResponse for MechanicalStatusResponse {
    fn build(context: CommandContext) -> Result<Self>
    where
        Self: std::marker::Sized,
    {
        let mut p = UARTPacket::new_empty(context.get_response_packet_id());
        let ps = context
            .tokio_rt
            .block_on(context.peripheral.get_physical_state())?;

        p.write_u8(ps.uv_state as u8);
        p.write_f32(ps.z_pos as f32);

        Ok(Self { packet: p })
    }

    fn send(self: Box<Self>) -> Option<UARTPacket> {
        Some(self.packet)
    }
}

/// General mechanical printer info
pub struct GeneralMachineInfoResponse {
    packet: UARTPacket,
}

impl DisplayUartResponse for GeneralMachineInfoResponse {
    fn build(context: CommandContext) -> Result<Self>
    where
        Self: std::marker::Sized,
    {
        let mut p = UARTPacket::new_empty(context.get_response_packet_id());
        p.write_string(env!("CARGO_PKG_VERSION").to_owned());

        Ok(Self { packet: p })
    }

    fn send(self: Box<Self>) -> Option<UARTPacket> {
        Some(self.packet)
    }
}

/// General network connection status
/// Packet format
///
///                         Only present if wifi available
///     1 byte            | 2 byte + len       1 byte     |      1 byte       4 bytes (octets) (u32) in le
/// <wifi-data-available> | <wifi-ssid>   <wifi-strength> | <ip-availability> <ipv4>
pub struct GeneralNetworkStatusResponse {
    packet: UARTPacket,
}

impl DisplayUartResponse for GeneralNetworkStatusResponse {
    fn build(context: CommandContext) -> Result<Self>
    where
        Self: std::marker::Sized,
    {
        let mut p = UARTPacket::new_empty(context.get_response_packet_id());
        let current_wifi = context.tokio_rt.block_on(get_connected_wifi());

        match current_wifi {
            // Wifi connected
            Ok(Some(wifi)) => {
                p.write_u8(1);

                p.write_string(wifi.ssid);
                p.write_u8(wifi.signal.unsigned_abs());
            },

            // Wifi not connected
            Ok(None) => {
                p.write_u8(0);
            },

            // Data get error
            Err(e) => {
                error!("Cannot get current wifi status: {e}");
                p.write_u8(0);
            },
        }

        // Current local ip
        match local_ip() {
            Ok(ip) => match ip {
                IpAddr::V4(ip) => {
                    p.write_u8(1);
                    p.write_u32(u32::from_le_bytes(ip.octets()));
                },
                // IDK why method that returns "local IPv4 address"
                // returns IpAddr instead of Ipv4Addr
                IpAddr::V6(_) => p.write_u8(0),
            },
            Err(e) => {
                p.write_u8(0);
                error!("Cannot get local ip: {e}")
            },
        }

        Ok(Self { packet: p })
    }

    fn send(self: Box<Self>) -> Option<UARTPacket> {
        Some(self.packet)
    }
}

/// Ping-Pong
pub struct PingResponse {
    packet: UARTPacket,
}

impl DisplayUartResponse for PingResponse {
    fn build(context: CommandContext) -> Result<Self>
    where
        Self: std::marker::Sized,
    {
        Ok(Self {
            packet: UARTPacket::new_empty(context.get_response_packet_id()),
        })
    }

    fn send(self: Box<Self>) -> Option<UARTPacket> {
        Some(self.packet)
    }
}
