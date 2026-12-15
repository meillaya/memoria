//! Newline-delimited JSON protocol between the CLI and the app.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::config::InsertionMethod;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct StartOverrides {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub method: Option<InsertionMethod>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum Request {
    Ping,
    Toggle,
    Start {
        #[serde(default)]
        overrides: StartOverrides,
    },
    Stop,
    Cancel,
    Status,
    History {
        #[serde(default)]
        query: Option<String>,
        #[serde(default)]
        limit: Option<u32>,
        #[serde(default)]
        offset: Option<u32>,
    },
    CopyLast,
    Settings {
        #[serde(default)]
        page: Option<String>,
    },
    Doctor,
    Reload,
    Shutdown,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Response {
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<i32>,
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub data: Value,
}

impl Response {
    pub fn ok(data: Value) -> Self {
        Self {
            ok: true,
            error: None,
            code: None,
            data,
        }
    }
    pub fn ok_empty() -> Self {
        Self {
            ok: true,
            error: None,
            code: None,
            data: Value::Null,
        }
    }
    pub fn error(message: impl Into<String>, code: i32) -> Self {
        Self {
            ok: false,
            error: Some(message.into()),
            code: Some(code),
            data: Value::Null,
        }
    }
}

/// Parse a request line; rejects unknown fields? No: serde ignores extras by
/// default for forward compatibility, but unknown commands fail.
pub fn parse_request(line: &str) -> Result<Request, String> {
    serde_json::from_str(line).map_err(|e| format!("invalid request: {e}"))
}

pub fn encode_request(req: &Request) -> String {
    serde_json::to_string(req).expect("request serializes") + "\n"
}

pub fn parse_response(line: &str) -> Result<Response, String> {
    serde_json::from_str(line).map_err(|e| format!("invalid response: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_requests() {
        for req in [
            Request::Ping,
            Request::Toggle,
            Request::Start {
                overrides: StartOverrides {
                    model: Some("m".into()),
                    language: None,
                    method: Some(InsertionMethod::Paste),
                },
            },
            Request::History {
                query: Some("foo".into()),
                limit: Some(10),
                offset: None,
            },
            Request::Settings {
                page: Some("models".into()),
            },
            Request::Shutdown,
        ] {
            let line = encode_request(&req);
            let parsed = parse_request(line.trim()).unwrap();
            assert_eq!(parsed, req);
        }
    }

    #[test]
    fn unknown_command_is_rejected() {
        assert!(parse_request(r#"{"cmd":"nope"}"#).is_err());
        assert!(parse_request("not json").is_err());
    }

    proptest::proptest! {
        #[test]
        fn arbitrary_request_text_never_panics(input in ".{0,300}") {
            let _ = parse_request(&input);
        }
    }

    #[test]
    fn responses_roundtrip() {
        let r = Response::error("no model", 3);
        let line = serde_json::to_string(&r).unwrap();
        assert_eq!(parse_response(&line).unwrap(), r);
        let ok = Response::ok(serde_json::json!({"state":"idle"}));
        assert_eq!(
            parse_response(&serde_json::to_string(&ok).unwrap()).unwrap(),
            ok
        );
    }
}
