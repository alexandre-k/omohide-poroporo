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
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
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
    /// The app's own marks, seen by no one else.
    pub app_properties: Value,
    /// Opened to other people.
    pub shared: bool,
    /// Does not pass on who a folder above is shared with.
    pub limited: bool,
    /// Other accounts that it is shared with, to look at.
    pub viewers: Vec<String>,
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
    /// These are there, but do not arrive.
    pub withheld: Vec<String>,
    /// The bytes arrive, but the answer gets lost.
    pub lose_upload_answer: bool,
    /// Damages what is uploaded.
    pub spoil_uploads: bool,
    /// Google does not accept the refresh token any more.
    pub token_revoked: bool,
    /// The account's space in bytes: (limit, used). None: no limit.
    pub space: Option<(u64, u64)>,
    /// How much of the used space is in the trash.
    pub in_trash: u64,
    /// How often it was asked for the space.
    pub asked_for_space: usize,
    /// Bytes read in part.
    pub downloaded: usize,
    /// How often the content of a file was asked for.
    pub reads: usize,
    /// Google allows no more shares today.
    pub too_many_shares: bool,
    /// Does not know about folders with limited access.
    pub cannot_limit: bool,
    sessions: HashMap<String, Session>,
}

#[derive(Clone)]
struct Session {
    meta: Value,
    size: Option<usize>,
    origin: Option<String>,
    received: Vec<u8>,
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

    pub fn is_trashed(&self, id: &str) -> bool {
        self.nodes
            .get(id)
            .is_some_and(|n| n.trashed || self.is_trashed(&n.parent))
    }

    /// Whether people other than the owner can open it.
    pub fn is_open_to_others(&self, id: &str) -> bool {
        self.nodes
            .get(id)
            .is_some_and(|n| n.shared || (!n.limited && self.is_open_to_others(&n.parent)))
    }

    /// Whether another account can open it: shared with it, or in something that is.
    pub fn can_see(&self, account: &str, id: &str) -> bool {
        self.nodes.get(id).is_some_and(|n| {
            n.viewers.iter().any(|v| v == account)
                || (!n.limited && self.can_see(account, &n.parent))
        })
    }

    /// Answers the one kind of search the server makes: marked files in a folder.
    fn search(&self, q: &str) -> Value {
        let (folder, rest) = q[1..]
            .split_once("' in parents and trashed = false and ")
            .unwrap();
        let (key, value) = rest
            .strip_prefix("appProperties has { key='")
            .and_then(|r| r.strip_suffix("' }"))
            .and_then(|r| r.split_once("' and value='"))
            .unwrap();
        self.nodes
            .iter()
            .filter(|(id, n)| {
                n.parent == folder && !self.is_trashed(id) && n.app_properties[key] == value
            })
            .map(|(id, n)| json!({ "id": id, "name": n.name }))
            .collect()
    }

    /// Drive drops unfinished uploads after a week.
    pub fn forget_sessions(&mut self) {
        self.sessions.clear();
    }

    /// Takes the bytes of a resumable upload, or says how many it has.
    fn send(&mut self, session: &str, headers: &HeaderMap, body: &Bytes) -> Response {
        let Some(s) = self.sessions.get_mut(session) else {
            return StatusCode::NOT_FOUND.into_response();
        };
        let text = |name| headers.get(name).and_then(|v| v.to_str().ok());
        if text(header::ORIGIN).is_some() && text(header::ORIGIN) != s.origin.as_deref() {
            return StatusCode::FORBIDDEN.into_response();
        }
        let range = text(header::CONTENT_RANGE).map(|r| {
            let (range, total) = r.strip_prefix("bytes ").unwrap().split_once('/').unwrap();
            assert_eq!(Some(total.parse().unwrap()), s.size);
            range
                .split_once('-')
                .map(|(from, _)| from.parse::<usize>().unwrap())
        });
        match range {
            // Only asks.
            Some(None) => {}
            Some(Some(from)) if from != s.received.len() => {
                return StatusCode::BAD_REQUEST.into_response();
            }
            _ => s.received.extend_from_slice(body),
        }
        let id = s.meta["id"].as_str().unwrap_or_default().to_string();
        if range.is_some() && s.received.len() < s.size.unwrap() {
            return match s.received.len() {
                0 => StatusCode::PERMANENT_REDIRECT.into_response(),
                n => {
                    let got = [(header::RANGE, format!("bytes=0-{}", n - 1))];
                    (StatusCode::PERMANENT_REDIRECT, got).into_response()
                }
            };
        }
        if self.nodes.contains_key(&id) && range.is_some() {
            return created(Ok(id));
        }
        let Session { meta, received, .. } = s.clone();
        let result = self.create(&meta);
        if let Ok(id) = &result {
            let kept = received.len() - usize::from(self.spoil_uploads);
            self.nodes.get_mut(id).unwrap().content = Bytes::from(received).slice(..kept);
        }
        if self.lose_upload_answer {
            return StatusCode::GATEWAY_TIMEOUT.into_response();
        }
        created(result)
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
            app_properties: meta["appProperties"].clone(),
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
        if let Some(trashed) = meta["trashed"].as_bool() {
            node.trashed = trashed;
        }
        if let Some(limited) = meta["inheritedPermissionsDisabled"].as_bool() {
            node.limited = limited && !self.cannot_limit;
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
            post(|State(s): State<Drive>, body: String| async move {
                // The account that can only look asks with a signed text.
                if let Some((_, text)) = body.split_once("&assertion=") {
                    let account = account_of(text);
                    return (StatusCode::OK, Json(json!({ "access_token": account, "expires_in": 3599 })));
                }
                if s.lock().token_revoked {
                    let error = json!({ "error": "invalid_grant", "error_description": "Bad Request" });
                    return (StatusCode::BAD_REQUEST, Json(error));
                }
                (StatusCode::OK, Json(json!({ "access_token": "at", "expires_in": 3600 })))
            }),
        )
        .route(
            "/drive/v3/about",
            get(|State(s): State<Drive>, Query(q): Q| async move {
                // Real Drive refuses the request without it.
                assert_eq!(q["fields"], "storageQuota(limit,usage,usageInDriveTrash)");
                let mut drive = s.lock();
                drive.asked_for_space += 1;
                if drive.fault == Some(Fault::Refuse) {
                    return StatusCode::SERVICE_UNAVAILABLE.into_response();
                }
                let mut quota = json!({ "usage": "0" });
                if let Some((limit, used)) = drive.space {
                    quota = json!({ "limit": limit.to_string(), "usage": used.to_string() });
                }
                quota["usageInDriveTrash"] = drive.in_trash.to_string().into();
                Json(json!({ "storageQuota": quota })).into_response()
            }),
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
            get(list).post(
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
                    if drive.fault == Some(Fault::Refuse) {
                        return StatusCode::SERVICE_UNAVAILABLE.into_response();
                    }
                    let text = |name: &str| headers.get(name).map(|v| v.to_str().unwrap());
                    meta["mimeType"] = text("X-Upload-Content-Type").unwrap().into();
                    let name = format!("s{}", drive.sessions.len());
                    let url = format!("{}/session/{name}", drive.base);
                    let session = Session {
                        meta,
                        size: text("X-Upload-Content-Length").map(|n| n.parse().unwrap()),
                        origin: text("Origin").map(str::to_string),
                        received: Vec::new(),
                    };
                    drive.sessions.insert(name, session);
                    [(header::LOCATION, url)].into_response()
                },
            ),
        )
        .route(
            "/session/{id}",
            put(
                |State(s): State<Drive>, Path(session): Path<String>, headers: HeaderMap, body: Bytes| async move {
                    s.lock().send(&session, &headers, &body)
                },
            ),
        )
        .route("/drive/v3/files/{id}/permissions", post(share))
        .route("/drive/v3/files/{id}", get(read).patch(patch).delete(remove))
        .layer(DefaultBodyLimit::disable())
        .with_state(shared.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    shared.lock().base = base.clone();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (base, shared)
}

/// Who signed the text that is exchanged for a token.
fn account_of(assertion: &str) -> String {
    let claims = assertion.split('.').nth(1).unwrap();
    let claims: Value = serde_json::from_slice(&URL_SAFE_NO_PAD.decode(claims).unwrap()).unwrap();
    assert_eq!(
        claims["scope"],
        "https://www.googleapis.com/auth/drive.readonly"
    );
    claims["iss"].as_str().unwrap().to_string()
}

async fn share(
    State(s): State<Drive>,
    Path(id): Path<String>,
    Query(q): Q,
    Json(to): Json<Value>,
) -> Response {
    assert_eq!(q["sendNotificationEmail"], "false");
    assert_eq!(
        (&to["type"], &to["role"]),
        (&json!("user"), &json!("reader"))
    );
    if s.lock().too_many_shares {
        let error = json!({ "error": { "errors": [{ "reason": "sharingRateLimitExceeded" }] } });
        return (StatusCode::FORBIDDEN, Json(error)).into_response();
    }
    s.change(format!("SHARE {id}"), &id, |d| {
        let node = d.nodes.get_mut(&id).unwrap();
        node.viewers
            .push(to["emailAddress"].as_str().unwrap().into());
        Json(json!({ "id": "p" })).into_response()
    })
}

/// Two files to a page, so that the server has to ask for the next one.
async fn list(State(s): State<Drive>, Query(q): Q) -> Response {
    let drive = s.lock();
    if drive.fault == Some(Fault::Refuse) {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    }
    let found = drive.search(&q["q"]);
    let start: usize = q.get("pageToken").map_or(0, |t| t.parse().unwrap());
    let rest = &found.as_array().unwrap()[start..];
    let mut page = json!({ "files": rest[..rest.len().min(2)] });
    if rest.len() > 2 {
        page["nextPageToken"] = (start + 2).to_string().into();
    }
    Json(page).into_response()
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
    } else {
        drive.reads += 1;
    }
    let account = headers[header::AUTHORIZATION].to_str().unwrap();
    let account = account.strip_prefix("Bearer ").unwrap();
    if account != "at" && !drive.can_see(account, &id) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let Some(node) = drive.nodes.get(&id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if !media {
        let trashed = drive.is_trashed(&id);
        return Json(json!({
            "name": node.name, "parents": [node.parent], "trashed": trashed,
            "size": node.content.len().to_string(), "mimeType": node.mime,
            "md5Checksum": md5(&node.content),
            "shared": drive.is_open_to_others(&id), "inheritedPermissionsDisabled": node.limited,
        }))
        .into_response();
    }
    if drive.withheld.contains(&id) {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    }
    let data = node.content.clone();
    let mime = [(header::CONTENT_TYPE, node.mime.clone())];
    if let Some(range) = headers.get(header::RANGE) {
        let range = range.to_str().unwrap().strip_prefix("bytes=").unwrap();
        let (from, to) = range.split_once('-').unwrap();
        let from: usize = from.parse().unwrap();
        let to = to
            .parse()
            .map_or(data.len(), |to: usize| data.len().min(to + 1));
        if from >= to {
            return StatusCode::RANGE_NOT_SATISFIABLE.into_response();
        }
        drive.downloaded += to - from;
        let range = format!("bytes {from}-{}/{}", to - 1, data.len());
        return (
            StatusCode::PARTIAL_CONTENT,
            mime,
            [(header::CONTENT_RANGE, range)],
            data.slice(from..to),
        )
            .into_response();
    }
    (mime, data).into_response()
}

pub fn md5(content: &[u8]) -> String {
    hex::encode(<md5::Md5 as md5::Digest>::digest(content))
}

async fn patch(
    State(s): State<Drive>,
    Path(id): Path<String>,
    Query(q): Q,
    Json(meta): Json<Value>,
) -> Response {
    s.change(format!("PATCH {id}"), &id, |d| {
        match d.update(&id, &q, &meta) {
            StatusCode::OK => {
                let limited = d.nodes[&id].limited;
                Json(json!({ "id": id, "inheritedPermissionsDisabled": limited })).into_response()
            }
            status => status.into_response(),
        }
    })
}

async fn remove(State(s): State<Drive>, Path(id): Path<String>) -> Response {
    s.change(format!("DELETE {id}"), &id, |d| {
        d.delete(&id).into_response()
    })
}
