#![cfg(unix)]

use anyhow::Result;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use teal_core::ipc::{read_message, write_message, ErrorCode, IpcMessage, IpcPayload, Request, Response};
use tokio::net::{UnixListener, UnixStream};
use tokio::sync::{broadcast, mpsc};

use crate::supervisor::SupervisorCommand;

pub struct IpcServer {
    socket_path: String,
    command_tx: mpsc::Sender<SupervisorCommand>,
    shutdown_rx: broadcast::Receiver<()>,
}

impl IpcServer {
    pub fn new(
        socket_path: &str,
        command_tx: mpsc::Sender<SupervisorCommand>,
        shutdown_rx: broadcast::Receiver<()>,
    ) -> Self {
        Self {
            socket_path: socket_path.to_string(),
            command_tx,
            shutdown_rx,
        }
    }

    pub async fn run(mut self) -> Result<()> {
        let socket_path = Path::new(&self.socket_path);

        if socket_path.exists() {
            std::fs::remove_file(socket_path)?;
        }

        if let Some(parent) = socket_path.parent() {
            std::fs::create_dir_all(parent)?;
        }

        let listener = UnixListener::bind(socket_path)?;

        std::fs::set_permissions(socket_path, std::fs::Permissions::from_mode(0o660))?;

        tracing::info!(path = %self.socket_path, "IPC server listening");

        loop {
            tokio::select! {
                accept_result = listener.accept() => {
                    match accept_result {
                        Ok((stream, _)) => {
                            let command_tx = self.command_tx.clone();
                            tokio::spawn(async move {
                                if let Err(e) = handle_connection(stream, command_tx).await {
                                    tracing::error!(error = %e, "Connection handler error");
                                }
                            });
                        }
                        Err(e) => {
                            tracing::error!(error = %e, "Failed to accept connection");
                        }
                    }
                }
                _ = self.shutdown_rx.recv() => {
                    tracing::info!("IPC server shutting down");
                    break;
                }
            }
        }

        if socket_path.exists() {
            std::fs::remove_file(socket_path)?;
        }

        Ok(())
    }
}

async fn handle_connection(
    mut stream: UnixStream,
    command_tx: mpsc::Sender<SupervisorCommand>,
) -> Result<()> {
    let (mut reader, mut writer) = stream.split();

    loop {
        let message = match read_message(&mut reader).await {
            Ok(msg) => msg,
            Err(e) => {
                if e.to_string().contains("eof") || e.to_string().contains("connection reset") {
                    break;
                }
                tracing::error!(error = %e, "Failed to read message");
                break;
            }
        };

        let response = match message.payload {
            IpcPayload::Request(request) => {
                process_request(request, &command_tx).await
            }
            IpcPayload::Response(_) => {
                Response::error(ErrorCode::InternalError, "Unexpected response message")
            }
        };

        let response_msg = IpcMessage::response(message.id, response);
        if let Err(e) = write_message(&mut writer, &response_msg).await {
            tracing::error!(error = %e, "Failed to write response");
            break;
        }
    }

    Ok(())
}

async fn process_request(
    request: Request,
    command_tx: &mpsc::Sender<SupervisorCommand>,
) -> Response {
    let (response_tx, response_rx) = tokio::sync::oneshot::channel();

    let command = SupervisorCommand {
        request,
        response_tx,
    };

    if command_tx.send(command).await.is_err() {
        return Response::error(ErrorCode::InternalError, "Supervisor channel closed");
    }

    match response_rx.await {
        Ok(response) => response,
        Err(_) => Response::error(ErrorCode::InternalError, "Response channel closed"),
    }
}
