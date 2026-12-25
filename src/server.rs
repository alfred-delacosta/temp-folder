use crate::actions::{resolve_action_path, FileAction};
use crate::auth::{password_matches, password_required};
use crate::clock::{Clock, SystemClock};
use crate::config::{load, AppConfig};
use crate::deleter::{Deleter, OsDeleter};
use crate::folders::{list_folder, validate_folder};
use crate::index::{load_index, save_index, FileIndex};
use crate::opener::{Opener, OsOpener};
use crate::paths::normalize_relative;
use crate::scan::list_relative_files;
use crate::settings::{
    effective_password, effective_temp_dir, load_saved, save_saved, DeleteMode, SavedSettings,
};
use crate::sweeper::due_files;
use crate::timer::{expires_at, remaining_seconds};
use crate::upload::destination_name;
use axum::body::Body;
use axum::extract::multipart::MultipartRejection;
use axum::extract::{DefaultBodyLimit, Multipart, Query, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use cookie::Cookie;
use futures_util::stream::{self, Stream};
use rust_embed::RustEmbed;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::convert::Infallible;
use std::fs;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use tokio::sync::broadcast;
use tower_http::limit::RequestBodyLimitLayer;

const SESSION_COOKIE: &str = "tf_session";
const MAX_UPLOAD_BYTES: usize = 4 * 1024 * 1024 * 1024;

#[derive(RustEmbed)]
#[folder = "web/"]
struct Assets;

#[derive(Clone)]
struct AppState {
    config: AppConfig,
    temp_dir: Arc<Mutex<PathBuf>>,
    settings: Arc<Mutex<SavedSettings>>,
    index: Arc<Mutex<FileIndex>>,
    sessions: Arc<Mutex<HashSet<String>>>,
    events: broadcast::Sender<String>,
    deleter: Arc<dyn Deleter>,
    opener: Arc<dyn Opener>,
    clock: Arc<dyn Clock>,
}

impl AppState {
    fn settings_path(&self) -> PathBuf {
        self.config.data_dir.join("settings.json")
    }

    fn index_path(&self) -> PathBuf {
        self.config.data_dir.join("index.json")
    }

    fn current_password(&self) -> Option<String> {
        let saved = self.settings.lock().expect("settings lock");
        effective_password(&self.config.password, &saved)
    }

    fn temp_dir(&self) -> PathBuf {
        self.temp_dir.lock().expect("temp dir lock").clone()
    }

    fn set_temp_dir(&self, path: PathBuf) -> Result<(), String> {
        fs::create_dir_all(&path).map_err(|err| err.to_string())?;
        *self.temp_dir.lock().expect("temp dir lock") = path;
        self.index.lock().expect("index lock").files.clear();
        self.rescan();
        Ok(())
    }

    fn persist_index(&self, index: &FileIndex) {
        if let Err(err) = save_index(&self.index_path(), index) {
            tracing::warn!("could not save index: {err}");
        }
    }

    fn publish(&self, kind: &str) {
        let _ = self.events.send(kind.to_string());
    }

    fn rescan(&self) {
        let now = self.clock.now_unix();
        let on_disk = list_relative_files(&self.temp_dir());
        let mut index = self.index.lock().expect("index lock");
        let before = index.clone();
        index.sync_with_disk(&on_disk, now);
        if *index != before {
            self.persist_index(&index);
            drop(index);
            self.publish("files");
        }
    }

    fn sweep(&self) {
        let now = self.clock.now_unix();
        let settings = self.settings.lock().expect("settings lock").clone();
        let due = {
            let index = self.index.lock().expect("index lock");
            due_files(&index, &settings, now)
        };
        if due.is_empty() {
            return;
        }
        for item in due {
            if let Ok(path) = resolve_action_path(&self.temp_dir(), &item.path, FileAction::Delete)
            {
                if path.exists() {
                    if let Err(err) = self.deleter.delete(&path, item.mode) {
                        tracing::warn!("could not delete {}: {err}", item.path);
                        continue;
                    }
                }
                let mut index = self.index.lock().expect("index lock");
                index.forget(&item.path);
                self.persist_index(&index);
            }
        }
        self.publish("files");
    }
}

#[derive(Serialize)]
struct FileDto {
    path: String,
    name: String,
    size: u64,
    entered_at: i64,
    expires_at: Option<i64>,
    remaining_seconds: Option<i64>,
}

#[derive(Serialize)]
struct FilesResponse {
    files: Vec<FileDto>,
    timer_enabled: bool,
    delete_mode: DeleteMode,
}

#[derive(Serialize)]
struct SessionResponse {
    auth_required: bool,
    authenticated: bool,
}

#[derive(Deserialize)]
struct LoginRequest {
    password: String,
}

#[derive(Serialize)]
struct SettingsResponse {
    timer_enabled: bool,
    timer_seconds: u64,
    delete_mode: DeleteMode,
    password_set: bool,
    host: String,
    port: u16,
    temp_dir: String,
}

#[derive(Deserialize)]
struct SettingsUpdate {
    timer_enabled: bool,
    timer_seconds: u64,
    delete_mode: DeleteMode,
    password: Option<String>,
    clear_password: Option<bool>,
    temp_dir: Option<String>,
}

#[derive(Deserialize)]
struct FolderQuery {
    path: Option<String>,
}

#[derive(Deserialize)]
struct PathRequest {
    path: String,
}

#[derive(Deserialize)]
struct DownloadQuery {
    path: String,
}

#[derive(Serialize)]
struct MessageResponse {
    ok: bool,
    message: String,
}

pub async fn run() -> Result<(), String> {
    tracing_subscriber::fmt()
        .with_target(false)
        .compact()
        .init();

    let config = load().map_err(|err| err.to_string())?;
    fs::create_dir_all(&config.temp_dir).map_err(|err| err.to_string())?;
    fs::create_dir_all(&config.data_dir).map_err(|err| err.to_string())?;

    let settings = load_saved(&config.data_dir.join("settings.json"));
    let temp_dir = effective_temp_dir(&config.temp_dir, &settings);
    fs::create_dir_all(&temp_dir).map_err(|err| err.to_string())?;
    let index = load_index(&config.data_dir.join("index.json"));
    let (events, _) = broadcast::channel(64);

    let state = AppState {
        config: config.clone(),
        temp_dir: Arc::new(Mutex::new(temp_dir)),
        settings: Arc::new(Mutex::new(settings)),
        index: Arc::new(Mutex::new(index)),
        sessions: Arc::new(Mutex::new(HashSet::new())),
        events,
        deleter: Arc::new(OsDeleter),
        opener: Arc::new(OsOpener),
        clock: Arc::new(SystemClock),
    };

    state.rescan();
    spawn_watcher(state.clone());
    spawn_maintenance(state.clone());

    let app = Router::new()
        .route("/api/session", get(session))
        .route("/api/login", post(login))
        .route("/api/logout", post(logout))
        .route("/api/files", get(list_files))
        .route("/api/events", get(events_stream))
        .route("/api/upload", post(upload))
        .route("/api/files/delete", post(delete_file))
        .route("/api/files/open", post(open_file))
        .route("/api/files/reveal", post(reveal_file))
        .route("/api/files/download", get(download_file))
        .route("/api/settings", get(get_settings).put(put_settings))
        .route("/api/folders", get(list_folders))
        .fallback(static_handler)
        .layer(DefaultBodyLimit::max(MAX_UPLOAD_BYTES))
        .layer(RequestBodyLimitLayer::new(MAX_UPLOAD_BYTES))
        .with_state(state);

    let addr: SocketAddr = format!("{}:{}", config.host, config.port)
        .parse()
        .map_err(|err| format!("invalid bind address: {err}"))?;
    tracing::info!("Temp Folder Manager listening on http://{addr}");
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .map_err(|err| err.to_string())?;
    axum::serve(listener, app)
        .await
        .map_err(|err| err.to_string())
}

fn spawn_maintenance(state: AppState) {
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(1));
        loop {
            interval.tick().await;
            state.rescan();
            state.sweep();
        }
    });
}

fn spawn_watcher(state: AppState) {
    std::thread::spawn(move || {
        let (tx, rx) = std::sync::mpsc::channel();
        let mut watcher = match notify::recommended_watcher(tx) {
            Ok(watcher) => watcher,
            Err(err) => {
                tracing::warn!("folder watcher unavailable: {err}");
                return;
            }
        };
        let mut watched: Option<PathBuf> = None;
        loop {
            let current = state.temp_dir();
            if watched.as_ref() != Some(&current) {
                if let Some(previous) = watched.take() {
                    let _ = notify::Watcher::unwatch(&mut watcher, &previous);
                }
                if let Err(err) = notify::Watcher::watch(
                    &mut watcher,
                    &current,
                    notify::RecursiveMode::Recursive,
                ) {
                    tracing::warn!("could not watch {}: {err}", current.display());
                } else {
                    watched = Some(current);
                }
            }
            match rx.recv_timeout(Duration::from_millis(500)) {
                Ok(_) => state.rescan(),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
    });
}

fn authorized(state: &AppState, headers: &HeaderMap) -> bool {
    let password = state.current_password();
    if !password_required(password.as_deref()) {
        return true;
    }
    session_token(headers)
        .map(|token| state.sessions.lock().expect("sessions lock").contains(&token))
        .unwrap_or(false)
}

fn session_token(headers: &HeaderMap) -> Option<String> {
    let cookie = headers.get(header::COOKIE)?.to_str().ok()?;
    cookie.split(';').find_map(|part| {
        let cookie = Cookie::parse(part.trim()).ok()?;
        if cookie.name() == SESSION_COOKIE {
            Some(cookie.value().to_string())
        } else {
            None
        }
    })
}

fn require_auth(state: &AppState, headers: &HeaderMap) -> Result<(), Response> {
    if authorized(state, headers) {
        Ok(())
    } else {
        Err(json_message(
            StatusCode::UNAUTHORIZED,
            false,
            "password required",
        ))
    }
}

fn json_message(status: StatusCode, ok: bool, message: impl Into<String>) -> Response {
    (
        status,
        Json(MessageResponse {
            ok,
            message: message.into(),
        }),
    )
        .into_response()
}

async fn session(State(state): State<AppState>, headers: HeaderMap) -> Json<SessionResponse> {
    let password = state.current_password();
    Json(SessionResponse {
        auth_required: password_required(password.as_deref()),
        authenticated: authorized(&state, &headers),
    })
}

async fn login(
    State(state): State<AppState>,
    Json(body): Json<LoginRequest>,
) -> Response {
    let password = state.current_password();
    if !password_matches(password.as_deref(), &body.password) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(MessageResponse {
                ok: false,
                message: "wrong password".into(),
            }),
        )
            .into_response();
    }
    let token = uuid::Uuid::new_v4().to_string();
    state
        .sessions
        .lock()
        .expect("sessions lock")
        .insert(token.clone());
    let cookie = Cookie::build((SESSION_COOKIE, token))
        .path("/")
        .http_only(true)
        .same_site(cookie::SameSite::Lax)
        .build();
    let mut response = Json(MessageResponse {
        ok: true,
        message: "signed in".into(),
    })
    .into_response();
    response.headers_mut().insert(
        header::SET_COOKIE,
        HeaderValue::from_str(&cookie.to_string()).unwrap_or(HeaderValue::from_static("")),
    );
    response
}

async fn logout(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if let Some(token) = session_token(&headers) {
        state.sessions.lock().expect("sessions lock").remove(&token);
    }
    let cookie = Cookie::build((SESSION_COOKIE, ""))
        .path("/")
        .http_only(true)
        .max_age(cookie::time::Duration::seconds(0))
        .build();
    let mut response = Json(MessageResponse {
        ok: true,
        message: "signed out".into(),
    })
    .into_response();
    response.headers_mut().insert(
        header::SET_COOKIE,
        HeaderValue::from_str(&cookie.to_string()).unwrap_or(HeaderValue::from_static("")),
    );
    response
}

async fn list_files(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if let Err(response) = require_auth(&state, &headers) {
        return response;
    }
    state.rescan();
    Json(files_payload(&state)).into_response()
}

fn files_payload(state: &AppState) -> FilesResponse {
    let settings = state.settings.lock().expect("settings lock").clone();
    let index = state.index.lock().expect("index lock").clone();
    let now = state.clock.now_unix();
    let mut files = Vec::new();
    for (path, entered_at) in index.files {
        let absolute = state.temp_dir().join(path.replace('/', std::path::MAIN_SEPARATOR_STR));
        let size = fs::metadata(&absolute).map(|meta| meta.len()).unwrap_or(0);
        let name = path.rsplit('/').next().unwrap_or(&path).to_string();
        files.push(FileDto {
            path: path.clone(),
            name,
            size,
            entered_at,
            expires_at: expires_at(entered_at, settings.timer_enabled, settings.timer_seconds),
            remaining_seconds: remaining_seconds(
                entered_at,
                settings.timer_enabled,
                settings.timer_seconds,
                now,
            ),
        });
    }
    FilesResponse {
        files,
        timer_enabled: settings.timer_enabled,
        delete_mode: settings.delete_mode,
    }
}

async fn events_stream(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if let Err(response) = require_auth(&state, &headers) {
        return response;
    }
    let rx = state.events.subscribe();
    let stream = stream::unfold(rx, |mut rx| async move {
        match rx.recv().await {
            Ok(kind) => Some((Ok::<_, Infallible>(Event::default().event(kind).data("1")), rx)),
            Err(broadcast::error::RecvError::Lagged(_)) => {
                Some((Ok(Event::default().event("files").data("1")), rx))
            }
            Err(broadcast::error::RecvError::Closed) => None,
        }
    });
    Sse::new(stream)
        .keep_alive(KeepAlive::new().interval(Duration::from_secs(15)))
        .into_response()
}

async fn upload(
    State(state): State<AppState>,
    headers: HeaderMap,
    multipart: Result<Multipart, MultipartRejection>,
) -> Response {
    if let Err(response) = require_auth(&state, &headers) {
        return response;
    }
    let mut multipart = match multipart {
        Ok(multipart) => multipart,
        Err(err) => {
            tracing::warn!("upload rejected: {}", err.body_text());
            return json_message(err.status(), false, err.body_text());
        }
    };

    let temp_dir = state.temp_dir();
    if let Err(err) = fs::create_dir_all(&temp_dir) {
        tracing::warn!("could not create temp folder {}: {err}", temp_dir.display());
        return json_message(
            StatusCode::INTERNAL_SERVER_ERROR,
            false,
            format!("could not create temp folder: {err}"),
        );
    }

    let mut saved = Vec::new();
    loop {
        let mut field = match multipart.next_field().await {
            Ok(Some(field)) => field,
            Ok(None) => break,
            Err(err) => {
                tracing::warn!("upload multipart error: {}", err.body_text());
                return json_message(err.status(), false, err.body_text());
            }
        };
        let Some(original) = field.file_name().map(str::to_string) else {
            if let Err(err) = field.bytes().await {
                tracing::warn!("could not read upload field: {}", err.body_text());
                return json_message(StatusCode::BAD_REQUEST, false, err.body_text());
            }
            continue;
        };
        let name = match destination_name(&temp_dir, &original) {
            Ok(name) => name,
            Err(err) => {
                tracing::warn!("rejected upload name {original}: {err}");
                return json_message(StatusCode::BAD_REQUEST, false, err.to_string());
            }
        };
        let destination = temp_dir.join(&name);
        let write_result = async {
            let mut file = tokio::fs::File::create(&destination)
                .await
                .map_err(|err| err.to_string())?;
            loop {
                match field.chunk().await {
                    Ok(Some(chunk)) => {
                        file.write_all(&chunk)
                            .await
                            .map_err(|err| err.to_string())?;
                    }
                    Ok(None) => break,
                    Err(err) => return Err(err.body_text()),
                }
            }
            file.flush().await.map_err(|err| err.to_string())?;
            Ok(())
        }
        .await;
        if let Err(err) = write_result {
            let _ = fs::remove_file(&destination);
            tracing::warn!("could not save upload {}: {err}", destination.display());
            return json_message(
                StatusCode::BAD_REQUEST,
                false,
                format!("could not save {name}: {err}"),
            );
        }
        let relative = normalize_relative(&name).unwrap_or(name.clone());
        let now = state.clock.now_unix();
        let mut index = state.index.lock().expect("index lock");
        index.record_sighting(&relative, now);
        state.persist_index(&index);
        saved.push(relative);
    }

    if saved.is_empty() {
        tracing::warn!("upload request contained no files");
        return json_message(StatusCode::BAD_REQUEST, false, "no files were uploaded");
    }

    state.publish("files");
    Json(serde_json::json!({ "ok": true, "saved": saved })).into_response()
}

async fn delete_file(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<PathRequest>,
) -> Response {
    act_on_file(state, headers, body.path, FileAction::Delete).await
}

async fn open_file(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<PathRequest>,
) -> Response {
    act_on_file(state, headers, body.path, FileAction::Open).await
}

async fn reveal_file(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<PathRequest>,
) -> Response {
    act_on_file(state, headers, body.path, FileAction::Reveal).await
}

async fn act_on_file(
    state: AppState,
    headers: HeaderMap,
    relative: String,
    action: FileAction,
) -> Response {
    if let Err(response) = require_auth(&state, &headers) {
        return response;
    }
    let path = match resolve_action_path(&state.temp_dir(), &relative, action) {
        Ok(path) => path,
        Err(err) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(MessageResponse {
                    ok: false,
                    message: err.to_string(),
                }),
            )
                .into_response();
        }
    };
    if !path.is_file() {
        return (
            StatusCode::NOT_FOUND,
            Json(MessageResponse {
                ok: false,
                message: "file not found".into(),
            }),
        )
            .into_response();
    }

    let result = match action {
        FileAction::Delete => {
            let mode = state.settings.lock().expect("settings lock").delete_mode;
            state.deleter.delete(&path, mode).map(|_| {
                let mut index = state.index.lock().expect("index lock");
                if let Ok(normalized) = normalize_relative(&relative) {
                    index.forget(&normalized);
                    state.persist_index(&index);
                }
                state.publish("files");
            })
        }
        FileAction::Open => state.opener.open_file(&path),
        FileAction::Reveal => state.opener.reveal_file(&path),
        FileAction::Download => Ok(()),
    };

    match result {
        Ok(()) => Json(MessageResponse {
            ok: true,
            message: "done".into(),
        })
        .into_response(),
        Err(err) => (
            StatusCode::BAD_REQUEST,
            Json(MessageResponse {
                ok: false,
                message: err,
            }),
        )
            .into_response(),
    }
}

async fn download_file(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<DownloadQuery>,
) -> Response {
    if let Err(response) = require_auth(&state, &headers) {
        return response;
    }
    let path = match resolve_action_path(&state.temp_dir(), &query.path, FileAction::Download) {
        Ok(path) => path,
        Err(err) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(MessageResponse {
                    ok: false,
                    message: err.to_string(),
                }),
            )
                .into_response();
        }
    };
    let bytes = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(_) => {
            return (
                StatusCode::NOT_FOUND,
                Json(MessageResponse {
                    ok: false,
                    message: "file not found".into(),
                }),
            )
                .into_response();
        }
    };
    let filename = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "download".into());
    let mime = mime_guess::from_path(&path).first_or_octet_stream();
    let mut response = Response::new(Body::from(bytes));
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_str(mime.as_ref()).unwrap_or(HeaderValue::from_static("application/octet-stream")),
    );
    let disposition = format!("attachment; filename=\"{}\"", filename.replace('"', ""));
    if let Ok(value) = HeaderValue::from_str(&disposition) {
        response
            .headers_mut()
            .insert(header::CONTENT_DISPOSITION, value);
    }
    response
}

async fn list_folders(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<FolderQuery>,
) -> Response {
    if let Err(response) = require_auth(&state, &headers) {
        return response;
    }
    let path = query
        .path
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from);
    match list_folder(path.as_deref()) {
        Ok(listing) => Json(listing).into_response(),
        Err(err) => (
            StatusCode::BAD_REQUEST,
            Json(MessageResponse {
                ok: false,
                message: err,
            }),
        )
            .into_response(),
    }
}

async fn get_settings(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if let Err(response) = require_auth(&state, &headers) {
        return response;
    }
    Json(settings_payload(&state)).into_response()
}

fn settings_payload(state: &AppState) -> SettingsResponse {
    let settings = state.settings.lock().expect("settings lock").clone();
    SettingsResponse {
        timer_enabled: settings.timer_enabled,
        timer_seconds: settings.timer_seconds,
        delete_mode: settings.delete_mode,
        password_set: password_required(state.current_password().as_deref()),
        host: state.config.host.clone(),
        port: state.config.port,
        temp_dir: state.temp_dir().display().to_string(),
    }
}

async fn put_settings(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<SettingsUpdate>,
) -> Response {
    if let Err(response) = require_auth(&state, &headers) {
        return response;
    }
    let mut settings = state.settings.lock().expect("settings lock").clone();
    settings.timer_enabled = body.timer_enabled;
    settings.timer_seconds = body.timer_seconds;
    settings.delete_mode = body.delete_mode;
    if let Some(temp_dir) = body.temp_dir.as_deref().map(str::trim).filter(|value| !value.is_empty()) {
        let path = match validate_folder(PathBuf::from(temp_dir).as_path()) {
            Ok(path) => path,
            Err(err) => {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(MessageResponse {
                        ok: false,
                        message: err,
                    }),
                )
                    .into_response();
            }
        };
        settings.temp_dir = Some(path.display().to_string());
    }
    if body.clear_password.unwrap_or(false) {
        settings.password_override = Some(String::new());
        state.sessions.lock().expect("sessions lock").clear();
    } else if let Some(password) = body.password {
        if !password.is_empty() {
            settings.password_override = Some(password);
        }
    }
    if let Err(err) = settings.validate() {
        return (
            StatusCode::BAD_REQUEST,
            Json(MessageResponse {
                ok: false,
                message: err,
            }),
        )
            .into_response();
    }
    if let Err(err) = save_saved(&state.settings_path(), &settings) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(MessageResponse {
                ok: false,
                message: err,
            }),
        )
            .into_response();
    }
    if let Some(temp_dir) = settings.temp_dir.clone() {
        if PathBuf::from(&temp_dir) != state.temp_dir() {
            if let Err(err) = state.set_temp_dir(PathBuf::from(temp_dir)) {
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(MessageResponse {
                        ok: false,
                        message: err,
                    }),
                )
                    .into_response();
            }
        }
    }
    *state.settings.lock().expect("settings lock") = settings;
    state.publish("settings");
    state.publish("files");
    Json(settings_payload(&state)).into_response()
}

async fn static_handler(uri: axum::http::Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    let candidate = if path.is_empty() { "index.html" } else { path };
    if let Some(file) = Assets::get(candidate) {
        return asset_response(candidate, file.data.into_owned());
    }
    if let Some(file) = Assets::get("index.html") {
        return asset_response("index.html", file.data.into_owned());
    }
    StatusCode::NOT_FOUND.into_response()
}

fn asset_response(path: &str, data: Vec<u8>) -> Response {
    let guessed = mime_guess::from_path(path).first_or_octet_stream();
    let mime = if path.ends_with(".webmanifest") {
        "application/manifest+json"
    } else if path.ends_with(".svg") {
        "image/svg+xml"
    } else {
        guessed.essence_str()
    };
    let mut response = Response::new(Body::from(data));
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_str(mime).unwrap_or(HeaderValue::from_static("application/octet-stream")),
    );
    if path == "sw.js" {
        response.headers_mut().insert(
            header::CACHE_CONTROL,
            HeaderValue::from_static("no-cache"),
        );
    }
    response
}

// silence unused import warning if Stream is only used in signatures
#[allow(dead_code)]
fn _stream_marker<S: Stream>(_: S) {}
