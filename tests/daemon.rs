use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use quackctl::config::DaemonConfig;
use quackctl::daemon::{router, state_from_config};
use quackctl::{Keyboard, MockTransport};
use tower::ServiceExt;

fn mock_state(token: Option<&str>) -> quackctl::daemon::AppState {
    let kb = Keyboard::new(Box::new(MockTransport::new()) as Box<dyn quackctl::HidTransport>);
    let cfg = DaemonConfig {
        bind: "127.0.0.1:0".into(),
        token: token.map(str::to_string),
    };
    state_from_config(kb, &cfg)
}

async fn body_text(response: axum::response::Response) -> String {
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    String::from_utf8(bytes.to_vec()).unwrap()
}

#[tokio::test]
async fn health_does_not_require_auth() {
    let app = router(mock_state(Some("secret")));
    let response = app
        .oneshot(
            Request::builder()
                .uri("/health")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let text = body_text(response).await;
    assert!(text.contains("ok"));
}

#[tokio::test]
async fn status_and_lighting_toggle_with_mock() {
    let app = router(mock_state(None));
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/status")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let text = body_text(response).await;
    assert!(text.contains("\"connected\":true"));
    assert!(text.contains("\"lighting_on\":true"));
    assert!(text.contains("\"decorative1\""));
    assert!(text.contains("\"main\""));

    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/lighting/off")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NO_CONTENT);

    let response = app
        .oneshot(
            Request::builder()
                .uri("/status")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let text = body_text(response).await;
    assert!(text.contains("\"lighting_on\":false"));
    assert!(text.contains("\"open\":false"));
}

#[tokio::test]
async fn lighting_off_defaults_to_all_areas_and_can_target_one() {
    let app = router(mock_state(None));
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/lighting/off")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NO_CONTENT);

    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/status")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let text = body_text(response).await;
    assert!(text.contains("\"name\":\"main\""), "{text}");
    assert!(text.contains("\"name\":\"decorative1\""), "{text}");
    assert_eq!(text.matches("\"open\":false").count(), 2, "{text}");

    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/lighting/on?area=decorative1")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NO_CONTENT);

    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/status?area=decorative1")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let text = body_text(response).await;
    assert!(text.contains("\"name\":\"decorative1\""), "{text}");
    assert!(!text.contains("\"name\":\"main\""), "{text}");
    assert!(text.contains("\"open\":true"), "{text}");

    let response = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/lighting/brightness")
                .header("content-type", "application/json")
                .body(Body::from(r#"{"brightness":22,"area":"main"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn bearer_token_is_enforced() {
    let app = router(mock_state(Some("secret")));
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/lighting/on")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);

    let response = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/lighting/brightness")
                .header("authorization", "Bearer secret")
                .header("content-type", "application/json")
                .body(Body::from(r#"{"brightness":25}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn lighting_mode_and_color_endpoints() {
    let app = router(mock_state(None));
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/lighting/mode")
                .header("content-type", "application/json")
                .body(Body::from(r#"{"mode":"rainbow"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NO_CONTENT);

    let response = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/lighting/color")
                .header("content-type", "application/json")
                .body(Body::from(r##"{"color":"#112233"}"##))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
}
