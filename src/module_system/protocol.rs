//! Versioned, game-neutral messages exchanged between Ferrum Core and module processes.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The protocol version implemented by this host.
pub const HOST_PROTOCOL: ProtocolVersion = ProtocolVersion { major: 1, minor: 0 };

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ProtocolVersion {
    pub major: u16,
    pub minor: u16,
}

impl ProtocolVersion {
    /// Minor versions are backward-compatible within the same major version.
    pub fn is_compatible_with(self, supported: ProtocolRange) -> bool {
        self.major == supported.major
            && self.min_minor <= supported.max_minor
            && supported.min_minor <= self.minor
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ProtocolRange {
    pub major: u16,
    pub min_minor: u16,
    pub max_minor: u16,
}

impl ProtocolRange {
    pub fn supports(self, version: ProtocolVersion) -> bool {
        self.major == version.major
            && (self.min_minor..=self.max_minor).contains(&version.minor)
    }

    pub fn validate(self) -> Result<(), &'static str> {
        if self.min_minor > self.max_minor {
            return Err("minimum protocol minor version exceeds maximum");
        }
        Ok(())
    }
}

/// First message sent by a module after the host starts its process.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct InitializeRequest {
    pub module_id: String,
    pub module_version: String,
    pub supported_protocols: Vec<ProtocolRange>,
    pub host_version: String,
}

/// Module's response to initialization and protocol negotiation.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct InitializeResponse {
    pub module_id: String,
    pub module_version: String,
    pub protocol: ProtocolVersion,
    #[serde(default)]
    pub capabilities: Vec<String>,
}

/// One newline-delimited request from the host to a module.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Request {
    pub protocol: ProtocolVersion,
    pub id: u64,
    pub method: String,
    #[serde(default)]
    pub params: Value,
}

/// Structured error returned for a failed request.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ProtocolError {
    pub code: String,
    pub message: String,
}

/// One newline-delimited response from a module.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Response {
    pub protocol: ProtocolVersion,
    pub id: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<ProtocolError>,
}

impl Response {
    pub fn validate(&self) -> Result<(), &'static str> {
        match (&self.result, &self.error) {
            (Some(_), None) | (None, Some(_)) => Ok(()),
            (None, None) => Err("response must contain either result or error"),
            (Some(_), Some(_)) => Err("response cannot contain both result and error"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn negotiates_compatible_minor_version() {
        let range = ProtocolRange { major: 1, min_minor: 0, max_minor: 2 };
        assert!(range.supports(ProtocolVersion { major: 1, minor: 0 }));
        assert!(range.supports(ProtocolVersion { major: 1, minor: 2 }));
        assert!(!range.supports(ProtocolVersion { major: 1, minor: 3 }));
        assert!(!range.supports(ProtocolVersion { major: 2, minor: 0 }));
    }

    #[test]
    fn rejects_invalid_protocol_ranges() {
        let range = ProtocolRange { major: 1, min_minor: 3, max_minor: 2 };
        assert!(range.validate().is_err());
    }

    #[test]
    fn response_requires_exactly_one_outcome() {
        let base = Response {
            protocol: HOST_PROTOCOL,
            id: 7,
            result: None,
            error: None,
        };
        assert!(base.validate().is_err());
        assert!(Response { result: Some(Value::Null), ..base.clone() }.validate().is_ok());
        assert!(Response {
            result: Some(Value::Null),
            error: Some(ProtocolError { code: "failed".into(), message: "no".into() }),
            ..base
        }.validate().is_err());
    }

    #[test]
    fn request_round_trips_as_json() {
        let request = Request {
            protocol: HOST_PROTOCOL,
            id: 42,
            method: "module.describe".into(),
            params: serde_json::json!({}),
        };
        let encoded = serde_json::to_string(&request).unwrap();
        let decoded: Request = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded, request);
    }
}
