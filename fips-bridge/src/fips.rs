use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::Path;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;
use tokio::time::{timeout, Duration};

/// A control request to the FIPS daemon.
/// Mirrors `fips/src/control/protocol.rs`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Request {
    pub command: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub params: Option<Value>,
}

/// A control response from the FIPS daemon.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Response {
    pub status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

impl Response {
    pub fn is_ok(&self) -> bool {
        self.status == "ok"
    }
}

const QUERY_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug, thiserror::Error)]
pub enum FipsError {
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("json: {0}")]
    Json(#[from] serde_json::Error),
    #[error("timeout")]
    Timeout,
}

pub async fn fips_query(socket: &Path, req: Request) -> Result<Response, FipsError> {
    let work = async {
        let stream = UnixStream::connect(socket).await?;
        let (r, mut w) = tokio::io::split(stream);
        let mut line = serde_json::to_string(&req)?;
        line.push('\n');
        w.write_all(line.as_bytes()).await?;
        w.shutdown().await.ok();

        let mut reader = BufReader::new(r);
        let mut buf = String::new();
        reader.read_line(&mut buf).await?;
        let resp: Response = serde_json::from_str(buf.trim())?;
        Ok::<Response, FipsError>(resp)
    };

    match timeout(QUERY_TIMEOUT, work).await {
        Ok(r) => r,
        Err(_) => Err(FipsError::Timeout),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn request_serializes_without_params_field_when_none() {
        let r = Request {
            command: "show_status".into(),
            params: None,
        };
        let s = serde_json::to_string(&r).unwrap();
        assert_eq!(s, r#"{"command":"show_status"}"#);
    }

    #[test]
    fn request_serializes_with_params_when_present() {
        let r = Request {
            command: "show_stats_history".into(),
            params: Some(json!({"metric": "mesh_size", "window": "1h"})),
        };
        let s = serde_json::to_string(&r).unwrap();
        assert!(s.contains(r#""command":"show_stats_history""#));
        assert!(s.contains(r#""metric":"mesh_size""#));
    }

    #[test]
    fn response_deserializes_ok_with_data() {
        let s = r#"{"status":"ok","data":{"peer_count":3}}"#;
        let r: Response = serde_json::from_str(s).unwrap();
        assert!(r.is_ok());
        assert_eq!(r.data.unwrap()["peer_count"], 3);
    }

    #[test]
    fn response_deserializes_error_with_message() {
        let s = r#"{"status":"error","message":"bad metric"}"#;
        let r: Response = serde_json::from_str(s).unwrap();
        assert!(!r.is_ok());
        assert_eq!(r.message.as_deref(), Some("bad metric"));
    }

    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    use tokio::net::UnixListener;

    async fn spawn_mock_fips(reply: Response) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("fips-bridge-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join(format!("{}.sock", rand_suffix()));
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path).expect("bind mock socket");
        let reply_json = serde_json::to_string(&reply).unwrap();
        tokio::spawn(async move {
            if let Ok((stream, _)) = listener.accept().await {
                let (r, mut w) = tokio::io::split(stream);
                let mut br = BufReader::new(r);
                let mut line = String::new();
                let _ = br.read_line(&mut line).await;
                let _ = w.write_all(reply_json.as_bytes()).await;
                let _ = w.write_all(b"\n").await;
                let _ = w.shutdown().await;
            }
        });
        path
    }

    fn rand_suffix() -> String {
        use std::time::{SystemTime, UNIX_EPOCH};
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
            .to_string()
    }

    #[tokio::test]
    async fn query_returns_decoded_response() {
        let reply = Response {
            status: "ok".into(),
            data: Some(serde_json::json!({"mesh_size": 7})),
            message: None,
        };
        let path = spawn_mock_fips(reply).await;
        let req = Request {
            command: "show_status".into(),
            params: None,
        };
        let resp = super::fips_query(&path, req).await.unwrap();
        assert!(resp.is_ok());
        assert_eq!(resp.data.unwrap()["mesh_size"], 7);
    }

    #[tokio::test]
    async fn query_propagates_error_response() {
        let reply = Response {
            status: "error".into(),
            data: None,
            message: Some("nope".into()),
        };
        let path = spawn_mock_fips(reply).await;
        let req = Request {
            command: "wat".into(),
            params: None,
        };
        let resp = super::fips_query(&path, req).await.unwrap();
        assert!(!resp.is_ok());
        assert_eq!(resp.message.as_deref(), Some("nope"));
    }
}
