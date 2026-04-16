use serde::{Deserialize, Serialize};
use serde_json::Value;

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
}
