use anyhow::Result;
use teal_core::config::GlobalConfig;
use teal_core::error::IpcError;
use teal_core::ipc::{read_message, write_message, IpcMessage, IpcPayload, Request, Response};

pub struct DaemonClient {
    socket_path: String,
}

impl DaemonClient {
    pub fn new(socket_path: &str) -> Self {
        Self {
            socket_path: socket_path.to_string(),
        }
    }

    pub fn from_config(config: &GlobalConfig) -> Self {
        Self::new(&config.daemon.socket_path)
    }

    pub fn default_socket() -> Self {
        Self::new("/var/run/teal.sock")
    }

    #[cfg(unix)]
    pub async fn send(&self, request: Request) -> Result<Response, IpcError> {
        use tokio::net::UnixStream;

        let mut stream = UnixStream::connect(&self.socket_path).await.map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound
                || e.kind() == std::io::ErrorKind::ConnectionRefused
            {
                IpcError::ConnectionRefused
            } else {
                IpcError::Io(e)
            }
        })?;

        let message = IpcMessage::request(request);
        let (mut reader, mut writer) = stream.split();

        write_message(&mut writer, &message).await?;

        let response_msg = read_message(&mut reader).await?;

        match response_msg.payload {
            IpcPayload::Response(response) => Ok(response),
            IpcPayload::Request(_) => Err(IpcError::Protocol(
                "Received request instead of response".into(),
            )),
        }
    }

    #[cfg(not(unix))]
    pub async fn send(&self, _request: Request) -> Result<Response, IpcError> {
        Err(IpcError::Protocol(
            "Unix sockets are not supported on this platform. Teal requires Linux.".into(),
        ))
    }

    pub async fn ping(&self) -> Result<String, IpcError> {
        match self.send(Request::Ping).await? {
            Response::Success(teal_core::ipc::ResponseData::Pong { version }) => Ok(version),
            Response::Error { message, .. } => Err(IpcError::Protocol(message)),
            _ => Err(IpcError::Protocol("Unexpected response".into())),
        }
    }
}
