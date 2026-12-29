//! A small in-process fake of the Drive v3 endpoints the server calls. It keeps real Drive's
//! rules that matter here: names need not be unique, a file has exactly one parent, trashing a
//! folder trashes what is inside, and an id can be used once.

use std::{
    collections::{BTreeMap, HashMap},
    sync::{Arc, Mutex, MutexGuard},
};

use axum::{
    Json, Router,
    body::Bytes,
    extract::{DefaultBodyLimit, Path, Query, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post, put},
};
use serde_json::{Value, json};

const FOLDER: &str = "application/vnd.google-apps.folder";
const SHORTCUT: &str = "application/vnd.google-apps.shortcut";

#[derive(Default, Clone)]
pub struct Node {
    pub name: String,
    pub mime: String,
    pub parent: String,
    pub trashed: bool,
    pub target: String,
    pub content: Bytes,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Fault {
    /// Refuses the request.
    Refuse,
    /// Does what was asked, but the answer gets lost.
    LoseAnswer,
}

#[derive(Default)]
pub struct FakeDrive {
    base: String,
    next_id: usize,
    pub nodes: BTreeMap<String, Node>,
    /// "METHOD /path" of every metadata call, uploads and downloads left out.
    pub calls: Vec<String>,
    /// Applies to every request that changes something.
    pub fault: Option<Fault>,
    /// Requests about these ids are refused.
    pub broken: Vec<String>,
    /// The bytes arrive, but the answer gets lost.
    pub lose_upload_answer: bool,
    sessions: HashMap<String, Value>,
}

impl FakeDrive {
    fn fresh_id(&mut self) -> String {
        self.next_id += 1;
        format!("drive-{}", self.next_id)
    }

    pub fn add(&mut self, name: &str, mime: &str, parent: &str) -> String {
        let id = self.fresh_id();
        let node = Node {
            name: name.into(),
            mime: mime.into(),
            parent: parent.into(),
            ..Node::default()
        };
        self.nodes.insert(id.clone(), node);
        id
    }

    pub fn add_folder(&mut self, name: &str, parent: &str) -> String {
        self.add(name, FOLDER, parent)
    }

    fn is_trashed(&self, id: &str) -> bool {
        self.nodes
            .get(id)
            .is_some_and(|n| n.trashed || self.is_trashed(&n.parent))
    }

    pub fn path(&self, id: &str) -> String {
        let node = &self.nodes[id];
        if node.parent == "root" {
            node.name.clone()
        } else {
            format!("{}/{}", self.path(&node.parent), node.name)
        }
    }

    pub fn id_at(&self, path: &str) -> String {
        let mut ids = self.nodes.keys().filter(|id| self.path(id) == path);
        let id = ids.next().unwrap_or_else(|| panic!("nothing at {path}"));
        assert!(ids.next().is_none(), "two at {path}");
        id.clone()
    }

    /// Every path that is not in the trash, folders ending in "/", shortcuts with their target.
    pub fn tree(&self) -> Vec<String> {
        let mut all: Vec<String> = self
            .nodes
            .iter()
            .filter(|(id, _)| !self.is_trashed(id))
            .map(|(id, n)| match n.mime.as_str() {
                FOLDER => format!("{}/", self.path(id)),
                SHORTCUT => format!("{} -> {}", self.path(id), self.path(&n.target)),
                _ => self.path(id),
            })
            .collect();
        all.sort();
        all
    }

    /// The tree without folders.
    pub fn files(&self) -> Vec<String> {
        let mut files = self.tree();
        files.retain(|p| !p.ends_with('/'));
        files
    }

    fn create(&mut self, meta: &Value) -> Result<String, StatusCode> {
        let parent = meta["parents"][0].as_str().unwrap().to_string();
        if parent != "root" && !self.nodes.contains_key(&parent) {
            return Err(StatusCode::NOT_FOUND);
        }
        let id = match meta["id"].as_str() {
            Some(id) if self.nodes.contains_key(id) => return Err(StatusCode::CONFLICT),
            Some(id) => id.to_string(),
            None => self.fresh_id(),
        };
        let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
        let node = Node {
            name: text(&meta["name"]),
            mime: text(&meta["mimeType"]),
            parent,
            target: text(&meta["shortcutDetails"]["targetId"]),
            ..Node::default()
        };
        self.nodes.insert(id.clone(), node);
        Ok(id)
    }

    fn update(&mut self, id: &str, q: &HashMap<String, String>, meta: &Value) -> StatusCode {
        let known = |p: &String| p == "root" || self.nodes.contains_key(p);
        if q.get("addParents").is_some_and(|p| !known(p)) {
            return StatusCode::NOT_FOUND;
        }
        let Some(node) = self.nodes.get_mut(id) else {
            return StatusCode::NOT_FOUND;
        };
        match (q.get("addParents"), q.get("removeParents")) {
            (Some(add), Some(remove)) if *remove == node.parent => node.parent = add.clone(),
            (None, None) => {}
            _ => return StatusCode::BAD_REQUEST,
        }
        if let Some(name) = meta["name"].as_str() {
            node.name = name.to_string();
        }
        StatusCode::OK
    }

    fn delete(&mut self, id: &str) -> StatusCode {
        match self.nodes.get(id) {
            None => StatusCode::NOT_FOUND,
            // Real Drive would delete everything inside, also what this app cannot see.
            Some(n) if n.mime == FOLDER => panic!("the app must never delete a folder"),
            Some(_) => {
                self.nodes.remove(id);
                StatusCode::NO_CONTENT
            }
        }
    }
}

#[derive(Clone)]
pub struct Drive(Arc<Mutex<FakeDrive>>);

type Q = Query<HashMap<String, String>>;

impl Drive {
    pub fn lock(&self) -> MutexGuard<'_, FakeDrive> {
        self.0.lock().unwrap()
    }

    /// Runs a changing request, with the fault that is set.
    fn change(
        &self,
        call: String,
        id: &str,
        run: impl FnOnce(&mut FakeDrive) -> Response,
    ) -> Response {
        let mut drive = self.lock();
        drive.calls.push(call);
        if drive.fault == Some(Fault::Refuse) || drive.broken.iter().any(|b| b == id) {
            return StatusCode::SERVICE_UNAVAILABLE.into_response();
        }
        let answer = run(&mut drive);
        if drive.fault == Some(Fault::LoseAnswer) {
            return StatusCode::GATEWAY_TIMEOUT.into_response();
        }
        answer
    }
}

fn created(result: Result<String, StatusCode>) -> Response {
    match result {
        Ok(id) => Json(json!({ "id": id })).into_response(),
        Err(status) => status.into_response(),
    }
}

pub async fn start_fake_drive() -> (String, Drive) {
    let shared = Drive(Arc::default());
    let app = Router::new()
        .route(
            "/token",
            post(|| async { Json(json!({ "access_token": "at", "expires_in": 3600 })) }),
        )
        .route(
            "/drive/v3/files/generateIds",
            get(|State(s): State<Drive>, Query(q): Q| async move {
                assert!(matches!(q["type"].as_str(), "files" | "shortcuts"));
                Json(json!({ "ids": [s.lock().fresh_id()] }))
            }),
        )
        .route(
            "/drive/v3/files",
            post(
                |State(s): State<Drive>, Json(meta): Json<Value>| async move {
                    s.change("POST".into(), "", |d| created(d.create(&meta)))
                },
            ),
        )
        .route(
            "/upload/drive/v3/files",
            post(
                |State(s): State<Drive>, headers: HeaderMap, Json(mut meta): Json<Value>| async move {
                    let mut drive = s.lock();
                    meta["mimeType"] = headers["X-Upload-Content-Type"].to_str().unwrap().into();
                    let session = format!("s{}", drive.sessions.len());
                    let url = format!("{}/session/{session}", drive.base);
                    drive.sessions.insert(session, meta);
                    [(header::LOCATION, url)]
                },
            ),
        )
        .route(
            "/session/{id}",
            put(
                |State(s): State<Drive>, Path(session): Path<String>, body: Bytes| async move {
                    let mut drive = s.lock();
                    let meta = drive.sessions[&session].clone();
                    let result = drive.create(&meta);
                    if let Ok(id) = &result {
                        drive.nodes.get_mut(id).unwrap().content = body;
                    }
                    if drive.lose_upload_answer {
                        return StatusCode::GATEWAY_TIMEOUT.into_response();
                    }
                    created(result)
                },
            ),
        )
        .route("/drive/v3/files/{id}", get(read).patch(patch).delete(remove))
        .layer(DefaultBodyLimit::disable())
        .with_state(shared.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    shared.lock().base = base.clone();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (base, shared)
}

async fn read(
    State(s): State<Drive>,
    Path(id): Path<String>,
    Query(q): Q,
    headers: HeaderMap,
) -> Response {
    let mut drive = s.lock();
    let media = q.get("alt").is_some_and(|a| a == "media");
    if !media {
        drive.calls.push(format!("GET {id}"));
        if drive.broken.contains(&id) {
            return StatusCode::SERVICE_UNAVAILABLE.into_response();
        }
    }
    let Some(node) = drive.nodes.get(&id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if !media {
        let trashed = drive.is_trashed(&id);
        return Json(json!({ "name": node.name, "parents": [node.parent], "trashed": trashed }))
            .into_response();
    }
    let data = node.content.clone();
    if headers.get(header::RANGE).is_some_and(|r| r == "bytes=0-9") {
        let range = format!("bytes 0-9/{}", data.len());
        return (
            StatusCode::PARTIAL_CONTENT,
            [(header::CONTENT_RANGE, range)],
            data.slice(0..10),
        )
            .into_response();
    }
    data.into_response()
}

async fn patch(
    State(s): State<Drive>,
    Path(id): Path<String>,
    Query(q): Q,
    Json(meta): Json<Value>,
) -> Response {
    s.change(format!("PATCH {id}"), &id, |d| {
        match d.update(&id, &q, &meta) {
            StatusCode::OK => Json(json!({ "id": id })).into_response(),
            status => status.into_response(),
        }
    })
}

async fn remove(State(s): State<Drive>, Path(id): Path<String>) -> Response {
    s.change(format!("DELETE {id}"), &id, |d| {
        d.delete(&id).into_response()
    })
}
