//! Where photos end up in Google Drive: a folder per person, then per month.

use axum::{
    Router,
    body::{Body, to_bytes},
    http::{StatusCode, header},
};
use serde_json::{Value, json};

use super::{
    build_router,
    test_app::{call, json_of, request, session_cookie, test_state},
    test_drive::{Drive, FakeDrive, Fault, start_fake_drive},
};
use crate::{
    db,
    family::parse_members,
    state::AppState,
    storage::{StorageProvider, gdrive::GDriveStorage, spawn_album_sync},
};

/// 22:32 on 29 December in Japan, and still the 29th in UTC.
const EVENING: i64 = 1_798_551_120;

pub struct Album {
    base: String,
    pub drive: Drive,
    pub state: AppState,
    pub app: Router,
    pub cookie: String,
}

impl Album {
    /// Signed in as hanako.
    pub async fn new() -> Self {
        let (base, drive) = start_fake_drive().await;
        let state = test_state(&base, None).await;
        let cookie = session_cookie(&state, Some("hanako"), "U1").await;
        let app = build_router(state.clone());
        Album {
            base,
            drive,
            state,
            app,
            cookie,
        }
    }

    pub async fn init(&self) -> Value {
        let init = json!({ "mime_type": "image/jpeg", "thumb_mime_type": "image/webp", "media_type": "photo" });
        let req = request("POST", "/api/uploads/init", &self.cookie);
        json_of(call(&self.app, req, Body::from(init.to_string())).await).await
    }

    pub async fn upload(&self) -> String {
        let init = self.init().await;
        for part in ["media", "thumb"] {
            let url = init[part]["upload_url"].as_str().unwrap();
            let req = request("PUT", url, &self.cookie).header(header::CONTENT_LENGTH, part.len());
            json_of(call(&self.app, req, Body::from(part)).await).await;
        }
        init["upload_id"].as_str().unwrap().to_string()
    }

    pub async fn commit(&self, upload_id: &str, people: &[&str]) -> Moment {
        let commit = json!({
            "upload_id": upload_id, "people": people, "caption": "",
            "notify_subscribers": false, "captured_at": EVENING,
        });
        let req = request("POST", "/api/moments", &self.cookie);
        let moment = json_of(call(&self.app, req, Body::from(commit.to_string())).await).await;
        let id = moment["id"].as_str().unwrap().to_string();
        Moment {
            file: format!("2026-12-29 2232 {}.jpg", &id[2..8]),
            id,
        }
    }

    /// Posts a photo and files it.
    pub async fn post(&self, people: &[&str]) -> Moment {
        let moment = self.commit(&self.upload().await, people).await;
        self.sync().await;
        moment
    }

    pub async fn sync(&self) {
        self.state.storage.sync_album().await.unwrap();
    }

    /// The photos and links, without the thumbnails.
    pub fn photos(&self) -> Vec<String> {
        let mut files = self.drive.lock().files();
        files.retain(|p| !p.contains("/サムネイル/"));
        files
    }

    pub async fn sql(&self, sql: &str) {
        sqlx::raw_sql(sql).execute(&self.state.db).await.unwrap();
    }

    pub async fn plays(&self, moment: &Moment) -> bool {
        let uri = format!("/api/media/{}", moment.id);
        let res = call(&self.app, request("GET", &uri, &self.cookie), Body::empty()).await;
        res.status() == StatusCode::OK && to_bytes(res.into_body(), 100).await.unwrap() == "media"
    }

    pub async fn delete(&self, moment: &Moment) {
        let uri = format!("/api/moments/{}", moment.id);
        let req = request("DELETE", &uri, &self.cookie);
        json_of(call(&self.app, req, Body::empty()).await).await;
    }

    /// The server after a restart.
    pub fn restarted(&self) -> GDriveStorage {
        let cfg = self.state.config.gdrive.clone().unwrap();
        GDriveStorage::new(cfg, self.state.http.clone(), self.state.db.clone())
            .with_base_url(&self.base)
    }

    /// Everything is filed, so neither another pass nor a restart asks Drive for anything.
    pub async fn assert_settled(&self) {
        self.drive.lock().calls.clear();
        self.sync().await;
        self.restarted().sync_album().await.unwrap();
        assert_eq!(self.drive.lock().calls, [""; 0]);
    }

    /// How many photos Drive holds, in the trash or not.
    pub fn stored_photos(&self) -> usize {
        let drive = self.drive.lock();
        drive
            .nodes
            .values()
            .filter(|n| n.mime == "image/jpeg")
            .count()
    }
}

pub struct Moment {
    pub id: String,
    /// The name its file should have.
    pub file: String,
}

pub fn at(person: &str, m: &Moment) -> String {
    format!("おもひでぽろぽろ/{person}/2026-12/{}", m.file)
}

#[tokio::test]
async fn a_photo_goes_under_the_person_in_it() {
    let album = Album::new().await;
    let m = album.post(&["sora"]).await;

    assert_eq!(album.photos(), [at("そら", &m)]);
    assert!(album.plays(&m).await);
    // One folder at the top of the Drive, and nothing of the app's own among the people.
    let tree = album.drive.lock().tree();
    let thumb = tree.iter().find(|p| p.ends_with(".webp")).unwrap().clone();
    assert!(thumb.starts_with("おもひでぽろぽろ/アプリ用データ/サムネイル/u-"));
    assert_eq!(
        tree,
        [
            "おもひでぽろぽろ/".to_string(),
            "おもひでぽろぽろ/そら/".into(),
            "おもひでぽろぽろ/そら/2026-12/".into(),
            at("そら", &m),
            "おもひでぽろぽろ/アプリ用データ/".into(),
            "おもひでぽろぽろ/アプリ用データ/サムネイル/".into(),
            thumb,
            "おもひでぽろぽろ/アプリ用データ/投稿前/".into(),
        ]
    );
}

#[tokio::test]
async fn a_photo_of_several_people_is_stored_once_and_linked_from_the_others() {
    let album = Album::new().await;
    let m = album.post(&["sora", "taro"]).await;

    let link = format!("{} -> {}", at("そら", &m), at("たろう", &m));
    assert_eq!(album.photos(), [link, at("たろう", &m)]);
    assert_eq!(album.stored_photos(), 1);
}

#[tokio::test]
async fn trying_an_upload_again_stores_the_photo_once() {
    let album = Album::new().await;
    let init = album.init().await;
    let put = async |part: &str| {
        let url = init[part]["upload_url"].as_str().unwrap();
        let req = request("PUT", url, &album.cookie);
        call(&album.app, req, Body::from(part.to_string())).await
    };
    // The photo reaches Drive, but nobody hears of it.
    album.drive.lock().lose_upload_answer = true;
    assert_eq!(put("media").await.status(), StatusCode::BAD_GATEWAY);
    album.drive.lock().lose_upload_answer = false;
    let first = json_of(put("media").await).await;
    let again = json_of(put("media").await).await;
    assert_eq!(first["object_key"], again["object_key"]);
    json_of(put("thumb").await).await;
    json_of(put("thumb").await).await;

    // The post is saved, but the phone does not hear of it and posts again.
    let upload = init["upload_id"].as_str().unwrap();
    let m = album.commit(upload, &["sora", "taro"]).await;
    let repeated = album.commit(upload, &["sora", "taro"]).await;
    assert_eq!(m.id, repeated.id);
    json_of(put("media").await).await;
    album.sync().await;

    assert_eq!(album.stored_photos(), 1);
    assert_eq!(
        album.drive.lock().files().len(),
        3,
        "photo, link and thumbnail"
    );
    assert!(album.plays(&m).await);
    let link = format!("{} -> {}", at("そら", &m), at("たろう", &m));
    assert_eq!(album.photos(), [link, at("たろう", &m)]);
    album.assert_settled().await;
}

#[tokio::test]
async fn a_photo_of_nobody_goes_to_who_uploaded_it() {
    let album = Album::new().await;
    let m = album.post(&[]).await;
    assert_eq!(album.photos(), [at("はなこ", &m)]);
}

#[tokio::test]
async fn once_filed_nothing_is_asked_of_drive_again() {
    let album = Album::new().await;
    album.post(&["sora", "taro"]).await;
    album.assert_settled().await;
}

#[tokio::test]
async fn posting_files_the_photo_in_the_background() {
    let album = Album::new().await;
    spawn_album_sync(album.state.storage.clone(), album.state.album_sync.clone());
    let m = album.commit(&album.upload().await, &["sora"]).await;
    for _ in 0..200 {
        if album.photos() == [at("そら", &m)] {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    panic!("still at {:?}", album.photos());
}

#[tokio::test]
async fn a_drive_error_blocks_neither_the_post_nor_playback() {
    let album = Album::new().await;
    let upload = album.upload().await;
    album.drive.lock().fault = Some(Fault::Refuse);
    let m = album.commit(&upload, &["sora", "taro"]).await;
    album.sync().await;
    assert!(album.photos()[0].starts_with("おもひでぽろぽろ/アプリ用データ/投稿前/"));
    assert!(album.plays(&m).await);

    album.drive.lock().fault = None;
    album.sync().await;
    let link = format!("{} -> {}", at("そら", &m), at("たろう", &m));
    assert_eq!(album.photos(), [link, at("たろう", &m)]);
}

#[tokio::test]
async fn a_lost_answer_leaves_no_duplicates() {
    let album = Album::new().await;
    let upload = album.upload().await;
    let m = album.commit(&upload, &["sora", "taro"]).await;
    album.drive.lock().fault = Some(Fault::LoseAnswer);
    // Every pass gets one step further, with its answer lost.
    for _ in 0..10 {
        album.sync().await;
    }
    album.drive.lock().fault = None;
    album.sync().await;

    let link = format!("{} -> {}", at("そら", &m), at("たろう", &m));
    assert_eq!(album.photos(), [link, at("たろう", &m)]);
    let mut tree = album.drive.lock().tree();
    let all = tree.len();
    tree.dedup();
    assert_eq!(tree.len(), all);
    assert_eq!(album.stored_photos(), 1);
    album.assert_settled().await;
}

#[tokio::test]
async fn one_file_that_fails_does_not_hold_up_the_rest() {
    let album = Album::new().await;
    let stuck = album.commit(&album.upload().await, &["sora"]).await;
    let stuck_id = {
        let mut drive = album.drive.lock();
        let id = drive
            .nodes
            .iter()
            .find(|(_, n)| n.mime == "image/jpeg")
            .unwrap()
            .0
            .clone();
        drive.broken.push(id.clone());
        id
    };
    let m = album.post(&["taro"]).await;
    assert!(album.photos().contains(&at("たろう", &m)));

    album.drive.lock().broken.clear();
    album.sync().await;
    assert_eq!(album.drive.lock().path(&stuck_id), at("そら", &stuck));
}

#[tokio::test]
async fn uploads_at_the_same_time_share_one_folder() {
    let album = Album::new().await;
    tokio::join!(album.upload(), album.upload(), album.upload());
    let drive = album.drive.lock();
    let folders: Vec<_> = drive
        .tree()
        .into_iter()
        .filter(|p| p.ends_with('/'))
        .collect();
    assert_eq!(folders.len(), 4, "{folders:?}");
}

#[tokio::test]
async fn renaming_a_person_renames_the_folder() {
    let album = Album::new().await;
    let m = album.post(&["sora"]).await;
    let family =
        parse_members("hanako, owner, はなこ, 見本 花子\nsora, album, そらちゃん, 見本 そら")
            .unwrap();
    db::sync_members(&album.state.db, &family).await.unwrap();

    album.drive.lock().calls.clear();
    album.sync().await;
    assert_eq!(album.photos(), [at("そらちゃん", &m)]);
    let patches = album.drive.lock().calls.clone();
    assert_eq!(
        patches.iter().filter(|c| c.starts_with("PATCH")).count(),
        1,
        "{patches:?}"
    );
}

#[tokio::test]
async fn people_with_the_same_short_name_can_be_told_apart() {
    let album = Album::new().await;
    let family = parse_members(
        "hanako, owner, はなこ, 見本 花子\n\
         ume, album, おばあちゃん, 見本 うめ\nkiku, album, おばあちゃん, 例 きく",
    )
    .unwrap();
    db::sync_members(&album.state.db, &family).await.unwrap();
    let m = album.post(&["kiku"]).await;
    assert_eq!(album.photos(), [at("おばあちゃん（例 きく）", &m)]);
}

#[tokio::test]
async fn changed_tags_move_the_photo_and_its_links() {
    let album = Album::new().await;
    let m = album.post(&["sora", "taro"]).await;

    // Adding someone who comes earlier in the family list leaves the file where it is.
    album
        .sql("INSERT INTO moment_people SELECT id, 'hanako' FROM moments")
        .await;
    album.sync().await;
    let home = at("たろう", &m);
    assert_eq!(
        album.photos(),
        [
            format!("{} -> {home}", at("そら", &m)),
            home.clone(),
            format!("{} -> {home}", at("はなこ", &m)),
        ]
    );

    album
        .sql("DELETE FROM moment_people WHERE member_id IN ('taro', 'hanako')")
        .await;
    album.sync().await;
    assert_eq!(album.photos(), [at("そら", &m)]);
    assert!(album.plays(&m).await);
}

#[tokio::test]
async fn deleting_a_moment_takes_its_file_thumbnail_and_links_along() {
    let album = Album::new().await;
    let m = album.post(&["sora", "taro"]).await;
    album.delete(&m).await;
    album.sync().await;
    assert_eq!(album.drive.lock().files(), [""; 0]);
}

#[tokio::test]
async fn a_delete_that_drive_refused_is_tried_again() {
    let album = Album::new().await;
    let gone = album.post(&["sora", "taro"]).await;
    let kept = album.post(&["sora"]).await;
    album.drive.lock().fault = Some(Fault::Refuse);
    album.delete(&gone).await;
    album.sync().await;

    album.drive.lock().fault = None;
    album.sync().await;
    assert_eq!(album.photos(), [at("そら", &kept)]);
    assert!(album.plays(&kept).await);
}

/// Everything as the version before this one left it, loose at the top of the Drive.
async fn old_layout(album: &Album) -> Vec<Moment> {
    let (sql, moments) = old_files(&mut album.drive.lock());
    album.sql(&sql).await;
    moments
}

/// The files, and the rows that go with them.
fn old_files(drive: &mut FakeDrive) -> (String, Vec<Moment>) {
    // Two uploads at once made the month folder twice.
    let months = [
        drive.add_folder("2026-12", "root"),
        drive.add_folder("2026-12", "root"),
    ];
    let mut moments = Vec::new();
    let mut sql = String::new();
    for (i, people) in [&["sora"][..], &["sora", "taro"]].into_iter().enumerate() {
        let thumbs = drive.add_folder("thumbs", &months[i]);
        let file = drive.add(&format!("u-{i}.jpg"), "image/jpeg", &months[i]);
        let thumb = drive.add(&format!("u-{i}.webp"), "image/webp", &thumbs);
        drive.nodes.get_mut(&file).unwrap().content = "media".into();
        let id = format!("m-{i}aaaaaaa");
        sql += &format!(
            "INSERT INTO uploads (id, member_id, backend, object_key, thumb_object_key, mime_type, media_type, status, created_at)
             VALUES ('u-{i}', 'hanako', 'gdrive', '{file}', '{thumb}', 'image/jpeg', 'photo', 'committed', 1);
             INSERT INTO moments (id, author_id, media_type, title, caption, storage_backend, object_key, thumb_object_key, mime_type, captured_at, created_at)
             VALUES ('{id}', 'hanako', 'photo', '', '', 'gdrive', '{file}', '{thumb}', 'image/jpeg', {EVENING}, 1);"
        );
        for p in people {
            sql += &format!("INSERT INTO moment_people VALUES ('{id}', '{p}');");
        }
        moments.push(Moment {
            file: format!("2026-12-29 2232 {}.jpg", &id[2..8]),
            id,
        });
    }
    // Uploaded but never posted, and one that never reached Drive.
    let unposted = drive.add("u-9.jpg", "image/jpeg", &months[0]);
    sql += &format!(
        "INSERT INTO uploads (id, member_id, backend, object_key, mime_type, media_type, status, created_at) VALUES
           ('u-9', 'hanako', 'gdrive', '{unposted}', 'image/jpeg', 'photo', 'uploaded', unixepoch()),
           ('u-8', 'hanako', 'gdrive', '2026-12/u-8.jpg', 'image/jpeg', 'photo', 'pending', 1);"
    );
    (sql, moments)
}

#[tokio::test]
async fn earlier_uploads_move_into_the_folders_without_being_copied() {
    let album = Album::new().await;
    let moments = old_layout(&album).await;
    // Something of the family's own that the app cannot see is in there too.
    let own = {
        let mut drive = album.drive.lock();
        let month = drive
            .nodes
            .iter()
            .find(|(_, n)| n.name == "2026-12")
            .unwrap()
            .0
            .clone();
        drive.add("mine.pdf", "application/pdf", &month)
    };
    let before: Vec<String> = album.drive.lock().nodes.keys().cloned().collect();

    // Interrupted half way, then again.
    album.drive.lock().fault = Some(Fault::LoseAnswer);
    let _ = album.state.storage.sync_album().await;
    album.drive.lock().fault = None;
    album.sync().await;

    let home = at("たろう", &moments[1]);
    let links = format!("{} -> {home}", at("そら", &moments[1]));
    let drive = album.drive.lock().files();
    assert_eq!(
        drive,
        [
            "2026-12/mine.pdf".to_string(),
            at("そら", &moments[0]),
            links,
            home,
            "おもひでぽろぽろ/アプリ用データ/サムネイル/u-0.webp".into(),
            "おもひでぽろぽろ/アプリ用データ/サムネイル/u-1.webp".into(),
            "おもひでぽろぽろ/アプリ用データ/投稿前/u-9.jpg".into(),
        ]
    );
    let after = album.drive.lock().nodes.clone();
    assert!(before.iter().all(|id| after.contains_key(id)));
    assert!(after.contains_key(&own));
    for m in &moments {
        assert!(album.plays(m).await);
    }
    album.assert_settled().await;
    // The two photos and the one not posted, one of them with two people in it.
    assert_eq!(album.stored_photos(), 3);
}

#[tokio::test]
async fn a_folder_in_the_trash_is_replaced_for_new_photos() {
    let album = Album::new().await;
    let old = album.post(&["sora"]).await;
    {
        let mut drive = album.drive.lock();
        let folder = drive.id_at("おもひでぽろぽろ/そら");
        drive.nodes.get_mut(&folder).unwrap().trashed = true;
    }
    let new = album.post(&["sora"]).await;
    // The trashed photo is left in the trash.
    assert_eq!(album.photos(), [at("そら", &new)]);
    assert!(album.plays(&old).await);

    {
        let mut drive = album.drive.lock();
        let top = drive
            .nodes
            .values_mut()
            .find(|n| n.name == "おもひでぽろぽろ")
            .unwrap();
        top.trashed = true;
    }
    let newest = album.post(&["sora"]).await;
    assert_eq!(album.photos(), [at("そら", &newest)]);
}

#[tokio::test]
async fn what_someone_moved_or_renamed_in_drive_stays_that_way() {
    let album = Album::new().await;
    let m = album.post(&["sora"]).await;
    {
        let mut drive = album.drive.lock();
        let photo = drive.id_at(&at("そら", &m));
        let folder = drive.add_folder("お気に入り", "root");
        let node = drive.nodes.get_mut(&photo).unwrap();
        node.parent = folder;
        node.name = "運動会.jpg".into();
        let top = drive.id_at("おもひでぽろぽろ");
        drive.nodes.get_mut(&top).unwrap().name = "アルバム".into();
    }
    let other = album.post(&["sora"]).await;
    assert_eq!(
        album.photos(),
        [
            "お気に入り/運動会.jpg".to_string(),
            format!("アルバム/そら/2026-12/{}", other.file),
        ]
    );
}

#[tokio::test]
async fn a_photo_put_in_the_trash_is_not_pulled_out_of_it() {
    let album = Album::new().await;
    album.commit(&album.upload().await, &["sora", "taro"]).await;
    let unposted = "おもひでぽろぽろ/アプリ用データ/投稿前";
    {
        let mut drive = album.drive.lock();
        let photo = drive.nodes.values_mut().find(|n| n.mime == "image/jpeg");
        photo.unwrap().trashed = true;
    }
    album.sync().await;
    let drive = album.drive.lock();
    let (id, _) = drive
        .nodes
        .iter()
        .find(|(_, n)| n.mime == "image/jpeg")
        .unwrap();
    assert!(drive.path(id).starts_with(unposted));
    assert_eq!(
        drive.files().len(),
        1,
        "only the thumbnail: {:?}",
        drive.files()
    );
}
