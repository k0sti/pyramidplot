use axum::{
    extract::{Path as AxPath, Query, State},
    http::StatusCode,
    response::Json,
    routing::{get, post},
    Router,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::Arc;

#[cfg(test)]
use crate::fips::Response;
use crate::fips::{fips_query, Request};

#[derive(Clone)]
pub struct AppState {
    pub socket: Arc<PathBuf>,
}

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/stats", get(stats_handler))
        .route("/history", get(history_handler))
        .route("/show/:cmd", post(show_handler))
        .with_state(state)
}

async fn call_fips(state: &AppState, req: Request) -> Result<Value, (StatusCode, String)> {
    let resp = fips_query(state.socket.as_ref(), req)
        .await
        .map_err(|e| (StatusCode::BAD_GATEWAY, e.to_string()))?;
    if resp.is_ok() {
        Ok(resp.data.unwrap_or(Value::Null))
    } else {
        Err((StatusCode::BAD_GATEWAY, resp.message.unwrap_or_default()))
    }
}

async fn stats_handler(State(state): State<AppState>) -> Result<Json<Value>, (StatusCode, String)> {
    let req = Request {
        command: "show_status".into(),
        params: None,
    };
    let data = call_fips(&state, req).await?;
    let flat = json!({
        "peer_count": data["peer_count"],
        "session_count": data["session_count"],
        "link_count": data["link_count"],
        "transport_count": data["transport_count"],
        "connection_count": data["connection_count"],
        "estimated_mesh_size": data["estimated_mesh_size"],
        "uptime_secs": data["uptime_secs"],
    });
    Ok(Json(flat))
}

#[derive(Debug, Deserialize)]
pub struct HistoryQuery {
    pub metric: String,
    #[serde(default = "default_window")]
    pub window: String,
    #[serde(default = "default_granularity")]
    pub granularity: String,
}

fn default_window() -> String {
    "1h".into()
}
fn default_granularity() -> String {
    "1s".into()
}

async fn history_handler(
    State(state): State<AppState>,
    Query(q): Query<HistoryQuery>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let req = Request {
        command: "show_stats_history".into(),
        params: Some(json!({
            "metric": q.metric,
            "window": q.window,
            "granularity": q.granularity,
        })),
    };
    let data = call_fips(&state, req).await?;
    Ok(Json(data))
}

async fn show_handler(
    State(state): State<AppState>,
    AxPath(cmd): AxPath<String>,
    body: Option<Json<Value>>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let params = body.map(|Json(v)| v);
    let req = Request {
        command: cmd,
        params,
    };
    let data = call_fips(&state, req).await?;
    Ok(Json(data))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::{to_bytes, Body};
    use axum::http::Request as HttpRequest;
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    use tokio::net::UnixListener;
    use tower::ServiceExt;

    async fn spawn_mock(reply: Value) -> Arc<PathBuf> {
        let dir = std::env::temp_dir().join(format!("fbh-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join(format!(
            "{}.sock",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path).unwrap();
        let reply = serde_json::to_string(&Response {
            status: "ok".into(),
            data: Some(reply),
            message: None,
        })
        .unwrap();
        tokio::spawn(async move {
            loop {
                let Ok((stream, _)) = listener.accept().await else {
                    break;
                };
                let reply = reply.clone();
                tokio::spawn(async move {
                    let (r, mut w) = tokio::io::split(stream);
                    let mut br = BufReader::new(r);
                    let mut line = String::new();
                    let _ = br.read_line(&mut line).await;
                    let _ = w.write_all(reply.as_bytes()).await;
                    let _ = w.write_all(b"\n").await;
                    let _ = w.shutdown().await;
                });
            }
        });
        Arc::new(path)
    }

    #[tokio::test]
    async fn stats_endpoint_flattens_show_status() {
        let socket = spawn_mock(json!({
            "peer_count": 3,
            "estimated_mesh_size": 12,
            "session_count": 1,
            "link_count": 2,
            "transport_count": 1,
            "connection_count": 4,
            "uptime_secs": 99,
        }))
        .await;
        let app = router(AppState { socket });
        let resp = app
            .oneshot(
                HttpRequest::builder()
                    .uri("/stats")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let bytes = to_bytes(resp.into_body(), 64 * 1024).await.unwrap();
        let v: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(v["peer_count"], 3);
        assert_eq!(v["estimated_mesh_size"], 12);
    }

    #[tokio::test]
    async fn history_endpoint_returns_data_field() {
        let socket = spawn_mock(json!({
            "metric": "mesh_size",
            "unit": "nodes",
            "granularity_seconds": 1,
            "values": [1.0, 2.0, 3.0],
        }))
        .await;
        let app = router(AppState { socket });
        let resp = app
            .oneshot(
                HttpRequest::builder()
                    .uri("/history?metric=mesh_size&window=1h&granularity=1s")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let bytes = to_bytes(resp.into_body(), 64 * 1024).await.unwrap();
        let v: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(v["values"][2], 3.0);
    }

    #[tokio::test]
    async fn show_endpoint_proxies_arbitrary_command() {
        let socket = spawn_mock(json!({"hello": "world"})).await;
        let app = router(AppState { socket });
        let resp = app
            .oneshot(
                HttpRequest::builder()
                    .method("POST")
                    .uri("/show/anything")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let bytes = to_bytes(resp.into_body(), 64 * 1024).await.unwrap();
        let v: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(v["hello"], "world");
    }
}
