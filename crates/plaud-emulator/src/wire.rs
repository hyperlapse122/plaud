use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde_json::{json, Value};

pub const MAX_MESSAGE_BYTES: usize = 64 * 1024;
pub const MIN_MTU: usize = 23;
pub const MAX_MTU: usize = 517;
pub const ATT_HEADER_SIZE: usize = 3;
pub const DEVICE_ID: &str = "emulated-note-pro";
pub const SERVICE: &str = "00001910-0000-1000-8000-00805f9b34fb";
pub const NOTIFY: &str = "00002bb0-0000-1000-8000-00805f9b34fb";
pub const WRITE: &str = "00002bb1-0000-1000-8000-00805f9b34fb";

pub enum Request<'a> {
    Scan(bool),
    Connect(&'a str),
    Disconnect(&'a str),
    Mtu(&'a str, usize),
    Subscribe(&'a str, Characteristic<'a>, bool),
    Write(&'a str, Characteristic<'a>, Vec<u8>),
}

pub struct Characteristic<'a> {
    pub service: &'a str,
    pub uuid: &'a str,
}

pub struct WireError {
    pub code: &'static str,
    pub message: String,
}

impl WireError {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }

    pub fn bad_message(message: impl Into<String>) -> Self {
        Self::new("bad_message", message)
    }

    pub fn response(self, request_id: Option<u64>) -> Value {
        json!({
            "type": "error",
            "requestId": request_id,
            "code": self.code,
            "message": self.message
        })
    }
}

fn integer(value: &Value, range: std::ops::RangeInclusive<u64>) -> Option<u64> {
    let number = value.as_f64()?;
    // Match JSON numbers treated as integers by the original WebSocket client.
    let integer = number as u64;
    (number == integer as f64 && range.contains(&integer)).then_some(integer)
}

pub fn request_id(message: &Value) -> Option<u64> {
    integer(&message["requestId"], 0..=9_007_199_254_740_991)
}

pub fn parse(message: &Value) -> Result<(u64, &str, Request<'_>), WireError> {
    if !message.is_object() {
        return Err(WireError::bad_message("the message is not an object"));
    }
    let id = request_id(message)
        .ok_or_else(|| WireError::bad_message("requestId must be an integer from 0"))?;
    let text = |field: &str| {
        message[field]
            .as_str()
            .ok_or_else(|| WireError::bad_message(format!("{field} must be a string")))
    };
    let characteristic = || {
        Ok(Characteristic {
            service: text("service")?,
            uuid: text("characteristic")?,
        })
    };
    let command = text("type")?;
    let request = match command {
        "scan_start" => Request::Scan(true),
        "scan_stop" => Request::Scan(false),
        "connect" => Request::Connect(text("deviceId")?),
        "disconnect" => Request::Disconnect(text("connectionId")?),
        "request_mtu" => Request::Mtu(
            text("connectionId")?,
            integer(&message["mtu"], MIN_MTU as u64..=MAX_MTU as u64)
                .ok_or_else(|| WireError::bad_message("mtu must be an integer from 23 to 517"))?
                as usize,
        ),
        "subscribe" => Request::Subscribe(
            text("connectionId")?,
            characteristic()?,
            message["enable"]
                .as_bool()
                .ok_or_else(|| WireError::bad_message("enable must be a boolean"))?,
        ),
        "write" => Request::Write(
            text("connectionId")?,
            characteristic()?,
            STANDARD
                .decode(text("data")?)
                .map_err(|_| WireError::bad_message("data must be canonical base64"))?,
        ),
        _ => return Err(WireError::bad_message("the message has an unknown type")),
    };
    Ok((id, command, request))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_canonical_base64_and_rejects_alternate_encodings() {
        let write = |data| {
            json!({
                "type": "write",
                "requestId": 7,
                "connectionId": "test",
                "service": SERVICE,
                "characteristic": WRITE,
                "data": data
            })
        };
        assert!(
            matches!(parse(&write("YQ==")), Ok((7, "write", Request::Write(_, _, bytes))) if bytes == b"a")
        );
        assert!(
            matches!(parse(&write("")), Ok((7, "write", Request::Write(_, _, bytes))) if bytes.is_empty())
        );
        for data in ["YQ", "YR==", "YQ==\n", "YQ__", "A"] {
            assert!(
                matches!(parse(&write(data)), Err(error) if error.message == "data must be canonical base64")
            );
        }
    }

    #[test]
    fn preserves_only_safe_request_ids_in_error_responses() {
        for value in [
            json!(null),
            json!("5"),
            json!(-1),
            json!(1.5),
            json!(9_007_199_254_740_992_u64),
        ] {
            let message = json!({"type":"scan_start", "requestId":value});
            assert_eq!(request_id(&message), None);
            assert!(parse(&message).is_err());
        }
        let largest = json!({"type":"unknown","requestId":9_007_199_254_740_991_u64});
        assert_eq!(request_id(&largest), Some(9_007_199_254_740_991));
        assert!(parse(&largest).is_err());
        assert!(matches!(
            parse(&json!({"type":"scan_stop","requestId":1.0})),
            Ok((1, "scan_stop", Request::Scan(false)))
        ));
    }
}
