//! Integration tests for API endpoints.
//!
//! Uses `tower::ServiceExt::oneshot` to drive the axum router
//! directly, without binding a TCP socket.

use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::Value;
use swaproute_api::{router, AppContext, AppState};
use tower::ServiceExt;

fn make_state() -> AppState {
    let ctx = AppContext::from_mock();
    Box::leak(Box::new(ctx))
}

async fn send(state: AppState, request: Request<Body>) -> (StatusCode, Value) {
    let response = router(state).oneshot(request).await.expect("router oneshot");
    let status = response.status();
    let bytes = response.into_body().collect().await.expect("collect body").to_bytes();
    let body: Value = serde_json::from_slice(&bytes).expect("json body");
    (status, body)
}

#[tokio::test]
async fn health_returns_ok() {
    let state = make_state();
    let (status, body) = send(
        state,
        Request::builder()
            .method(Method::GET)
            .uri("/health")
            .body(Body::empty())
            .expect("build request"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["status"], "ok");
}

#[tokio::test]
async fn tokens_returns_five_entries() {
    let state = make_state();
    let (status, body) = send(
        state,
        Request::builder()
            .method(Method::GET)
            .uri("/tokens")
            .body(Body::empty())
            .expect("build request"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let arr = body.as_array().expect("tokens is array");
    assert_eq!(arr.len(), 5);
    assert!(arr.iter().any(|t| t["label"] == "WETH"));
    assert!(arr.iter().any(|t| t["label"] == "USDC"));
    assert!(arr.iter().any(|t| t["label"] == "DAI"));
    assert!(arr.iter().any(|t| t["label"] == "WBTC"));
    assert!(arr.iter().any(|t| t["label"] == "LINK"));
}

#[tokio::test]
async fn pools_returns_seven_entries() {
    let state = make_state();
    let (status, body) = send(
        state,
        Request::builder()
            .method(Method::GET)
            .uri("/pools")
            .body(Body::empty())
            .expect("build request"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body.as_array().expect("pools is array").len(), 7);
}

#[tokio::test]
async fn quote_happy_path_link_to_dai() {
    let state = make_state();
    let payload = serde_json::json!({
        "token_in": "0x0500000000000000000000000000000000000000",
        "token_out": "0x0300000000000000000000000000000000000000",
        "amount_in": "100000000",
        "max_hops": 4
    });
    let (status, body) = send(
        state,
        Request::builder()
            .method(Method::POST)
            .uri("/quote")
            .header("content-type", "application/json")
            .body(Body::from(serde_json::to_vec(&payload).expect("json")))
            .expect("build request"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(body["swap"]["amount_out"].as_str().is_some());
    assert!(body["route"]["kind"].as_str().is_some());
    assert_eq!(body["status"], "fresh");
}

#[tokio::test]
async fn quote_bad_hex_returns_400() {
    let state = make_state();
    let payload = serde_json::json!({
        "token_in": "not-hex",
        "token_out": "0x0300000000000000000000000000000000000000",
        "amount_in": "100",
        "max_hops": 3
    });
    let (status, body) = send(
        state,
        Request::builder()
            .method(Method::POST)
            .uri("/quote")
            .header("content-type", "application/json")
            .body(Body::from(serde_json::to_vec(&payload).expect("json")))
            .expect("build request"),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"], "bad_request");
}

#[tokio::test]
async fn quote_unknown_pair_returns_404() {
    let state = make_state();
    let payload = serde_json::json!({
        "token_in": "0xff00000000000000000000000000000000000000",
        "token_out": "0x0300000000000000000000000000000000000000",
        "amount_in": "100",
        "max_hops": 3
    });
    let (status, body) = send(
        state,
        Request::builder()
            .method(Method::POST)
            .uri("/quote")
            .header("content-type", "application/json")
            .body(Body::from(serde_json::to_vec(&payload).expect("json")))
            .expect("build request"),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["error"], "no_route_found");
}

#[tokio::test]
async fn quote_zero_amount_returns_422() {
    let state = make_state();
    let payload = serde_json::json!({
        "token_in": "0x0500000000000000000000000000000000000000",
        "token_out": "0x0300000000000000000000000000000000000000",
        "amount_in": "0",
        "max_hops": 3
    });
    let (status, body) = send(
        state,
        Request::builder()
            .method(Method::POST)
            .uri("/quote")
            .header("content-type", "application/json")
            .body(Body::from(serde_json::to_vec(&payload).expect("json")))
            .expect("build request"),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(body["error"], "domain_error");
}
