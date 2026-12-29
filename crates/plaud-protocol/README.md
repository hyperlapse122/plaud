# Plaud Note Pro protocol

`plaud-protocol` implements the Note Pro v20 BLE protocol. Give each `Session` its own connected transport. The platform discovers the GATT service, requests the MTU where supported, and subscribes to `GATT_NOTIFY_UUID` before it opens the session. Pass each complete notification to `Transport::read` with its full characteristic UUID.

```rust
use plaud_protocol::{Credentials, Error, RecordingChunk, Session, SessionOptions, Transport};

fn download(
	transport: Box<dyn Transport>,
	credentials: &Credentials,
	local_timezone_minutes: i16,
) -> Result<Vec<RecordingChunk>, Error> {
	let options = SessionOptions { timezone_minutes: local_timezone_minutes };
	let mut session = Session::open_with_options(transport, credentials, options)?;
	let battery = session.get_battery()?;
	println!("Battery: {}%", battery.level);

	match session.list_recordings()?.first().copied() {
		Some(recording) => session.read_recording(recording, 0)?.collect(),
		None => Ok(Vec::new()),
	}
}
```

`Credentials::from_pem` reads the account's stored PEM keys and base64 signature. The credential fields also accept the decoded signature, SPKI public key DER, and PKCS#8 or PKCS#1 private key DER. Opening a session runs the existing device authorization exchange and synchronizes the device clock. `Session::open` uses a UTC offset of zero.

Use `start_transfer`, `next_recording_chunk`, and `stop_transfer` to step through a download across calls. The end offset is exclusive. A zero end offset follows a growing recording. Use `next_recording_chunk_cancellable` to check a cancellation flag during a read. `read_recording` manages the same transfer through an iterator and stops it when the iterator is dropped. `stream_recording` checks chunk continuity from offset zero for the live audio decoder.

Use `poll_event` to receive unsolicited frames and send protocol acknowledgments while idle. Commands and transfers also send acknowledgments as they read notifications. Call `close` when the platform is done. The session also disconnects when it is dropped.
