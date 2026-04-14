//! Integration test for the `/ws/quotes` WebSocket endpoint.
//!
//! Spins up the axum router on an ephemeral TCP port, connects
//! via `tokio-tungstenite`, sends a `ClientMsg`, and asserts the
//! streamed frames plus the `done` sentinel.

use std::time::Duration;

use futures_util::{Sink, SinkExt, Stream, StreamExt};
use serde_json::Value;
use swaproute_api::{AppContext, router};
use tokio::net::TcpListener;
use tokio_tungstenite::tungstenite::Error as WsError;
use tokio_tungstenite::tungstenite::protocol::Message;

async fn spawn_server() -> String {
    let ctx: &'static AppContext = Box::leak(Box::new(AppContext::from_mock()));
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind ephemeral port");
    let addr = listener.local_addr().expect("local_addr").to_string();
    tokio::spawn(async move {
        let _ = axum::serve(listener, router(ctx)).await;
    });
    addr
}

fn client_request() -> String {
    serde_json::json!({
        "token_in": "0x0500000000000000000000000000000000000000",
        "token_out": "0x0300000000000000000000000000000000000000",
        "amount_in": "100000000",
        "max_hops": 4,
        "max_ticks": 3,
        "tick_ms": 100
    })
    .to_string()
}

#[tokio::test]
async fn ws_streams_requested_frames_then_done() {
    let addr = spawn_server().await;
    let url = format!("ws://{addr}/ws/quotes");
    let (ws_stream, _response) = tokio_tungstenite::connect_async(&url)
        .await
        .expect("ws connect");
    let (tx, rx) = ws_stream.split();
    let tx = send_text(tx, client_request()).await;
    let collected = collect_server_msgs(rx, 3).await;
    drop(tx);

    let frames: Vec<&Value> = collected
        .iter()
        .filter(|m| m["type"] == "frame")
        .collect();
    assert_eq!(frames.len(), 3, "expected 3 frame msgs, got {collected:?}");

    let indices: Vec<u64> = frames
        .iter()
        .map(|f| f["index"].as_u64().expect("frame index"))
        .collect();
    assert_eq!(indices, vec![0, 1, 2]);

    let has_done = collected.iter().any(|m| m["type"] == "done");
    assert!(has_done, "expected a done msg, got {collected:?}");

    let first_amount = frames[0]["quote"]["swap"]["amount_out"]
        .as_str()
        .expect("amount_out");
    assert!(
        !first_amount.is_empty(),
        "amount_out should be non-empty, got {first_amount}",
    );
}

#[tokio::test]
async fn ws_rejects_bad_hex_with_error_msg() {
    let addr = spawn_server().await;
    let url = format!("ws://{addr}/ws/quotes");
    let (ws_stream, _) = tokio_tungstenite::connect_async(&url)
        .await
        .expect("ws connect");
    let (tx, rx) = ws_stream.split();
    let bad = serde_json::json!({
        "token_in": "not-hex",
        "token_out": "0x0300000000000000000000000000000000000000",
        "amount_in": "100",
        "max_hops": 3
    })
    .to_string();
    let tx = send_text(tx, bad).await;
    let collected = collect_server_msgs(rx, 0).await;
    drop(tx);

    let errors: Vec<&Value> = collected
        .iter()
        .filter(|m| m["type"] == "error")
        .collect();
    assert_eq!(errors.len(), 1, "expected 1 error msg, got {collected:?}");
    let message = errors[0]["message"].as_str().expect("error message");
    assert!(
        message.contains("token_in"),
        "error should mention token_in, got {message}",
    );
}

/// Sends one text frame and returns the sink for chained ownership use.
/// The `mut` parameter is forced by the `futures::Sink::send` signature
/// and is confined to this helper; callers bind the returned sink
/// immutably.
async fn send_text<S>(mut sink: S, text: String) -> S
where
    S: Sink<Message, Error = WsError> + Unpin,
{
    sink.send(Message::Text(text))
        .await
        .expect("send ws frame");
    sink
}

/// Drains server messages into a `Vec<Value>`, bounded by both a
/// deadline and a cap of `cap + 1` successfully parsed JSON payloads
/// (the `+1` accounts for the trailing `done` frame after `cap` frames).
///
/// Expressed as a `take_until` / `filter_map` / `take` / `collect`
/// pipeline instead of a `loop`, so the accumulation is a fold with
/// no mutable state visible to the caller.
async fn collect_server_msgs<S>(rx: S, cap: usize) -> Vec<Value>
where
    S: Stream<Item = Result<Message, WsError>> + Unpin,
{
    let deadline = Box::pin(tokio::time::sleep(Duration::from_secs(2)));
    rx.take_until(deadline)
        .filter_map(|item| async move {
            match item {
                Ok(Message::Text(text)) => serde_json::from_str::<Value>(text.as_ref()).ok(),
                Ok(Message::Binary(_)
                | Message::Ping(_)
                | Message::Pong(_)
                | Message::Close(_)
                | Message::Frame(_))
                | Err(_) => None,
            }
        })
        .take(cap + 1)
        .collect::<Vec<_>>()
        .await
}
