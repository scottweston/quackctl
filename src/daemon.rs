use crate::config::{DaemonConfig, LightingConfig, LightingUpdate};
use crate::error::Result;
use crate::hid::HidTransport;
use crate::keyboard::Keyboard;
use crate::protocol::commands::{
    lighting_mode_name, parse_lighting_mode, LightingAreaStatus, LightingTarget, Rgb,
};
use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tokio::sync::Mutex;

type Device = Keyboard<Box<dyn HidTransport>>;
type Connector = Box<dyn Fn() -> Result<Device> + Send>;

struct Connection {
    device: Option<Device>,
    connect: Option<Connector>,
}

impl AppState {
    // Wait asynchronously for exclusive access. Only the blocking pool touches HID.
    async fn run<T: Send + 'static>(
        &self,
        op: impl FnOnce(&mut Device) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        let mut connection = self.connection.clone().lock_owned().await;
        tokio::task::spawn_blocking(move || {
            if connection.device.is_none() {
                let open = connection
                    .connect
                    .as_ref()
                    .ok_or(crate::Error::DeviceNotFound)?;
                connection.device = Some(open()?);
            }
            let device = connection
                .device
                .as_mut()
                .ok_or(crate::Error::DeviceNotFound)?;
            let result = op(device);
            // Reopen on the next request. Replaying a partially completed update is unsafe.
            if connection.connect.is_some()
                && matches!(
                    result,
                    Err(crate::Error::Hid(_)
                        | crate::Error::Timeout { .. }
                        | crate::Error::DeviceNotFound
                        | crate::Error::Io(_))
                )
            {
                connection.device = None;
            }
            result
        })
        .await
        .map_err(|err| crate::Error::msg(err.to_string()))?
    }
}

#[derive(Clone)]
pub struct AppState {
    connection: Arc<Mutex<Connection>>,
    pub token: Option<String>,
}

#[derive(Debug, Serialize)]
struct HealthResponse {
    status: &'static str,
    service: &'static str,
}

#[derive(Debug, Serialize)]
struct StatusResponse {
    connected: bool,
    lighting_on: Option<bool>,
    brightness: Option<u8>,
    mode: Option<u8>,
    mode_name: Option<String>,
    speed: Option<u8>,
    areas: Option<Vec<LightingAreaStatus>>,
    error: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
pub struct AreaQuery {
    pub area: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct BrightnessBody {
    pub brightness: u8,
    pub area: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ModeBody {
    pub mode: String,
    pub area: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ColorBody {
    pub color: String,
    pub area: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct SpeedBody {
    pub speed: u8,
    pub area: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
pub struct LightingBody {
    pub on: Option<bool>,
    pub brightness: Option<u8>,
    pub mode: Option<String>,
    pub speed: Option<u8>,
    pub color: Option<String>,
    pub area: Option<String>,
}

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/status", get(status))
        .route("/lighting/on", post(lighting_on))
        .route("/lighting/off", post(lighting_off))
        .route("/lighting/brightness", post(lighting_brightness))
        .route("/lighting/mode", post(lighting_mode))
        .route("/lighting/color", post(lighting_color))
        .route("/lighting/speed", post(lighting_speed))
        .route("/lighting", post(lighting_set))
        .with_state(state)
}

pub async fn serve(state: AppState, bind: &str) -> Result<()> {
    let listener = tokio::net::TcpListener::bind(bind).await?;
    tracing::info!("quackctl daemon listening on http://{bind}");
    axum::serve(listener, router(state))
        .await
        .map_err(|e| crate::error::Error::msg(e.to_string()))?;
    Ok(())
}

pub fn state_from_config(
    keyboard: Keyboard<Box<dyn HidTransport>>,
    cfg: &DaemonConfig,
) -> AppState {
    AppState {
        connection: Arc::new(Mutex::new(Connection {
            device: Some(keyboard),
            connect: None,
        })),
        token: cfg.token.clone().filter(|t| !t.is_empty()),
    }
}

pub fn reconnecting_state(
    cfg: &DaemonConfig,
    connect: impl Fn() -> Result<Device> + Send + 'static,
) -> AppState {
    AppState {
        connection: Arc::new(Mutex::new(Connection {
            device: None,
            connect: Some(Box::new(connect)),
        })),
        token: cfg.token.clone().filter(|t| !t.is_empty()),
    }
}

fn authorize(state: &AppState, headers: &HeaderMap) -> std::result::Result<(), StatusCode> {
    let Some(expected) = &state.token else {
        return Ok(());
    };
    let provided = headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let bearer = provided.strip_prefix("Bearer ").unwrap_or(provided);
    if bearer == expected {
        Ok(())
    } else {
        Err(StatusCode::UNAUTHORIZED)
    }
}

fn parse_target(area: Option<&str>) -> std::result::Result<LightingTarget, Response> {
    match area {
        None => Ok(LightingTarget::All),
        Some(value) => LightingTarget::parse(value)
            .map_err(|err| (StatusCode::BAD_REQUEST, err.to_string()).into_response()),
    }
}

fn target_from_query_and_body(
    query: &AreaQuery,
    body_area: Option<&str>,
) -> std::result::Result<LightingTarget, Response> {
    parse_target(body_area.or(query.area.as_deref()))
}

async fn health() -> Json<HealthResponse> {
    Json(HealthResponse {
        status: "ok",
        service: "quackctl",
    })
}

async fn status(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<AreaQuery>,
) -> Response {
    if let Err(code) = authorize(&state, &headers) {
        return code.into_response();
    }
    let target = match parse_target(query.area.as_deref()) {
        Ok(target) => target,
        Err(response) => return response,
    };
    let result = state.run(move |kb| kb.lighting_status(target)).await;
    match result {
        Ok(areas) => {
            let primary = areas
                .iter()
                .find(|area| area.index == 0)
                .or_else(|| areas.first());
            Json(StatusResponse {
                connected: true,
                lighting_on: primary.map(|area| area.lighting.open),
                brightness: primary.map(|area| area.lighting.luminance),
                mode: primary.map(|area| area.lighting.mode),
                mode_name: primary.map(|area| lighting_mode_name(area.lighting.mode).to_string()),
                speed: primary.map(|area| area.lighting.speed),
                areas: Some(areas),
                error: None,
            })
            .into_response()
        }
        Err(crate::Error::Config(msg)) => (StatusCode::BAD_REQUEST, msg).into_response(),
        Err(err) => Json(StatusResponse {
            connected: false,
            lighting_on: None,
            brightness: None,
            mode: None,
            mode_name: None,
            speed: None,
            areas: None,
            error: Some(err.to_string()),
        })
        .into_response(),
    }
}

async fn lighting_on(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<AreaQuery>,
) -> Response {
    let target = match parse_target(query.area.as_deref()) {
        Ok(target) => target,
        Err(response) => return response,
    };
    mutate_lighting(state, headers, move |kb| {
        kb.set_lighting_open_on(target, true).map(|_| ())
    })
    .await
}

async fn lighting_off(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<AreaQuery>,
) -> Response {
    let target = match parse_target(query.area.as_deref()) {
        Ok(target) => target,
        Err(response) => return response,
    };
    mutate_lighting(state, headers, move |kb| {
        kb.set_lighting_open_on(target, false).map(|_| ())
    })
    .await
}

async fn lighting_brightness(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<AreaQuery>,
    Json(body): Json<BrightnessBody>,
) -> Response {
    let target = match target_from_query_and_body(&query, body.area.as_deref()) {
        Ok(target) => target,
        Err(response) => return response,
    };
    mutate_lighting(state, headers, move |kb| {
        kb.set_brightness_on(target, body.brightness).map(|_| ())
    })
    .await
}

async fn lighting_mode(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<AreaQuery>,
    Json(body): Json<ModeBody>,
) -> Response {
    let target = match target_from_query_and_body(&query, body.area.as_deref()) {
        Ok(target) => target,
        Err(response) => return response,
    };
    match parse_lighting_mode(&body.mode) {
        Ok(mode) => {
            mutate_lighting(state, headers, move |kb| {
                kb.set_lighting_mode_on(target, mode).map(|_| ())
            })
            .await
        }
        Err(err) => (StatusCode::BAD_REQUEST, err.to_string()).into_response(),
    }
}

async fn lighting_color(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<AreaQuery>,
    Json(body): Json<ColorBody>,
) -> Response {
    let target = match target_from_query_and_body(&query, body.area.as_deref()) {
        Ok(target) => target,
        Err(response) => return response,
    };
    match Rgb::parse(&body.color) {
        Ok(color) => {
            mutate_lighting(state, headers, move |kb| {
                kb.set_color_on(target, color).map(|_| ())
            })
            .await
        }
        Err(err) => (StatusCode::BAD_REQUEST, err.to_string()).into_response(),
    }
}

async fn lighting_speed(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<AreaQuery>,
    Json(body): Json<SpeedBody>,
) -> Response {
    let target = match target_from_query_and_body(&query, body.area.as_deref()) {
        Ok(target) => target,
        Err(response) => return response,
    };
    mutate_lighting(state, headers, move |kb| {
        kb.set_lighting_speed_on(target, body.speed).map(|_| ())
    })
    .await
}

async fn lighting_set(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<AreaQuery>,
    Json(body): Json<LightingBody>,
) -> Response {
    if let Err(code) = authorize(&state, &headers) {
        return code.into_response();
    }
    let target = match target_from_query_and_body(&query, body.area.as_deref()) {
        Ok(target) => target,
        Err(response) => return response,
    };
    let cfg = LightingConfig {
        on: body.on,
        brightness: body.brightness,
        mode: body.mode,
        speed: body.speed,
        color: body.color,
        ..Default::default()
    };
    let mut update = match LightingUpdate::try_from(&cfg) {
        Ok(update) => update,
        Err(err) => return (StatusCode::BAD_REQUEST, err.to_string()).into_response(),
    };
    if update.brightness.is_some_and(|v| v > 0) || update.mode.is_some() || update.color.is_some() {
        update.on.get_or_insert(true);
    }
    if update.on.is_none() && update.brightness.is_none() && update.speed.is_none() {
        return StatusCode::NO_CONTENT.into_response();
    }
    mutate_lighting(state, headers, move |kb| {
        kb.apply_lighting(target, &update).map(|_| ())
    })
    .await
}

async fn mutate_lighting<F>(state: AppState, headers: HeaderMap, f: F) -> Response
where
    F: FnOnce(&mut Device) -> Result<()> + Send + 'static,
{
    if let Err(code) = authorize(&state, &headers) {
        return code.into_response();
    }
    match state.run(f).await {
        Err(crate::Error::Config(msg)) => (StatusCode::BAD_REQUEST, msg).into_response(),
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(err) => (StatusCode::BAD_GATEWAY, err.to_string()).into_response(),
    }
}
