//! Editing and deleting what people made: who may, what goes along, and what stays.

use axum::{
    body::Body,
    http::{StatusCode, header},
};
use serde_json::{Value, json};

use super::{
    album_folder_tests::{Album, Moment, at},
    test_app::{call, json_of, request, session_cookie, text_of},
    test_drive::Fault,
};

const HANAKO_OWNER: &str = "hanako";
const TARO_MEMBER: &str = "taro";

/// Posts, as someone other than the owner that `Album` is signed in as.
async fn post_as(album: &mut Album, who: &str, people: &[&str]) -> Moment {
    let owner = album.cookie.clone();
    album.cookie = cookie_of(album, who).await;
    let moment = album.post(people).await;
    album.cookie = owner;
    moment
}

async fn cookie_of(album: &Album, who: &str) -> String {
    session_cookie(&album.state, Some(who), &format!("U-{who}")).await
}

async fn send(album: &Album, cookie: &str, method: &str, uri: &str, body: Value) -> StatusCode {
    let body = Body::from(body.to_string());
    call(&album.app, request(method, uri, cookie), body)
        .await
        .status()
}

async fn delete(album: &Album, cookie: &str, uri: &str) -> StatusCode {
    send(album, cookie, "DELETE", uri, Value::Null).await
}

async fn get(album: &Album, uri: &str) -> Value {
    json_of(
        call(
            &album.app,
            request("GET", uri, &album.cookie),
            Body::empty(),
        )
        .await,
    )
    .await
}

async fn edit(album: &Album, moment: &Moment, change: Value) -> Value {
    let uri = format!("/api/moments/{}", moment.id);
    let req = request("PATCH", &uri, &album.cookie);
    json_of(call(&album.app, req, Body::from(change.to_string())).await).await
}

async fn share(album: &Album, cookie: &str, scope: &str, targets: &[&str]) -> String {
    let body = json!({ "scope": scope, "target_ids": targets }).to_string();
    let res = call(
        &album.app,
        request("POST", "/api/shares", cookie),
        body.into(),
    );
    json_of(res.await).await["token"]
        .as_str()
        .unwrap()
        .to_string()
}

/// What someone outside the family gets for a share link.
async fn open_link(album: &Album, token: &str) -> StatusCode {
    let visitor = session_cookie(&album.state, None, "U-visitor").await;
    let req = request("GET", &format!("/api/s/{token}"), &visitor);
    call(&album.app, req, Body::empty()).await.status()
}

async fn notice(album: &Album, moment: &Moment, author: &str, label: &str) {
    album
        .sql(&format!(
            "INSERT INTO notifications (id, moment_id, author_id, target_label, media_label, created_at)
             VALUES ('n-{0}', '{0}', '{author}', '{label}', '写真', 1)",
            moment.id
        ))
        .await;
}

async fn ids(album: &Album) -> Vec<String> {
    let mut ids: Vec<String> = sqlx::query_scalar("SELECT id FROM moments")
        .fetch_all(&album.state.db)
        .await
        .unwrap();
    ids.sort();
    ids
}

fn sorted(moments: &[&Moment]) -> Vec<String> {
    let mut ids: Vec<String> = moments.iter().map(|m| m.id.clone()).collect();
    ids.sort();
    ids
}

/// The names of the files in Drive's trash.
fn trash(album: &Album) -> Vec<String> {
    let drive = album.drive.lock();
    let trashed = drive.nodes.values().filter(|n| n.trashed);
    let mut names: Vec<String> = trashed.map(|n| n.name.clone()).collect();
    names.sort();
    names
}

async fn waiting(album: &Album) -> i64 {
    sqlx::query_scalar("SELECT COUNT(*) FROM drive_pending_deletes")
        .fetch_one(&album.state.db)
        .await
        .unwrap()
}

// Who may

#[tokio::test]
async fn only_the_author_or_an_owner_changes_a_post() {
    let mut album = Album::new().await;
    let by_owner = album.post(&["sora"]).await;
    let by_taro = post_as(&mut album, TARO_MEMBER, &["sora"]).await;
    let taro = cookie_of(&album, TARO_MEMBER).await;
    let stranger = session_cookie(&album.state, None, "U-stranger").await;
    let change = json!({ "caption": "変更" });

    let others = format!("/api/moments/{}", by_owner.id);
    for (who, expected) in [
        ("", StatusCode::UNAUTHORIZED),
        (stranger.as_str(), StatusCode::FORBIDDEN),
        (taro.as_str(), StatusCode::FORBIDDEN),
    ] {
        assert_eq!(delete(&album, who, &others).await, expected);
        let edited = send(&album, who, "PATCH", &others, change.clone()).await;
        assert_eq!(edited, expected);
    }
    assert_eq!(ids(&album).await, sorted(&[&by_owner, &by_taro]));
    assert_eq!(
        get(&album, "/api/moments").await["moments"][0]["caption"],
        ""
    );

    let own = format!("/api/moments/{}", by_taro.id);
    let edited = send(&album, &taro, "PATCH", &own, change.clone()).await;
    assert_eq!(edited, StatusCode::OK);
    let edited = send(&album, &album.cookie, "PATCH", &own, change).await;
    assert_eq!(edited, StatusCode::OK);
    assert_eq!(delete(&album, &taro, &own).await, StatusCode::OK);
    assert_eq!(delete(&album, &taro, &own).await, StatusCode::NOT_FOUND);
    assert_eq!(ids(&album).await, sorted(&[&by_owner]));
}

#[tokio::test]
async fn an_owner_deletes_what_someone_else_posted() {
    let mut album = Album::new().await;
    let by_taro = post_as(&mut album, TARO_MEMBER, &["sora"]).await;
    album.delete(&by_taro).await;
    assert!(ids(&album).await.is_empty());
}

#[tokio::test]
async fn only_an_owner_deletes_an_album_even_their_own() {
    let mut album = Album::new().await;
    let m = post_as(&mut album, TARO_MEMBER, &[TARO_MEMBER]).await;
    let taro = cookie_of(&album, TARO_MEMBER).await;
    let version = version_of(&album, TARO_MEMBER).await;
    for cookie in ["", taro.as_str()] {
        let uri = format!("/api/albums/taro?version={version}");
        let refused = [
            StatusCode::UNAUTHORIZED,
            StatusCode::FORBIDDEN,
            StatusCode::NOT_FOUND,
        ];
        assert!(refused.contains(&delete(&album, cookie, &uri).await));
        let preview = request("GET", "/api/albums/taro/deletion", cookie);
        let preview = call(&album.app, preview, Body::empty()).await;
        assert!(refused.contains(&preview.status()));
    }
    assert_eq!(ids(&album).await, sorted(&[&m]));
}

// Photos

#[tokio::test]
async fn a_deleted_photo_can_be_got_back_from_the_trash_and_nothing_else_is_in_there() {
    let album = Album::new().await;
    let m = album.post(&["sora", "taro"]).await;
    let kept = album.post(&["sora"]).await;
    notice(&album, &m, HANAKO_OWNER, "そら").await;
    album.delete(&m).await;
    album.sync().await;

    assert_eq!(album.photos(), [at("そら", &kept)]);
    assert_eq!(trash(&album), std::slice::from_ref(&m.file));
    let content = album
        .drive
        .lock()
        .nodes
        .values()
        .find(|n| n.trashed)
        .cloned();
    assert_eq!(content.unwrap().content, "media");
    assert_eq!(get(&album, "/api/notifications").await, json!([]));
    assert!(!album.plays(&m).await);
    assert!(album.plays(&kept).await);
    album.assert_settled().await;
}

#[tokio::test]
async fn a_photo_taken_out_of_the_trash_by_hand_is_left_alone() {
    let album = Album::new().await;
    let m = album.post(&["sora"]).await;
    album.delete(&m).await;
    album.sync().await;
    for node in album.drive.lock().nodes.values_mut() {
        node.trashed = false;
    }
    album.sync().await;
    assert_eq!(album.photos(), [at("そら", &m)]);
    album.assert_settled().await;
}

#[tokio::test]
async fn a_drive_error_only_delays_the_trash() {
    for fault in [Fault::Refuse, Fault::LoseAnswer] {
        let album = Album::new().await;
        let m = album.post(&["sora", "taro"]).await;
        album.drive.lock().fault = Some(fault);
        album.delete(&m).await;
        // Gone for the family at once, whatever Drive says.
        assert_eq!(get(&album, "/api/moments").await["moments"], json!([]));
        album.sync().await;
        assert!(waiting(&album).await > 0);

        // The server restarts before Drive is back.
        album.drive.lock().fault = None;
        use crate::storage::StorageProvider;
        album.restarted().sync_album().await.unwrap();
        assert_eq!(album.drive.lock().files(), [""; 0]);
        assert_eq!(waiting(&album).await, 0);
        assert_eq!(album.stored_photos(), 1, "still in the trash");
        album.assert_settled().await;
    }
}

#[tokio::test]
async fn a_photo_the_family_already_removed_in_drive_deletes_cleanly() {
    let album = Album::new().await;
    let m = album.post(&["sora"]).await;
    album
        .drive
        .lock()
        .nodes
        .retain(|_, n| n.mime != "image/jpeg");
    album.delete(&m).await;
    album.sync().await;
    assert_eq!(waiting(&album).await, 0);
    album.assert_settled().await;
}

// Albums

async fn version_of(album: &Album, person: &str) -> String {
    let preview = get(album, &format!("/api/albums/{person}/deletion")).await;
    preview["version"].as_str().unwrap().to_string()
}

#[tokio::test]
async fn deleting_an_album_keeps_the_photos_other_people_are_in() {
    let mut album = Album::new().await;
    let alone = album.post(&["sora"]).await;
    let by_taro = post_as(&mut album, TARO_MEMBER, &["sora"]).await;
    let together = album.post(&["sora", "taro"]).await;
    let others = album.post(&["taro"]).await;
    notice(&album, &together, HANAKO_OWNER, "そらとたろう").await;
    album
        .sql(&format!(
            "UPDATE moments SET media_type = 'video' WHERE id = '{}'",
            by_taro.id
        ))
        .await;
    let link = share(&album, &album.cookie, "album", &["sora"]).await;
    let other_link = share(&album, &album.cookie, "album", &["taro"]).await;

    let preview = get(&album, "/api/albums/sora/deletion").await;
    let version = preview["version"].as_str().unwrap();
    assert_eq!(
        preview,
        json!({ "photos": 1, "videos": 1, "kept": 1, "share_links": 1, "version": version })
    );
    let uri = format!("/api/albums/sora?version={version}");
    assert_eq!(delete(&album, &album.cookie, &uri).await, StatusCode::OK);
    album.sync().await;

    assert_eq!(ids(&album).await, sorted(&[&together, &others]));
    let mut expected = [at("たろう", &together), at("たろう", &others)];
    expected.sort();
    assert_eq!(album.photos(), expected);
    let mut in_trash = [alone.file.clone(), by_taro.file.clone()];
    in_trash.sort();
    assert_eq!(trash(&album), in_trash);
    assert!(album.plays(&together).await);
    assert_eq!(get(&album, "/api/albums/sora").await["moments"], json!([]));
    let news = get(&album, "/api/notifications").await;
    assert_eq!(news[0]["target_label"], "たろう");
    assert_eq!(open_link(&album, &link).await, StatusCode::FORBIDDEN);
    assert_eq!(open_link(&album, &other_link).await, StatusCode::OK);

    // The person is still there, and the next photo of them starts the album again.
    let new = album.post(&["sora"]).await;
    assert!(album.photos().contains(&at("そら", &new)));
    album.assert_settled().await;
}

#[tokio::test]
async fn the_file_moves_on_when_it_was_stored_in_the_deleted_album() {
    let album = Album::new().await;
    // Taro comes first in the family list, so the file is with him.
    let m = album.post(&["sora", "taro"]).await;
    let version = version_of(&album, "taro").await;
    let uri = format!("/api/albums/taro?version={version}");
    assert_eq!(delete(&album, &album.cookie, &uri).await, StatusCode::OK);
    album.sync().await;
    assert_eq!(album.photos(), [at("そら", &m)]);
    assert!(album.plays(&m).await);
}

#[tokio::test]
async fn an_album_that_changed_after_the_question_is_not_deleted() {
    let album = Album::new().await;
    let first = album.post(&["sora"]).await;
    let seen = version_of(&album, "sora").await;
    let uri = format!("/api/albums/sora?version={seen}");

    // Someone adds a photo, tags another person, or shares the album meanwhile.
    let second = album.post(&["sora"]).await;
    assert_eq!(
        delete(&album, &album.cookie, &uri).await,
        StatusCode::CONFLICT
    );
    album.delete(&second).await;
    assert_eq!(version_of(&album, "sora").await, seen);
    edit(&album, &first, json!({ "people": ["sora", "taro"] })).await;
    assert_eq!(
        delete(&album, &album.cookie, &uri).await,
        StatusCode::CONFLICT
    );
    edit(&album, &first, json!({ "people": ["sora"] })).await;
    share(&album, &album.cookie, "album", &["sora"]).await;
    assert_eq!(
        delete(&album, &album.cookie, &uri).await,
        StatusCode::CONFLICT
    );
    // Or the version is missing, as with a request made by hand.
    let bare = delete(&album, &album.cookie, "/api/albums/sora").await;
    assert_eq!(bare, StatusCode::BAD_REQUEST);
    assert_eq!(ids(&album).await, sorted(&[&first]));
}

#[tokio::test]
async fn a_photo_with_someone_who_left_the_family_list_is_kept() {
    let album = Album::new().await;
    let m = album.post(&["sora", "taro"]).await;
    album
        .sql("UPDATE members SET retired = 1 WHERE id = 'taro'")
        .await;
    let preview = get(&album, "/api/albums/sora/deletion").await;
    assert_eq!(
        (&preview["photos"], &preview["kept"]),
        (&json!(0), &json!(1))
    );
    let gone = call(
        &album.app,
        request("GET", "/api/albums/taro/deletion", &album.cookie),
        Body::empty(),
    );
    assert_eq!(gone.await.status(), StatusCode::NOT_FOUND);
    let uri = format!(
        "/api/albums/sora?version={}",
        preview["version"].as_str().unwrap()
    );
    assert_eq!(delete(&album, &album.cookie, &uri).await, StatusCode::OK);
    assert_eq!(ids(&album).await, sorted(&[&m]));
}

// Share links and news

#[tokio::test]
async fn a_deleted_share_link_opens_nothing_and_the_photo_stays() {
    let mut album = Album::new().await;
    let m = post_as(&mut album, TARO_MEMBER, &["sora"]).await;
    // Visitors get only what is really a picture.
    for node in album.drive.lock().nodes.values_mut() {
        node.content = b"\xFF\xD8\xFF\xD9"[..].into();
    }
    let taro = cookie_of(&album, TARO_MEMBER).await;
    let of_owner = share(&album, &album.cookie, "moment", &[&m.id]).await;
    let of_taro = share(&album, &taro, "album", &["sora"]).await;
    let media = |token: &str| format!("/api/media/{}?share={token}", m.id);
    let visitor = session_cookie(&album.state, None, "U-visitor").await;
    let play = async |token: &str| {
        let req = request("GET", &media(token), &visitor).header(header::ACCEPT, "*/*");
        call(&album.app, req, Body::empty()).await.status()
    };
    assert_eq!(play(&of_taro).await, StatusCode::OK);

    // Everyone sees their own links, an owner all of them.
    let list = request("GET", "/api/shares", &taro);
    let list = json_of(call(&album.app, list, Body::empty()).await).await;
    assert_eq!(list.as_array().unwrap().len(), 1);
    assert_eq!(list[0]["token"], of_taro.as_str());
    assert_eq!(list[0]["album_name"], "見本 そら");
    assert_eq!(
        get(&album, "/api/shares").await.as_array().unwrap().len(),
        2
    );

    let uri = format!("/api/shares/{of_owner}");
    assert_eq!(delete(&album, &taro, &uri).await, StatusCode::FORBIDDEN);
    assert_eq!(delete(&album, "", &uri).await, StatusCode::UNAUTHORIZED);
    let uri = format!("/api/shares/{of_taro}");
    assert_eq!(delete(&album, &album.cookie, &uri).await, StatusCode::OK);

    assert_eq!(open_link(&album, &of_taro).await, StatusCode::FORBIDDEN);
    assert_eq!(play(&of_taro).await, StatusCode::FORBIDDEN);
    assert_eq!(play(&of_owner).await, StatusCode::OK);
    let own = request("GET", &format!("/api/media/{}", m.id), &taro);
    let own = call(&album.app, own, Body::empty()).await;
    assert_eq!(own.status(), StatusCode::OK);

    // A link to a photo that is gone opens nothing, so it is not listed.
    album.delete(&m).await;
    assert_eq!(get(&album, "/api/shares").await, json!([]));
}

#[tokio::test]
async fn deleting_a_news_entry_leaves_the_photo() {
    let album = Album::new().await;
    let m = album.post(&["sora"]).await;
    notice(&album, &m, HANAKO_OWNER, "そら").await;
    let taro = cookie_of(&album, TARO_MEMBER).await;
    let uri = format!("/api/notifications/n-{}", m.id);
    assert_eq!(delete(&album, &taro, &uri).await, StatusCode::FORBIDDEN);
    assert_eq!(delete(&album, &album.cookie, &uri).await, StatusCode::OK);
    assert_eq!(get(&album, "/api/notifications").await, json!([]));
    assert!(album.plays(&m).await);
}

/// Has the owner give a heart to a photo of Taro's and comment on it.
async fn react(album: &Album, moment: &Moment) {
    let uri = format!("/api/moments/{}", moment.id);
    let heart = format!("{uri}/heart");
    let sent = send(album, &album.cookie, "PUT", &heart, Value::Null).await;
    assert_eq!(sent, StatusCode::OK);
    let comments = format!("{uri}/comments");
    let comment = json!({ "body": "いいね" });
    let sent = send(album, &album.cookie, "POST", &comments, comment).await;
    assert_eq!(sent, StatusCode::OK);
}

async fn count(album: &Album, table: &str) -> i64 {
    sqlx::query_scalar(&format!("SELECT COUNT(*) FROM {table}"))
        .fetch_one(&album.state.db)
        .await
        .unwrap()
}

#[tokio::test]
async fn only_the_one_it_is_for_deletes_news_of_a_heart_or_comment() {
    let mut album = Album::new().await;
    let m = post_as(&mut album, TARO_MEMBER, &["sora"]).await;
    react(&album, &m).await;
    let news: Vec<String> =
        sqlx::query_scalar("SELECT id FROM notifications WHERE kind IN ('hearts', 'comment')")
            .fetch_all(&album.state.db)
            .await
            .unwrap();
    assert_eq!(news.len(), 2);

    let taro = cookie_of(&album, TARO_MEMBER).await;
    for id in &news {
        let uri = format!("/api/notifications/{id}");
        // The owner caused this news, and still it is not theirs.
        assert_ne!(delete(&album, &album.cookie, &uri).await, StatusCode::OK);
        assert_eq!(delete(&album, &taro, &uri).await, StatusCode::OK);
    }
    assert_eq!(count(&album, "notifications").await, 0);
    let reactions = format!("/api/reactions?moments={}", m.id);
    let kept = get(&album, &reactions).await.to_string();
    assert!(kept.contains("いいね"), "{kept}");
}

#[tokio::test]
async fn an_edit_leaves_news_of_a_heart_or_comment_as_it_is() {
    let mut album = Album::new().await;
    let m = post_as(&mut album, TARO_MEMBER, &["sora"]).await;
    react(&album, &m).await;
    edit(&album, &m, json!({ "people": ["hanako"] })).await;
    let labels: Vec<String> = sqlx::query_scalar(
        "SELECT target_label FROM notifications WHERE kind IN ('hearts', 'comment')",
    )
    .fetch_all(&album.state.db)
    .await
    .unwrap();
    assert_eq!(labels, ["", ""]);
}

// Saving

#[tokio::test]
async fn the_family_saves_the_original_under_its_date_and_a_link_does_not() {
    let album = Album::new().await;
    let m = album.post(&["sora"]).await;
    let token = share(&album, &album.cookie, "moment", &[&m.id]).await;
    let taro = cookie_of(&album, TARO_MEMBER).await;
    let uri = format!("/api/media/{}?download=1", m.id);

    let res = call(&album.app, request("GET", &uri, &taro), Body::empty()).await;
    let expected = format!("attachment; filename=\"{}\"", m.file);
    assert_eq!(res.headers()[header::CONTENT_DISPOSITION], expected);
    assert_eq!(text_of(res).await, "media", "the original, not the preview");

    // A long video arrives in parts.
    let part = request("GET", &uri, &taro).header(header::RANGE, "bytes=0-1");
    let part = call(&album.app, part, Body::empty()).await;
    assert_eq!(part.headers()[header::CONTENT_DISPOSITION], expected);

    // Shown in the page, it is not a download.
    let shown = format!("/api/media/{}", m.id);
    let shown = call(&album.app, request("GET", &shown, &taro), Body::empty()).await;
    assert!(!shown.headers().contains_key(header::CONTENT_DISPOSITION));

    let by_link = format!("{uri}&share={token}");
    let by_link = call(&album.app, request("GET", &by_link, ""), Body::empty()).await;
    assert_eq!(by_link.status(), StatusCode::UNAUTHORIZED);
}

// Edits

#[tokio::test]
async fn an_edit_changes_what_it_names_and_the_file_follows() {
    let album = Album::new().await;
    let m = album.post(&["sora", "taro"]).await;
    notice(&album, &m, HANAKO_OWNER, "そらとたろう").await;

    let edited = edit(&album, &m, json!({ "caption": " 運動会 " })).await;
    assert_eq!(edited["caption"], "運動会");
    assert_eq!(edited["title"], "運動会");
    assert_eq!(edited["people"].as_array().unwrap().len(), 2);
    album.assert_settled().await;

    let guessed = async || -> bool {
        sqlx::query_scalar("SELECT date_is_guess FROM moments")
            .fetch_one(&album.state.db)
            .await
            .unwrap()
    };
    sqlx::query("UPDATE moments SET date_is_guess = 1")
        .execute(&album.state.db)
        .await
        .unwrap();
    edit(&album, &m, json!({ "caption": "運動会" })).await;
    assert!(guessed().await);

    // 2 May 2019, 10:00 in Japan.
    let changed = json!({ "people": ["hanako", "nobody"], "captured_at": 1_556_758_800 });
    let edited = edit(&album, &m, changed).await;
    assert_eq!(edited["people"], json!(["hanako"]));
    assert_eq!(edited["captured_at"], 1_556_758_800);
    assert!(!guessed().await);
    assert_eq!(edited["caption"], "運動会");
    album.sync().await;
    let file = format!(
        "おもひでぽろぽろ/はなこ/2019-05/2019-05-02 1000 {}.jpg",
        &m.id[2..8]
    );
    assert_eq!(album.photos(), [file]);
    assert_eq!(album.stored_photos(), 1);
    assert!(album.plays(&m).await);

    // The entry that is there follows, and nobody gets a new one.
    let news = get(&album, "/api/notifications").await;
    assert_eq!(news.as_array().unwrap().len(), 1);
    assert_eq!(news[0]["target_label"], "はなこ");
}

#[tokio::test]
async fn an_edit_that_makes_no_sense_changes_nothing() {
    let album = Album::new().await;
    let m = album.post(&["sora"]).await;
    let uri = format!("/api/moments/{}", m.id);
    for bad in [
        json!({ "caption": "x", "people": [] }),
        json!({ "caption": "x", "people": ["nobody"] }),
        json!({ "caption": "x", "captured_at": i64::MAX }),
        json!({ "caption": "x", "captured_at": i64::MIN }),
    ] {
        let status = send(&album, &album.cookie, "PATCH", &uri, bad.clone()).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{bad}");
    }
    let moment = &get(&album, "/api/moments").await["moments"][0];
    assert_eq!(moment["caption"], "");
    assert_eq!(moment["people"], json!(["sora"]));
}

#[tokio::test]
async fn an_edit_keeps_the_tag_of_someone_who_left_the_family_list() {
    let album = Album::new().await;
    let m = album.post(&["sora", "taro"]).await;
    album
        .sql("UPDATE members SET retired = 1 WHERE id = 'taro'")
        .await;
    let edited = edit(&album, &m, json!({ "people": ["hanako"] })).await;
    assert_eq!(edited["people"], json!(["hanako"]));
    let tags: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM moment_people WHERE member_id = 'taro'")
            .fetch_one(&album.state.db)
            .await
            .unwrap();
    assert_eq!(tags, 1);
}

#[tokio::test]
async fn errors_say_nothing_about_the_family() {
    let album = Album::new().await;
    let taro = cookie_of(&album, TARO_MEMBER).await;
    let m = album.post(&["sora"]).await;
    let req = request("DELETE", &format!("/api/moments/{}", m.id), &taro);
    let text = text_of(call(&album.app, req, Body::empty()).await).await;
    assert_eq!(text, r#"{"error":"Only author or owner can delete"}"#);
}
