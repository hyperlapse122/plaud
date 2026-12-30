use std::{collections::VecDeque, convert::Infallible, sync::Arc, time::Duration};

use axum::{
    body::to_bytes,
    extract::{FromRequestParts, Request, State as ExtractState, WebSocketUpgrade},
    http::{header, HeaderMap, Method, StatusCode},
    response::{
        sse::{Event, KeepAlive},
        IntoResponse, Response, Sse,
    },
};
use futures_util::{stream, StreamExt};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;
use url::form_urlencoded;

use crate::{gatt, stopped, wire::MAX_MESSAGE_BYTES, State};

const MAX_BODY_BYTES: usize = 64 * 1024;
const STREAM_KEEPALIVE: Duration = Duration::from_secs(15);

struct HttpError(StatusCode, String);

impl HttpError {
    fn bad_request(message: impl Into<String>) -> Self {
        Self(StatusCode::BAD_REQUEST, message.into())
    }

    fn not_found() -> Self {
        Self(StatusCode::NOT_FOUND, "no such endpoint".into())
    }
}

impl IntoResponse for HttpError {
    fn into_response(self) -> Response {
        json_response(self.0, json!({"error": self.1}))
    }
}

fn json_response(status: StatusCode, value: Value) -> Response {
    (
        status,
        [
            (header::CONTENT_TYPE, "application/json"),
            (header::CACHE_CONTROL, "no-store"),
        ],
        format!("{value}\n"),
    )
        .into_response()
}

type Query<'a> = Vec<(std::borrow::Cow<'a, str>, std::borrow::Cow<'a, str>)>;

fn authorized(headers: &HeaderMap, query: &Query<'_>, expected: &[u8; 32]) -> bool {
    let tokens = query
        .iter()
        .filter(|(key, _)| key == "token")
        .map(|(_, token)| token.as_ref());
    let bearer = headers.get_all(header::AUTHORIZATION).iter().map(|value| {
        value
            .to_str()
            .ok()
            .and_then(|value| value.split_once(' '))
            .filter(|(scheme, _)| scheme.eq_ignore_ascii_case("bearer"))
            .map_or("", |(_, token)| token)
    });
    let mut any = false;
    let mut matched = true;
    for token in tokens.chain(bearer) {
        any = true;
        matched &= bool::from(Sha256::digest(token.as_bytes()).as_slice().ct_eq(expected));
    }
    any && matched
}

pub(crate) async fn route(
    ExtractState(state): ExtractState<Arc<State>>,
    request: Request,
) -> Response {
    handle(state, request)
        .await
        .unwrap_or_else(IntoResponse::into_response)
}

async fn handle(state: Arc<State>, request: Request) -> Result<Response, HttpError> {
    let (mut parts, body) = request.into_parts();
    let query: Query<'_> =
        form_urlencoded::parse(parts.uri.query().unwrap_or("").as_bytes()).collect();
    if !authorized(&parts.headers, &query, &state.token_digest) {
        return Err(HttpError(
            StatusCode::UNAUTHORIZED,
            "the token is missing or wrong".into(),
        ));
    }

    if parts.headers.contains_key(header::UPGRADE) {
        if parts.uri.path() != "/gatt" {
            return Err(HttpError::not_found());
        }
        let upgrade = match WebSocketUpgrade::from_request_parts(&mut parts, &state).await {
            Ok(upgrade) => upgrade,
            Err(error) => return Ok(error.into_response()),
        };
        let active = state.sockets.token();
        return Ok(upgrade
            .max_message_size(MAX_MESSAGE_BYTES)
            .max_frame_size(MAX_MESSAGE_BYTES)
            .on_upgrade(move |socket| async move {
                // Register upgrades so synchronous close also waits for their close frames.
                let _active = active;
                gatt::serve(socket, state).await;
            }));
    }

    if !state.device.lock().unwrap().backend.has_controls() {
        return Err(HttpError::not_found());
    }
    let response = match (parts.method, parts.uri.path()) {
        (Method::GET, "/api/status") => json_response(StatusCode::OK, state.status()),
        (Method::GET, "/api/screen") => {
            let picture = state.device.lock().unwrap().backend.screen();
            let picture = picture.ok_or_else(HttpError::not_found)?;
            let headers = [
                (header::CONTENT_TYPE, "image/bmp"),
                (header::CACHE_CONTROL, "no-store"),
            ];
            (headers, picture).into_response()
        }
        (Method::GET, "/api/events") => {
            let cursor = since(&query, None)?;
            json_response(StatusCode::OK, json!({"events": state.events(cursor)}))
        }
        (Method::GET, "/api/stream") => {
            let cursor = since(&query, parts.headers.get("last-event-id"))?;
            stream_events(state, cursor)
        }
        (Method::POST, "/api/command") => {
            let bytes = to_bytes(body, MAX_BODY_BYTES).await.map_err(|_| {
                HttpError(
                    StatusCode::PAYLOAD_TOO_LARGE,
                    "the body is too large".into(),
                )
            })?;
            let command: Value = serde_json::from_slice(&bytes)
                .map_err(|_| HttpError::bad_request("the body is not JSON"))?;
            let method = command
                .get("method")
                .ok_or_else(|| HttpError::bad_request("the body needs a method"))?
                .as_str()
                .ok_or_else(|| HttpError::bad_request("method must be a string"))?;
            let params = command.get("params").cloned().unwrap_or_else(|| json!({}));
            let value = state
                .update(|device| {
                    let result = device.backend.execute(method, params)?;
                    Ok::<_, String>(json!({"result": result, "status": device.backend.status()}))
                })
                .map_err(HttpError::bad_request)?;
            json_response(StatusCode::OK, value)
        }
        _ => return Err(HttpError::not_found()),
    };
    Ok(response)
}

fn since(
    query: &Query<'_>,
    last_event: Option<&axum::http::HeaderValue>,
) -> Result<u64, HttpError> {
    let cursor = match last_event {
        Some(last_event) => Some(last_event.to_str().unwrap_or("")),
        None => query
            .iter()
            .find(|(name, _)| name == "since")
            .map(|(_, value)| value.as_ref()),
    };
    let Some(cursor) = cursor else {
        return Ok(0);
    };
    if !(1..=15).contains(&cursor.len()) || !cursor.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(HttpError::bad_request("since must be an integer from 0"));
    }
    Ok(cursor.parse().expect("15 digits fit in u64"))
}

fn stream_events(state: Arc<State>, since: u64) -> Response {
    let events = state.events.subscribe();
    let since = since.min(*events.borrow());
    let stop = state.stop.subscribe();
    let backlog = VecDeque::<Value>::new();
    let live = stream::unfold(
        (state, events, stop, since, backlog),
        |(state, mut events, stop, mut cursor, mut backlog)| async move {
            loop {
                if *stop.borrow() {
                    return None;
                }
                if let Some(event) = backlog.pop_front() {
                    cursor = event["seq"].as_u64().expect("model events are sequenced");
                    let message = Event::default()
                        .id(cursor.to_string())
                        .data(event.to_string());
                    return Some((Ok(message), (state, events, stop, cursor, backlog)));
                }
                // Mark the revision before reading the log so a concurrent append wakes this stream.
                events.borrow_and_update();
                backlog.extend(state.events(cursor));
                if backlog.is_empty() {
                    tokio::select! {
                        _ = stopped(stop.clone()) => return None,
                        result = events.changed() => if result.is_err() { return None; },
                    }
                }
            }
        },
    );
    let open = stream::once(async { Ok::<_, Infallible>(Event::default().comment("open")) });
    Sse::new(open.chain(live))
        .keep_alive(KeepAlive::new().interval(STREAM_KEEPALIVE).text(""))
        .into_response()
}
