//! WebSocket streaming quote handler.
//!
//! The synchronous quote-production logic lives in [`crate::stream`]
//! as a pure `comp_cat_rs::effect::stream::Stream`.  This module is
//! the thin tokio adapter that upgrades the HTTP connection, reads
//! the client's `ClientMsg` request frame, runs the pure stream to
//! a `Vec<QuoteFrame>`, and paces emission via `tokio::time::sleep`.
//!
//! `Stream::run()` is called exactly at the sync/async boundary
//! before any `.await` on the socket, preserving the "delay run"
//! pattern used throughout the crate.
//!
//! # Mutability note
//!
//! axum's `WebSocket` implements `futures::Sink<Message>` and
//! `futures::Stream<Message>`, both of which require `&mut self`
//! on their operations.  There is no way to call `send` or `recv`
//! through an immutable binding, and interior-mutability wrappers
//! (`RefCell`, `Mutex`) either cannot cross `.await` points or
//! still require `mut` on the guard.  This module therefore uses
//! a `mut` parameter inside the small helpers that touch the
//! socket directly; callers bind the returned socket immutably
//! and the mutation cannot escape.

use std::time::Duration;

use axum::extract::State;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::response::Response;
use futures_util::{SinkExt, TryStreamExt};
use serde::{Deserialize, Serialize};

use crate::dto::{ParsedQuoteRequest, QuoteRequest, QuoteResponse, TokenIdDto};
use crate::routes::AppState;
use crate::stream::{QuoteFrame, quote_stream};

const MAX_TICKS: usize = 64;
const DEFAULT_TICKS: usize = 5;
const MIN_TICK_MS: u64 = 100;
const MAX_TICK_MS: u64 = 5_000;
const DEFAULT_TICK_MS: u64 = 500;
const SERIALIZE_FALLBACK: &str =
    r#"{"type":"error","message":"serialize_failed"}"#;

/// Initial frame the client must send after the upgrade completes.
#[derive(Debug, Deserialize)]
struct ClientMsg {
    token_in: TokenIdDto,
    token_out: TokenIdDto,
    amount_in: String,
    max_hops: u8,
    #[serde(default)]
    max_ticks: Option<usize>,
    #[serde(default)]
    tick_ms: Option<u64>,
}

/// Frames the server emits, externally tagged on `type`.
#[derive(Debug, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum ServerMsg {
    Frame { index: usize, quote: QuoteResponse },
    Error { message: String },
    Done,
}

/// Axum handler for `GET /ws/quotes`: upgrades the request to a
/// WebSocket and hands the resulting socket to [`handle_ws`].
pub async fn ws_quotes(
    ws: WebSocketUpgrade,
    State(ctx): State<AppState>,
) -> Response {
    ws.on_upgrade(move |socket| handle_ws(socket, ctx))
}

async fn handle_ws(socket: WebSocket, ctx: AppState) {
    ctx.metrics.record_ws_session();
    let (socket, first) = recv_text(socket).await;
    let parsed = first.and_then(|text| parse_text(&text));
    let _ = match parsed {
        Err(message) => send_error_close(socket, message).await,
        Ok((request, ticks, tick_dur)) =>
            run_session(socket, ctx, request, ticks, tick_dur).await,
    };
}

async fn run_session(
    socket: WebSocket,
    ctx: AppState,
    request: ParsedQuoteRequest,
    ticks: usize,
    tick_dur: Duration,
) -> Result<WebSocket, axum::Error> {
    match quote_stream(&ctx.pools, &request)
        .take(ticks)
        .collect()
        .run()
    {
        Err(err) => send_error_close(socket, format!("{err}")).await,
        Ok(frames) => emit_frames(socket, ctx, frames, tick_dur).await,
    }
}

async fn emit_frames(
    socket: WebSocket,
    ctx: AppState,
    frames: Vec<QuoteFrame>,
    tick_dur: Duration,
) -> Result<WebSocket, axum::Error> {
    let after_emit = futures_util::stream::iter(
        frames
            .into_iter()
            .map(Ok::<QuoteFrame, axum::Error>),
    )
    .try_fold(socket, |sock, (index, quote)| async move {
        let sock = send_frame(sock, index, quote).await?;
        ctx.metrics.record_ws_frame();
        tokio::time::sleep(tick_dur).await;
        Ok(sock)
    })
    .await?;
    send_done_and_close(after_emit).await
}

async fn recv_text(mut socket: WebSocket) -> (WebSocket, Result<String, String>) {
    let result = match socket.recv().await {
        Some(Ok(Message::Text(text))) => Ok(text.to_string()),
        Some(Ok(Message::Binary(_))) =>
            Err("binary frames not supported".to_owned()),
        Some(Ok(Message::Ping(_) | Message::Pong(_))) =>
            Err("unexpected ping/pong before request".to_owned()),
        Some(Ok(Message::Close(_))) | None =>
            Err("client closed before sending request".to_owned()),
        Some(Err(err)) => Err(format!("recv error: {err}")),
    };
    (socket, result)
}

async fn send_frame(
    mut socket: WebSocket,
    index: usize,
    quote: QuoteResponse,
) -> Result<WebSocket, axum::Error> {
    let msg = ServerMsg::Frame { index, quote };
    socket.send(Message::Text(to_json(&msg).into())).await?;
    Ok(socket)
}

async fn send_done_and_close(mut socket: WebSocket) -> Result<WebSocket, axum::Error> {
    socket
        .send(Message::Text(to_json(&ServerMsg::Done).into()))
        .await?;
    let _ = socket.close().await;
    Ok(socket)
}

async fn send_error_close(
    mut socket: WebSocket,
    message: String,
) -> Result<WebSocket, axum::Error> {
    socket
        .send(Message::Text(to_json(&ServerMsg::Error { message }).into()))
        .await?;
    let _ = socket.close().await;
    Ok(socket)
}

fn parse_text(text: &str) -> Result<(ParsedQuoteRequest, usize, Duration), String> {
    serde_json::from_str::<ClientMsg>(text)
        .map_err(|err| format!("bad client msg: {err}"))
        .and_then(build_session_params)
}

fn build_session_params(
    msg: ClientMsg,
) -> Result<(ParsedQuoteRequest, usize, Duration), String> {
    let ticks = msg.max_ticks.unwrap_or(DEFAULT_TICKS).clamp(1, MAX_TICKS);
    let tick_dur = Duration::from_millis(
        msg.tick_ms.unwrap_or(DEFAULT_TICK_MS).clamp(MIN_TICK_MS, MAX_TICK_MS),
    );
    let request = QuoteRequest {
        token_in: msg.token_in,
        token_out: msg.token_out,
        amount_in: msg.amount_in,
        max_hops: msg.max_hops,
    };
    ParsedQuoteRequest::try_from(request)
        .map(|parsed| (parsed, ticks, tick_dur))
        .map_err(|err| format!("{err}"))
}

fn to_json(msg: &ServerMsg) -> String {
    serde_json::to_string(msg).unwrap_or_else(|_| SERIALIZE_FALLBACK.to_owned())
}
