use crate::supervisor::DaemonSupervisor;
use anyhow::Result;
use rrgb_core::ipc::MAX_IPC_FRAME_BYTES;
use rrgb_core::{IpcRequest, IpcResponse};
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::windows::named_pipe::{NamedPipeServer, ServerOptions};

pub async fn run_ipc_server(
    pipe_name: String,
    supervisor: Arc<DaemonSupervisor>,
    shutdown_notify: Arc<tokio::sync::Notify>,
) -> Result<()> {
    let mut server = ServerOptions::new()
        .first_pipe_instance(true)
        .create(&pipe_name)?;

    tracing::info!("Named Pipe IPC listening on {pipe_name}");

    loop {
        tokio::select! {
            _ = shutdown_notify.notified() => {
                tracing::info!("IPC server stopping");
                break;
            }
            connect_res = server.connect() => {
                connect_res?;
                let connected = server;
                server = ServerOptions::new().create(&pipe_name)?;
                let sup = Arc::clone(&supervisor);
                tokio::spawn(async move {
                    if let Err(e) = handle_client(connected, sup).await {
                        tracing::debug!("IPC client closed: {e}");
                    }
                });
            }
        }
    }
    Ok(())
}

async fn handle_client(
    mut pipe: NamedPipeServer,
    supervisor: Arc<DaemonSupervisor>,
) -> Result<()> {
    loop {
        let mut len_buf = [0u8; 4];
        match pipe.read_exact(&mut len_buf).await {
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::BrokenPipe => return Ok(()),
            Err(e) => return Err(e.into()),
        }
        let len = u32::from_le_bytes(len_buf) as usize;
        if len > MAX_IPC_FRAME_BYTES {
            let resp = IpcResponse::Error(format!("request too large: {len} bytes"));
            write_async_frame(&mut pipe, &resp).await?;
            return Ok(());
        }
        let mut payload = vec![0u8; len];
        pipe.read_exact(&mut payload).await?;

        let response = match serde_json::from_slice::<IpcRequest>(&payload) {
            Ok(req) => supervisor.handle_request(req),
            Err(e) => IpcResponse::Error(format!("invalid JSON request: {e}")),
        };
        write_async_frame(&mut pipe, &response).await?;
    }
}

async fn write_async_frame(pipe: &mut NamedPipeServer, resp: &IpcResponse) -> Result<()> {
    let bytes = rrgb_core::ipc::encode_frame(resp)?;
    pipe.write_all(&bytes).await?;
    pipe.flush().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rrgb_core::{AppConfig, EffectConfig};
    use rrgb_plugin_host::MockHidTransport;
    use std::path::PathBuf;
    use tokio::net::windows::named_pipe::ClientOptions;

    async fn send_req(
        client: &mut tokio::net::windows::named_pipe::NamedPipeClient,
        req: &IpcRequest,
    ) -> IpcResponse {
        let bytes = rrgb_core::ipc::encode_frame(req).unwrap();
        client.write_all(&bytes).await.unwrap();
        client.flush().await.unwrap();
        let mut len_buf = [0u8; 4];
        client.read_exact(&mut len_buf).await.unwrap();
        let len = u32::from_le_bytes(len_buf) as usize;
        let mut buf = vec![0u8; len];
        client.read_exact(&mut buf).await.unwrap();
        serde_json::from_slice(&buf).unwrap()
    }

    #[tokio::test]
    async fn ipc_named_pipe_round_trips_commands_and_preview() {
        let pipe = format!(r"\\.\pipe\rrgb_test_{}", std::process::id());
        let tmp_cfg = std::env::temp_dir()
            .join(format!("rrgb_ipc_test_{}", std::process::id()))
            .join("config.toml");

        let notify = Arc::new(tokio::sync::Notify::new());
        let sup = DaemonSupervisor::new(
            AppConfig::default(),
            tmp_cfg.clone(),
            Arc::new(MockHidTransport::default()),
            Arc::clone(&notify),
        );
        let render_join = sup.start_render_loop();

        let server_pipe = pipe.clone();
        let server_sup = Arc::clone(&sup);
        let server_notify = Arc::clone(&notify);
        let server_task = tokio::spawn(async move {
            let _ = run_ipc_server(server_pipe, server_sup, server_notify).await;
        });

        // Wait briefly for server to bind pipe
        tokio::time::sleep(std::time::Duration::from_millis(60)).await;
        let mut client = ClientOptions::new().open(&pipe).unwrap();

        assert_eq!(send_req(&mut client, &IpcRequest::Ping).await, IpcResponse::Pong);
        assert_eq!(
            send_req(&mut client, &IpcRequest::SetBrightness(0.5)).await,
            IpcResponse::Ok
        );
        assert_eq!(
            send_req(
                &mut client,
                &IpcRequest::SetEffect(EffectConfig::Solid {
                    color: "#ff0000".into()
                })
            )
            .await,
            IpcResponse::Ok
        );

        tokio::time::sleep(std::time::Duration::from_millis(60)).await;
        let preview = send_req(
            &mut client,
            &IpcRequest::GetPreviewFrame {
                width: 32,
                height: 20,
            },
        )
        .await;
        match preview {
            IpcResponse::PreviewFrame {
                width,
                height,
                rgb_bytes,
            } => {
                assert_eq!((width, height), (32, 20));
                assert_eq!(rgb_bytes.len(), 32 * 20 * 3);
                assert_eq!(&rgb_bytes[0..3], &[128, 0, 0]);
            }
            other => panic!("unexpected response: {other:?}"),
        }

        let state = send_req(&mut client, &IpcRequest::GetState).await;
        assert!(matches!(state, IpcResponse::State(_)));

        // Disconnect & shut down cleanly
        drop(client);
        sup.request_shutdown();
        let _ = server_task.await;
        let _ = render_join.join();
        if let Some(p) = tmp_cfg.parent() {
            let _ = std::fs::remove_dir_all(p);
        }
        let _ = PathBuf::from(&pipe);
    }
}
