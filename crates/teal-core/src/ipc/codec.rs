use crate::error::IpcError;
use crate::ipc::IpcMessage;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

pub async fn write_message<W: AsyncWriteExt + Unpin>(
    writer: &mut W,
    message: &IpcMessage,
) -> Result<(), IpcError> {
    let json = serde_json::to_vec(message)?;
    let len = (json.len() as u32).to_be_bytes();
    writer.write_all(&len).await?;
    writer.write_all(&json).await?;
    writer.flush().await?;
    Ok(())
}

pub async fn read_message<R: AsyncReadExt + Unpin>(reader: &mut R) -> Result<IpcMessage, IpcError> {
    let mut len_buf = [0u8; 4];
    reader.read_exact(&mut len_buf).await?;
    let len = u32::from_be_bytes(len_buf) as usize;

    if len > 10 * 1024 * 1024 {
        return Err(IpcError::Protocol(format!(
            "Message too large: {} bytes",
            len
        )));
    }

    let mut buf = vec![0u8; len];
    reader.read_exact(&mut buf).await?;

    serde_json::from_slice(&buf).map_err(IpcError::from)
}
