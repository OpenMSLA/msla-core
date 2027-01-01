use anyhow::Result;
use msla_core::config;
use tokio::net::UdpSocket;
use tracing::{debug, error, info};

use crate::{
    broadcast::data_writer::DataWriter,
    model_loader::get_supported_file_extensions_mapping,
};
mod data_writer;

/// Start broadcast listener
pub async fn start_broadcast() {
    tokio::select! {
        res = broadcast() => {
            if let Err(e) = res {
                error!("Broadcast listener err: {}", e);
            }
        },
        _ = tokio::signal::ctrl_c() => {
            info!("Stopping broadcast server");
        }
    }
}

async fn broadcast() -> Result<()> {
    let config = config::get_config().await;
    let socket = UdpSocket::bind((
        config.broadcast_listener.addr.clone(),
        config.broadcast_listener.port,
    ))
    .await?;

    info!("Started UDP broadcast server");

    let mut buf = [0u8; 1500];
    loop {
        let (len, addr) = socket.recv_from(&mut buf).await?;
        let packet = &buf[..len];

        if packet.len() < 3 {
            continue;
        }

        if packet[0] != 0xAA || packet[1] != 0x55 {
            continue;
        }

        match packet[2] {
            // DISCOVER
            0x01 => {
                debug!("Discovery from {addr}");

                let hash = match mid::get("open-msla-non-secret-salt") {
                    Ok(hash) => {
                        println!("Static hash: {hash}");
                        hash
                    },
                    Err(e) => {
                        error!("Error generating static hw hash: {e}");
                        String::new()
                    },
                };
                let reply = discovery_reply(&config.global.machine_name, &hash);
                socket.send_to(reply.send(), addr).await?;
            },

            _ => {
                debug!("Unknown command");
            },
        }
    }
}

fn discovery_reply(machine_name: &str, hardware_id: &str) -> DataWriter {
    let mut reply = DataWriter::new();
    reply.payload.extend([0xaa, 0x55, 0x02]);
    reply.write_string(machine_name);
    reply.write_string(env!("CARGO_PKG_VERSION"));
    reply.write_string(hardware_id);

    let mut extensions: Vec<_> = get_supported_file_extensions_mapping().keys().collect();
    extensions.sort_unstable();
    reply.write_u8(extensions.len() as u8);
    for extension in extensions {
        reply.write_string(extension);
    }

    reply
}

#[cfg(test)]
mod tests {
    use super::discovery_reply;

    #[test]
    fn advertises_machine_version_and_supported_formats_without_hardware_id() {
        let version = env!("CARGO_PKG_VERSION");
        let expected = [
            &b"\xaa\x55\x02\x05bench"[..],
            &[version.len() as u8],
            version.as_bytes(),
            b"\x00\x02\x06photon\x03zip",
        ]
        .concat();
        assert_eq!(discovery_reply("bench", "").send(), expected);
    }
}
