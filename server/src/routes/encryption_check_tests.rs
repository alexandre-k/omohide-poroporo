//! The check of the encryption, above all that it says no when it should.

use axum::{
    body::{Body, Bytes},
    http::StatusCode,
};
use chrono::{TimeDelta, Utc};
use serde_json::{Value, json};
use sqlx::{Connection, SqliteConnection};

use super::{
    encryption_tests::{Album, page_encrypts},
    test_app::{call, json_of, request, session_cookie},
    test_drive::{Fault, md5},
};
use crate::{
    backup::{self, BackupStore},
    encryption::{
        Keyring,
        pieces::PIECE,
        tests::{TEST_KEY, content, new_key},
    },
};

impl Album {
    async fn start_check(&self, everything: bool) -> Value {
        let start = json!({ "everything": everything });
        json_of(self.post("/api/encryption/check", start).await).await
    }

    async fn report(&self) -> Value {
        let req = request("GET", "/api/encryption/check", &self.cookie);
        json_of(call(&self.app, req, Body::empty()).await).await
    }

    /// A whole check. It must leave everything in Drive as it is.
    async fn check(&self, everything: bool) -> Value {
        let state = |album: &Album| {
            let drive = album.drive.lock();
            let nodes = drive.nodes.iter();
            nodes
                .map(|(id, n)| (id.clone(), n.name.clone(), n.content.clone(), n.trashed))
                .collect::<Vec<_>>()
        };
        let before = state(self);
        self.drive.lock().calls.clear();
        self.start_check(everything).await;
        self.encryption().run_check().await.unwrap();
        assert_eq!(state(self), before);
        let changes = |call: &String| !call.starts_with("GET ");
        assert!(!self.drive.lock().calls.iter().any(changes));
        let report = self.report().await;
        assert!(report["finished_at"].is_i64() && report["waiting"] == false);
        report
    }

    async fn file_of(&self, moment: &str) -> String {
        let id = sqlx::query_scalar("SELECT object_key FROM moments WHERE id = ?");
        id.bind(moment).fetch_one(&self.state.db).await.unwrap()
    }

    fn set_content(&self, id: &str, content: impl Into<Bytes>) {
        self.drive.lock().nodes.get_mut(id).unwrap().content = content.into();
    }

    fn content_of(&self, id: &str) -> Bytes {
        self.drive.lock().nodes[id].content.clone()
    }

    fn id_of(&self, name: &str) -> String {
        let drive = self.drive.lock();
        let mut found = drive.nodes.iter().filter(|(_, n)| n.name.starts_with(name));
        let (id, _) = found.next().unwrap();
        assert!(found.next().is_none(), "two of {name}");
        id.clone()
    }

    fn backups(&self) -> &dyn BackupStore {
        self.state.storage.backup_store().unwrap()
    }

    /// Runs the nightly backup of the day this many days ago.
    async fn back_up(&self, days_ago: i64) {
        let day = backup::backup_day(Utc::now()) - TimeDelta::days(days_ago);
        backup::run(&self.state.db, self.backups(), day)
            .await
            .unwrap();
    }

    async fn sql(&self, sql: &str) {
        sqlx::query(sql).execute(&self.state.db).await.unwrap();
    }

    /// Posts what the page encrypted and sent to Drive by itself.
    async fn send_from_page(&self, video: &[u8]) -> String {
        let init = self.init(video.len(), true).await;
        let sealed = page_encrypts(&init, video).await;
        let url = &init["media"]["upload_url"];
        assert_eq!(self.send(url, &sealed, 0, sealed.len()).await, 200);
        let posted = self.commit_with(&init, json!([]), md5(video).into()).await;
        let moment = json_of(posted).await;
        moment["id"].as_str().unwrap().to_string()
    }
}

#[tokio::test]
async fn an_album_in_order_gets_four_times_yes() {
    let album = Album::new().await;
    let older = album.add(b"from before", "preview", json!([])).await;
    album.change(json!({ "enabled": true })).await;
    album.settle().await;
    let from_page = album.send_from_page(&content(2 * PIECE)).await;
    album
        .add(&content(3 * PIECE + 5), "preview", json!([]))
        .await;
    album
        .sql("UPDATE moments SET created_at = created_at - 200000")
        .await;
    album.back_up(0).await;

    for everything in [false, true] {
        let report = album.check(everything).await;
        assert_eq!(report["everything"], everything);
        assert_eq!(
            (&report["keys"], &report["backup"]),
            (&json!("ok"), &json!("ok"))
        );
        assert_eq!(
            report["files"],
            json!({ "total": 3, "left": 0, "same": 3, "opens": 0, "not_encrypted": 0,
                    "unread": 0, "bad": 0, "bad_files": [] })
        );
    }

    // Nothing to compare with is said, and never taken for the same.
    let (older, from_page) = (album.file_of(&older).await, album.file_of(&from_page).await);
    album
        .sql(&format!(
            "UPDATE drive_encrypted_files SET md5 = NULL WHERE drive_id IN ('{older}', '{from_page}')"
        ))
        .await;
    let files = &album.check(true).await["files"];
    assert_eq!((&files["same"], &files["opens"]), (&json!(1), &json!(2)));
}

#[tokio::test]
async fn it_finds_every_kind_of_damage() {
    let album = Album::encrypted().await;
    let video = content(3 * PIECE);
    let moment = album.add(&video, "preview", json!([])).await;
    let other = album
        .add(&content(3 * PIECE - 1), "preview", json!([]))
        .await;
    let id = album.file_of(&moment).await;
    let good = album.content_of(&id);
    let header = good.len() - 3 * (PIECE + 16);
    let flipped = |at: usize| {
        let mut bytes = good.to_vec();
        bytes[at] ^= 1;
        bytes
    };
    let stranger = {
        let seal = Keyring::parse(&new_key()).unwrap().seal().unwrap();
        let body =
            futures_util::stream::iter([Ok::<_, std::io::Error>(Bytes::from(video.clone()))]);
        use futures_util::TryStreamExt;
        let parts: Vec<Bytes> = crate::encryption::pieces::seal(&seal, body)
            .try_collect()
            .await
            .unwrap();
        parts.concat()
    };
    let other_file = album.content_of(&album.file_of(&other).await).to_vec();
    for (what, stored, found) in [
        (
            "a bit in the middle",
            flipped(header + PIECE + 100),
            "damaged",
        ),
        ("a bit at the end", flipped(good.len() - 1), "damaged"),
        // Not even the right key can tell whose file it was.
        ("a bit in the header", flipped(60), "other_file"),
        ("half of it", good[..good.len() / 2].to_vec(), "damaged"),
        (
            "without its last piece",
            good[..good.len() - PIECE - 16].to_vec(),
            "damaged",
        ),
        (
            "something behind it",
            [&good[..], b"more"].concat(),
            "damaged",
        ),
        ("nothing", Vec::new(), "damaged"),
        ("no encrypted file", video.clone(), "damaged"),
        ("another photo of the album", other_file, "other_file"),
        ("a file with another key", stranger, "other_file"),
    ] {
        album.set_content(&id, stored);
        let files = &album.check(true).await["files"];
        assert_eq!(
            (&files["bad"], &files["same"]),
            (&json!(1), &json!(1)),
            "{what}"
        );
        let bad = &files["bad_files"][0];
        assert_eq!(
            (&bad["moment_id"], &bad["found"]),
            (&json!(moment), &json!(found)),
            "{what}"
        );
        assert_eq!(bad["media_type"], "video");
    }
    album.set_content(&id, good);

    // It opens, but is not what the phone had.
    let known: String =
        sqlx::query_scalar("SELECT md5 FROM drive_encrypted_files WHERE drive_id = ?")
            .bind(&id)
            .fetch_one(&album.state.db)
            .await
            .unwrap();
    assert_eq!(known, md5(&video));
    album
        .sql(&format!(
            "UPDATE drive_encrypted_files SET md5 = '{}' WHERE drive_id = '{id}'",
            md5(b"original")
        ))
        .await;
    assert_eq!(
        album.check(true).await["files"]["bad_files"][0]["found"],
        "differs"
    );
    album
        .sql(&format!("UPDATE drive_encrypted_files SET md5 = '{known}', size_bytes = 7 WHERE drive_id = '{id}'"))
        .await;
    assert_eq!(
        album.check(true).await["files"]["bad_files"][0]["found"],
        "differs"
    );

    album.drive.lock().nodes.get_mut(&id).unwrap().trashed = true;
    assert_eq!(
        album.check(true).await["files"]["bad_files"][0]["found"],
        "in_trash"
    );
    album.drive.lock().nodes.remove(&id);
    assert_eq!(
        album.check(true).await["files"]["bad_files"][0]["found"],
        "missing"
    );
}

#[tokio::test]
async fn it_says_what_is_wrong_with_the_keys() {
    let album = Album::encrypted().await;
    album.add(b"video", "preview", json!([])).await;
    assert_eq!(album.check(false).await["keys"], "ok");
    let id = album.id_of("album-keys");
    let good = album.content_of(&id);
    let owner = Keyring::parse(TEST_KEY).unwrap();
    let stranger = Keyring::parse(&new_key()).unwrap();
    let lacks_one = owner.lock(&stranger).unwrap();
    for (what, stored, found) in [
        (
            "cut short",
            good[..good.len() - 1].to_vec(),
            "does_not_open",
        ),
        (
            "locked with another key",
            stranger.lock(&owner).unwrap(),
            "does_not_open",
        ),
        ("other keys in it", lacks_one, "incomplete"),
    ] {
        album.set_content(&id, stored);
        let report = album.check(false).await;
        assert_eq!(report["keys"], found, "{what}");
        // The photos are looked at all the same, with the keys that this server has.
        assert_eq!(report["files"]["same"], 1, "{what}");
    }
    album.drive.lock().nodes.remove(&id);
    assert_eq!(album.check(false).await["keys"], "missing");

    let album = Album::encrypted().await;
    album.add(b"video", "preview", json!([])).await;
    album
        .sql("UPDATE drive_album_keys SET locked = X'00'")
        .await;
    assert_eq!(album.check(false).await["keys"], "database_differs");
}

#[tokio::test]
async fn a_backup_must_be_new_whole_and_enough_for_a_restore() {
    let album = Album::encrypted().await;
    album.add(b"video 1", "preview", json!([])).await;
    album
        .sql("UPDATE moments SET created_at = created_at - 200000")
        .await;
    assert_eq!(album.check(false).await["backup"], "missing");
    album.back_up(3).await;
    let report = album.check(false).await;
    assert_eq!(report["backup"], "old");
    let day = backup::backup_day(Utc::now()) - TimeDelta::days(3);
    assert_eq!(report["backup_day"], day.to_string());
    album.back_up(1).await;
    assert_eq!(album.check(false).await["backup"], "ok");

    let day = backup::backup_day(Utc::now()) - TimeDelta::days(1);
    let id = album.id_of(&format!("omohide-{day}"));
    let good = album.content_of(&id);
    let mut flipped = good.to_vec();
    flipped[good.len() / 2] ^= 1;
    let stranger = Keyring::parse(&new_key()).unwrap();
    for (what, stored, found) in [
        ("changed", flipped, "damaged"),
        ("cut short", good[..good.len() - 1].to_vec(), "damaged"),
        (
            "another key",
            stranger.lock(&stranger).unwrap(),
            "does_not_open",
        ),
        (
            "no database",
            {
                let keys = album.content_of(&album.id_of("album-keys"));
                // Opens only with the owner's key, so the album's own cannot be what opens it.
                keys.to_vec()
            },
            "does_not_open",
        ),
    ] {
        album.set_content(&id, stored);
        assert_eq!(album.check(false).await["backup"], found, "{what}");
    }
    album.set_content(&id, good.clone());

    // Ordinary databases under the name of an ordinary copy, to try what may be in them.
    album.drive.lock().nodes.get_mut(&id).unwrap().name = format!("omohide-{day}.db");
    let path = std::env::temp_dir().join(format!("omohide-{}.db", uuid::Uuid::new_v4()));
    for (what, change, found) in [
        ("as it is", "SELECT 1", "ok"),
        ("without a post", "DELETE FROM moments", "incomplete"),
        (
            "without the keys of files",
            "DELETE FROM drive_encrypted_files",
            "incomplete",
        ),
        (
            "without an owner",
            "UPDATE members SET role = 'member'",
            "incomplete",
        ),
        (
            "a key that nobody has",
            "UPDATE drive_encrypted_files SET recipient = 'age1x'",
            "incomplete",
        ),
        (
            "no album at all",
            "DROP TABLE moment_people; DROP TABLE moments",
            "damaged",
        ),
    ] {
        sqlx::query("VACUUM INTO ?")
            .bind(path.to_str().unwrap())
            .execute(&album.state.db)
            .await
            .unwrap();
        let mut copy = SqliteConnection::connect(&format!("sqlite://{}", path.display()))
            .await
            .unwrap();
        sqlx::raw_sql("PRAGMA foreign_keys = OFF")
            .execute(&mut copy)
            .await
            .unwrap();
        sqlx::raw_sql(change).execute(&mut copy).await.unwrap();
        copy.close().await.unwrap();
        album.set_content(&id, std::fs::read(&path).unwrap());
        std::fs::remove_file(&path).unwrap();
        assert_eq!(album.check(false).await["backup"], found, "{what}");
    }
    let mut torn = std::fs::read(album.state.db.connect_options().get_filename()).unwrap();
    torn.truncate(torn.len() / 2);
    album.set_content(&id, torn);
    assert_eq!(album.check(false).await["backup"], "damaged");
}

#[tokio::test]
async fn it_says_something_useful_before_everything_is_encrypted() {
    let album = Album::new().await;
    assert_eq!(album.report().await, Value::Null);
    let first = album.add(b"video 1", "preview", json!([])).await;
    album.add(b"video 2", "preview", json!([])).await;
    album
        .sql("UPDATE moments SET created_at = created_at - 200000")
        .await;
    album.back_up(0).await;
    let report = album.check(true).await;
    assert_eq!(
        (&report["keys"], &report["backup"]),
        (&json!("not_used"), &json!("ok"))
    );
    assert_eq!(report["files"]["not_encrypted"], 2);
    assert_eq!(album.check(false).await["files"]["total"], 0);

    // Halfway: Drive gives up on the second one.
    album.change(json!({ "enabled": true })).await;
    let file = album.file_of(&first).await;
    album.drive.lock().broken.push(file.clone());
    album.encryption().convert().await.unwrap_err();
    album.drive.lock().broken.clear();
    let report = album.check(true).await;
    assert_eq!(
        (&report["keys"], &report["backup"]),
        (&json!("ok"), &json!("ok"))
    );
    assert_eq!(
        (&report["files"]["same"], &report["files"]["not_encrypted"]),
        (&json!(1), &json!(1))
    );
}

#[tokio::test]
async fn it_goes_on_after_trouble_and_a_restart() {
    let mut album = Album::encrypted().await;
    let first = album.add(b"video 1", "preview", json!([])).await;
    let second = album.add(b"video 2", "preview", json!([])).await;
    let third = album.add(b"video 3", "preview", json!([])).await;
    let (first, second) = (album.file_of(&first).await, album.file_of(&second).await);

    album.drive.lock().broken.push(second.clone());
    assert_eq!(album.start_check(true).await["files"]["left"], 3);
    album.encryption().run_check().await.unwrap_err();
    let report = album.report().await;
    assert_eq!(
        (&report["waiting"], &report["finished_at"]),
        (&json!(true), &Value::Null)
    );
    assert_eq!(report["files"]["bad"], 0);

    // After the restart one of them never arrives, and one is deleted before its turn.
    album.drive.lock().broken.clear();
    album.drive.lock().withheld.push(second);
    let req = request("DELETE", &format!("/api/moments/{third}"), &album.cookie);
    json_of(call(&album.app, req, Body::empty()).await).await;
    album = album.restarted(Some(TEST_KEY)).await.unwrap();
    // The first one was looked at and is not read again.
    album.drive.lock().withheld.push(first);
    for _ in 0..2 {
        album.encryption().run_check().await.unwrap_err();
        assert_eq!(album.report().await["files"]["left"], 1);
    }
    album.encryption().run_check().await.unwrap();
    let report = album.report().await;
    assert!(report["finished_at"].is_i64());
    let files = &report["files"];
    assert_eq!(
        (
            &files["total"],
            &files["same"],
            &files["unread"],
            &files["bad"]
        ),
        (&json!(2), &json!(1), &json!(1), &json!(0))
    );

    // With Drive gone it waits and blames nothing.
    album.start_check(true).await;
    album.drive.lock().token_revoked = true;
    album.drive.lock().fault = Some(Fault::Refuse);
    album.encryption().run_check().await.unwrap_err();
    let report = album.report().await;
    assert_eq!(
        (&report["backup"], &report["files"]["bad"]),
        (&Value::Null, &json!(0))
    );
}

#[tokio::test]
async fn it_can_be_stopped_and_only_by_an_owner() {
    let album = Album::encrypted().await;
    album.add(b"video", "preview", json!([])).await;
    album.start_check(true).await;
    let req = request("DELETE", "/api/encryption/check", &album.cookie);
    let report = json_of(call(&album.app, req, Body::empty()).await).await;
    assert!(report["finished_at"].is_i64());
    assert_eq!(report["files"]["left"], 1);
    album.encryption().run_check().await.unwrap();
    assert_eq!(album.report().await["files"]["left"], 1);

    let member = session_cookie(&album.state, Some("taro"), "U2").await;
    for method in ["GET", "POST", "DELETE"] {
        let req = request(method, "/api/encryption/check", &member);
        let body = json!({ "everything": true }).to_string();
        let res = call(&album.app, req, body.into()).await;
        assert_eq!(res.status(), StatusCode::FORBIDDEN, "{method}");
    }
}

/// What someone sees who lost the server: Drive in a folder, the key and the `age` tool.
#[tokio::test]
async fn without_the_album_everything_opens_with_the_age_tool() {
    let installed = std::process::Command::new("age").arg("--version").output();
    if installed.is_err() {
        assert!(std::env::var_os("CI").is_none(), "age is not installed");
        eprintln!("skipped: the age tool is not installed");
        return;
    }
    let album = Album::encrypted().await;
    let video = content(3 * PIECE + 5);
    let moment = album.add(&video, "preview", json!(["sora"])).await;
    let other = album
        .add(&content(2 * PIECE), "preview", json!(["sora"]))
        .await;
    album.back_up(0).await;
    let folder = std::env::temp_dir().join(format!("omohide-{}", uuid::Uuid::new_v4()));
    let key_file = folder.with_extension("key");
    let run = |key: &str| {
        let _ = std::fs::remove_dir_all(&folder);
        let drive = album.drive.lock();
        for (id, node) in &drive.nodes {
            if !node.mime.contains("google-apps") && !drive.is_trashed(id) {
                let path = folder.join(drive.path(id));
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(path, &node.content).unwrap();
            }
        }
        std::fs::write(&key_file, key).unwrap();
        let script = concat!(env!("CARGO_MANIFEST_DIR"), "/../scripts/check_recovery.py");
        let done = std::process::Command::new("python3")
            .args([script, "--key", key_file.to_str().unwrap()])
            .arg(&folder)
            .output()
            .unwrap();
        let said = String::from_utf8([done.stdout, done.stderr].concat()).unwrap();
        assert!(!said.contains("SECRET"), "{said}");
        (done.status.code(), said)
    };

    let (code, said) = run(TEST_KEY);
    assert_eq!(code, Some(0), "{said}");
    // Both videos and their previews.
    assert!(said.contains("4 files opened, each the same"), "{said}");
    assert!(said.contains("the family and 2 posts"), "{said}");

    let (code, said) = run(&new_key());
    assert_eq!(code, Some(1), "{said}");
    assert!(said.contains("your key is not the one"), "{said}");

    let id = album.file_of(&moment).await;
    let good = album.content_of(&id);
    let mut flipped = good.to_vec();
    flipped[good.len() / 2] ^= 1;
    let swapped = album.content_of(&album.file_of(&other).await).to_vec();
    for (stored, expected) in [
        (flipped, "damaged or cut short"),
        (
            good[..good.len() - PIECE - 16].to_vec(),
            "damaged or cut short",
        ),
        (swapped, "another photo is in it"),
    ] {
        album.set_content(&id, stored);
        let (code, said) = run(TEST_KEY);
        assert_eq!(code, Some(1), "{said}");
        assert!(said.contains(expected), "{said}");
    }
    album.set_content(&id, good);

    let keys = album.id_of("album-keys");
    let keys = album.drive.lock().nodes.remove(&keys).unwrap();
    let (code, said) = run(TEST_KEY);
    assert_eq!(code, Some(1), "{said}");
    assert!(said.contains("album-keys.age is not in"), "{said}");
    album.drive.lock().nodes.insert("keys".into(), keys);

    let backup = album.id_of("omohide-");
    let damaged = album.content_of(&backup).slice(..5000);
    album.set_content(&backup, damaged);
    let (code, said) = run(TEST_KEY);
    assert_eq!(code, Some(1), "{said}");
    assert!(said.contains("Download it again, or try"), "{said}");
    std::fs::remove_dir_all(&folder).unwrap();
    std::fs::remove_file(&key_file).unwrap();
}
