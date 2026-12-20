use crate::uart::{UARTCommand, Uart, packet::UARTPacket};
use anyhow::{Result, anyhow};
use std::{
    collections::HashMap,
    io,
    sync::{
        Arc,
        OnceLock,
        mpsc::{self, Sender},
    },
    thread::{self, sleep},
    time::Duration,
};
use tokio::{
    sync::{Mutex, oneshot},
    time::timeout,
};
use tracing::{error, info, warn};

#[cfg_attr(target_os = "windows", allow(dead_code))]
pub struct UARTClient {
    pub writer: OnceLock<Sender<UARTCommand>>,

    /// Waiting to answer
    pending: Mutex<HashMap<u8, oneshot::Sender<UARTPacket>>>,
}

#[cfg_attr(target_os = "windows", allow(dead_code))]
impl UARTClient {
    /// Start polling to provided channel and from provided uart
    pub fn spawn_uart(self: Arc<Self>, mut uart: Uart) -> Result<()> {
        let (sending_uarts_tx, sending_uarts_rx) = mpsc::channel::<UARTCommand>();
        self.clone()
            .writer
            .set(sending_uarts_tx)
            .map_err(|e| anyhow!("Cannot init Uart writer: {:?}", e))?;

        let runtime = tokio::runtime::Handle::current();

        thread::spawn(move || {
            loop {
                while let Ok(cmd) = sending_uarts_rx.try_recv() {
                    match cmd {
                        UARTCommand::Send(packet) => {
                            let _ = uart.send(packet);
                        },

                        UARTCommand::Stop => {
                            return;
                        },
                    }
                }

                match uart.read() {
                    Ok(Some(packet)) => {
                        let client = self.clone();
                        runtime.spawn(async move {
                            client.handle_packet(packet).await;
                        });
                    },
                    Ok(None) => continue,
                    Err(err) => {
                        error!("Failed to read from Uart: {err}");

                        if err.kind() == io::ErrorKind::BrokenPipe {
                            info!("Detected broken pipe error! Trying to reinit serial...");
                            match uart.reinit() {
                                Ok(_) => info!("Serial reinit success! Continue work..."),
                                Err(e) => {
                                    error!("Could not reinit serial: {e}");
                                    sleep(Duration::from_secs(5));
                                },
                            }
                        }
                        continue;
                    },
                }
            }
        });

        Ok(())
    }

    /// Create new UART client
    pub fn new(uart: Uart) -> Result<Arc<Self>> {
        let cl = Arc::new(Self {
            writer: OnceLock::new(),
            pending: Mutex::new(HashMap::default()),
        });

        cl.clone().spawn_uart(uart)?;

        Ok(cl)
    }

    /// Create new UART request
    pub async fn request(
        &self,
        packet: UARTPacket,
        response_timeout: Duration,
        retries: u8,
    ) -> Result<UARTPacket> {
        let response_id = packet.packet_id + 1;

        for _ in 0..=retries {
            let (tx, rx) = oneshot::channel();

            {
                let mut pending = self.pending.lock().await;

                if pending.contains_key(&response_id) {
                    anyhow::bail!(
                        "Uart request with response_id 0x{:02X} is already pending",
                        response_id
                    );
                }

                pending.insert(response_id, tx);
            }

            if let Err(err) = self.send(packet.clone()).await {
                self.pending.lock().await.remove(&response_id);
                return Err(err);
            }

            match timeout(response_timeout, rx).await {
                Ok(Ok(response)) => {
                    if response.packet_id != response_id {
                        continue;
                    }
                    return Ok(response);
                },

                Ok(Err(_)) => {
                    self.pending.lock().await.remove(&response_id);
                    anyhow::bail!("Uart reader stopped");
                },

                Err(_) => {
                    warn!("Uart: timeout waiting for 0x{:02X}", response_id);
                    self.pending.lock().await.remove(&response_id);
                },
            }
        }

        anyhow::bail!("Uart request timeout after {} retries", retries)
    }

    /// Send packet to uart
    pub async fn send(&self, packet: UARTPacket) -> Result<()> {
        let w = self.writer.get();
        let writer = w
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("Uart writer is not initialized"))?;

        writer.send(UARTCommand::Send(packet.clone()))?;
        Ok(())
    }

    /// Receive the package and send it
    async fn handle_packet(&self, packet: UARTPacket) {
        let tx = {
            let mut pending = self.pending.lock().await;
            pending.remove(&packet.packet_id)
        };

        if let Some(tx) = tx {
            let _ = tx.send(packet);
        } else {
            warn!(
                "Uart: Received unexpected packet 0x{:02X}",
                packet.packet_id
            );
        }
    }

    /// Resets all pending mutexes
    pub async fn reset_client(&self) {
        self.pending.lock().await.clear();
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use futures_util::poll;

    #[cfg(target_os = "linux")]
    pub(crate) async fn reply(client: &UARTClient, id: u8, payload: &[u8]) {
        client.handle_packet(UARTPacket::new(id, payload)).await;
    }

    pub(crate) fn client() -> (UARTClient, mpsc::Receiver<UARTCommand>) {
        let (writer, commands) = mpsc::channel();
        (
            UARTClient {
                writer: OnceLock::from(writer),
                pending: Mutex::default(),
            },
            commands,
        )
    }

    #[tokio::test]
    async fn completes_only_on_the_matching_reply() {
        let (client, commands) = client();
        let mut request =
            std::pin::pin!(client.request(UARTPacket::new(40, &[1]), Duration::from_secs(5), 0));
        assert!(poll!(&mut request).is_pending());
        assert!(
            matches!(commands.try_recv().unwrap(), UARTCommand::Send(packet) if packet.packet_id == 40 && packet.payload == [1])
        );

        client.handle_packet(UARTPacket::new(43, &[9])).await;
        assert!(poll!(&mut request).is_pending());
        client.handle_packet(UARTPacket::new(41, &[7])).await;
        assert_eq!(request.await.unwrap().payload, [7]);
    }

    #[tokio::test]
    async fn timeout_sends_only_the_initial_attempt_and_allowed_retries() {
        let (client, commands) = client();
        let result = timeout(
            Duration::from_secs(5),
            client.request(UARTPacket::new_empty(62), Duration::ZERO, 2),
        )
        .await
        .unwrap();
        assert!(result.is_err());
        let sent: Vec<_> = commands.try_iter().collect();
        assert_eq!(sent.len(), 3);
        assert!(
            sent.iter().all(
                |command| matches!(command, UARTCommand::Send(packet) if packet.packet_id == 62)
            )
        );
    }

    #[tokio::test]
    async fn reset_releases_the_waiter_and_allows_a_new_request() {
        let (client, commands) = client();
        let mut request =
            std::pin::pin!(client.request(UARTPacket::new_empty(62), Duration::from_secs(5), 0));
        assert!(poll!(&mut request).is_pending());
        commands.try_recv().unwrap();
        client.reset_client().await;
        assert!(
            timeout(Duration::from_secs(1), request)
                .await
                .unwrap()
                .is_err()
        );

        let mut next =
            std::pin::pin!(client.request(UARTPacket::new_empty(62), Duration::from_secs(5), 0));
        assert!(poll!(&mut next).is_pending());
        commands.try_recv().unwrap();
        client.handle_packet(UARTPacket::new(63, &[0])).await;
        assert_eq!(next.await.unwrap().payload, [0]);
    }
}
