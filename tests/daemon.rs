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

#[tokio::test]
async fn validate_before_writing_and_respect_explicit_off() {
    let app = router(mock_state(None));
    for (body, expected) in [
        (
            r#"{"on":false,"brightness":20,"mode":"static","color":"10,0,0"}"#,
            StatusCode::NO_CONTENT,
        ),
        (
            r#"{"brightness":42,"mode":"unknown"}"#,
            StatusCode::BAD_REQUEST,
        ),
        (
            r#"{"brightness":42,"color":"1é234"}"#,
            StatusCode::BAD_REQUEST,
        ),
    ] {
        let response = app
            .clone()
            .oneshot(
                Request::post("/lighting")
                    .header("content-type", "application/json")
                    .body(Body::from(body))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), expected);
        let status = app
            .clone()
            .oneshot(Request::get("/status").body(Body::empty()).unwrap())
            .await
            .unwrap();
        let json: serde_json::Value = serde_json::from_str(&body_text(status).await).unwrap();
        for area in json["areas"].as_array().unwrap() {
            assert_eq!(area["lighting"]["open"], false);
            assert_eq!(area["lighting"]["luminance"], 20);
        }
    }
}

#[tokio::test]
async fn reconnects_after_hid_failure_without_replaying_writes() {
    use quackctl::{protocol::Packet, Error, HidTransport, Result};
    use std::sync::atomic::{AtomicUsize, Ordering};
    struct Lost;
    impl HidTransport for Lost {
        fn write_report(&mut self, _: &Packet) -> Result<()> {
            Err(Error::Hid("unplugged".into()))
        }
        fn read_report(&mut self, _: std::time::Duration) -> Result<Option<Packet>> {
            unreachable!()
        }
    }
    let runtime = std::thread::current().id();
    let calls = AtomicUsize::new(0);
    let state = quackctl::daemon::reconnecting_state(&DaemonConfig::default(), move || {
        assert_ne!(runtime, std::thread::current().id());
        match calls.fetch_add(1, Ordering::SeqCst) {
            0 => Err(Error::DeviceNotFound),
            1 => Ok(Keyboard::new(Box::new(Lost))),
            2 => quackctl::open_keyboard(true),
            _ => panic!("healthy connection should be reused"),
        }
    });
    let app = router(state);
    for expected in [502, 502, 204, 204] {
        let response = app
            .clone()
            .oneshot(Request::post("/lighting/off").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status().as_u16(), expected);
    }
}
