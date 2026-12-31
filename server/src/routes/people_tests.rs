//! Managing the family in the album: who may, what removing somebody ends, and what stays.

use std::sync::Arc;

use async_trait::async_trait;
use axum::{
    Router,
    body::Body,
    http::{Method, StatusCode},
};
use serde_json::{Value, json};
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};

use super::{
    album_folder_tests::{Album, at},
    build_router,
    test_app::{INVITE_CODE, call, json_of, request, session_cookie, test_state, text_of},
};
use crate::{
    db::{self, Claim},
    notify::{MomentCreatedEvent, Notifier, NotifyTargets},
    state::AppState,
};

const PEOPLE: &str = "/api/family/people";

struct Family {
    state: AppState,
    app: Router,
    hanako: String,
    taro: String,
}

impl Family {
    /// Hanako (owner) and Taro (member) have joined, Sora has no login.
    async fn new() -> Self {
        Self::with(test_state("http://unused", None).await).await
    }

    async fn with(state: AppState) -> Self {
        for (id, line_id) in [("hanako", "U-hanako"), ("taro", "U-taro")] {
            let claim = db::claim_member(&state.db, id, line_id, "").await.unwrap();
            assert_eq!(claim, Claim::Done);
        }
        Self {
            hanako: session_cookie(&state, Some("hanako"), "U-hanako").await,
            taro: session_cookie(&state, Some("taro"), "U-taro").await,
            app: build_router(state.clone()),
            state,
        }
    }

    async fn send(
        &self,
        who: &str,
        method: Method,
        uri: &str,
        body: Value,
    ) -> (StatusCode, String) {
        let req = request(method.as_str(), uri, who);
        let res = call(&self.app, req, Body::from(body.to_string())).await;
        (res.status(), text_of(res).await)
    }

    /// As Hanako. Returns the family afterwards.
    async fn change(&self, method: Method, uri: &str, body: Value) -> Value {
        let (status, text) = self.send(&self.hanako, method, uri, body).await;
        assert_eq!(status, StatusCode::OK, "{text}");
        serde_json::from_str(&text).unwrap()
    }

    async fn remove(&self, id: &str) -> Value {
        self.change(Method::DELETE, &format!("{PEOPLE}/{id}"), Value::Null)
            .await
    }

    /// Whether the browser is still in the album.
    async fn is_in(&self, cookie: &str) -> bool {
        let (status, _) = self
            .send(cookie, Method::GET, "/api/family", Value::Null)
            .await;
        status == StatusCode::OK
    }

    async fn count(&self, sql: &str) -> i64 {
        sqlx::query_scalar(sql)
            .fetch_one(&self.state.db)
            .await
            .unwrap()
    }

    async fn sql(&self, sql: &str) {
        sqlx::raw_sql(sql).execute(&self.state.db).await.unwrap();
    }
}

fn names(list: &Value) -> Vec<&str> {
    let list = list.as_array().unwrap();
    list.iter()
        .map(|p| p["short_name"].as_str().unwrap())
        .collect()
}

fn id_of<'a>(people: &'a Value, short_name: &str) -> &'a str {
    let list = people["members"].as_array().unwrap();
    let person = list.iter().find(|p| p["short_name"] == short_name);
    person.unwrap()["id"].as_str().unwrap()
}

fn person(short_name: &str, role: &str) -> Value {
    json!({ "short_name": short_name, "role": role })
}

fn invited(member_id: &str) -> Value {
    json!({ "invite_code": INVITE_CODE, "member_id": member_id })
}

#[tokio::test]
async fn only_an_owner_sees_and_changes_the_list() {
    let family = Family::new().await;
    let stranger = session_cookie(&family.state, None, "U-stranger").await;
    for cookie in ["", &stranger, &family.taro] {
        for (method, uri) in [
            (Method::GET, PEOPLE),
            (Method::POST, PEOPLE),
            (Method::PATCH, "/api/family/people/sora"),
            (Method::DELETE, "/api/family/people/sora"),
            (Method::POST, "/api/family/people/sora/restore"),
        ] {
            let (status, text) = family
                .send(cookie, method.clone(), uri, person("だれか", "member"))
                .await;
            assert!(status.is_client_error(), "{method} {uri}: {text}");
            assert!(!text.contains("そら"));
        }
    }
    let people = family.change(Method::GET, PEOPLE, Value::Null).await;
    assert_eq!(names(&people["members"]), ["そら", "たろう", "はなこ"]);
    let roles = people["members"].as_array().unwrap().iter();
    let roles: Vec<_> = roles.map(|p| (&p["role"], &p["joined"])).collect();
    assert_eq!(
        roles,
        [
            (&json!("album"), &json!(false)),
            (&json!("member"), &json!(true)),
            (&json!("owner"), &json!(true)),
        ]
    );
}

#[tokio::test]
async fn somebody_who_is_added_joins_with_the_code_and_can_become_an_owner() {
    let family = Family::new().await;
    // Everyone with the code could take a name nobody uses yet, so it starts without that right.
    let (status, _) = family
        .send(
            &family.hanako,
            Method::POST,
            PEOPLE,
            person("うめ", "owner"),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let people = family
        .change(
            Method::POST,
            PEOPLE,
            person("  うめ　ばあちゃん ", "member"),
        )
        .await;
    assert_eq!(names(&people["members"])[0], "うめ ばあちゃん");
    let ume = id_of(&people, "うめ ばあちゃん").to_string();
    let uri = format!("{PEOPLE}/{ume}");
    let as_owner = person("うめ", "owner");
    let (status, _) = family
        .send(&family.hanako, Method::PATCH, &uri, as_owner.clone())
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let new = session_cookie(&family.state, None, "U-ume").await;
    let (status, text) = family
        .send(&new, Method::POST, "/api/auth/join", invited(&ume))
        .await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let people = family.change(Method::PATCH, &uri, as_owner).await;
    assert_eq!(people["members"][0]["role"], "owner");
    assert_eq!(people["members"][0]["short_name"], "うめ");
    let (status, _) = family.send(&new, Method::GET, PEOPLE, Value::Null).await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn names_are_needed_and_tell_people_apart() {
    let family = Family::new().await;
    family
        .sql("INSERT INTO comments SELECT 'c', m.id, 'sora', 'x', 1 FROM moments m")
        .await;
    for (name, role, expected) in [
        ("　", "member", StatusCode::BAD_REQUEST),
        ("たろう", "album", StatusCode::CONFLICT),
        (&"あ".repeat(21), "album", StatusCode::BAD_REQUEST),
        ("あ\u{7}", "album", StatusCode::BAD_REQUEST),
    ] {
        let (status, text) = family
            .send(&family.hanako, Method::POST, PEOPLE, person(name, role))
            .await;
        assert_eq!(status, expected, "{name}: {text}");
    }
    // Keeping the name is no clash with oneself, and the full name can go.
    let people = family
        .change(
            Method::PATCH,
            "/api/family/people/taro",
            person("たろう", "member"),
        )
        .await;
    assert_eq!(people["members"][1]["full_name"], "");

    // Somebody who was removed is put back rather than added a second time.
    family.remove("taro").await;
    let (status, text) = family
        .send(
            &family.hanako,
            Method::POST,
            PEOPLE,
            person("たろう", "member"),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert!(text.contains("戻す"), "{text}");
}

#[tokio::test]
async fn a_name_in_kanji_finds_its_place_once_its_reading_is_known() {
    let family = Family::new().await;
    let (hanako, taro) = ("/api/family/people/hanako", "/api/family/people/taro");
    let read = |short_name: &str, role: &str, reading: &str| json!({ "short_name": short_name, "role": role, "reading": reading });

    // Without a reading they are last, and stay in the order in which they were added.
    family
        .change(Method::PATCH, taro, person("太郎", "member"))
        .await;
    let people = family
        .change(Method::PATCH, hanako, person("花子", "owner"))
        .await;
    assert_eq!(names(&people["members"]), ["そら", "花子", "太郎"]);

    let people = family
        .change(Method::PATCH, taro, read("太郎", "member", "タロウ"))
        .await;
    assert_eq!(names(&people["members"]), ["そら", "太郎", "花子"]);
    assert_eq!(people["members"][1]["reading"], "たろう");
    family
        .change(Method::PATCH, hanako, read("花子", "owner", "はなこ"))
        .await;
    let people = family
        .change(Method::POST, PEOPLE, read("千代", "member", "ちよ"))
        .await;
    assert_eq!(names(&people["members"]), ["そら", "太郎", "千代", "花子"]);

    // The same order everywhere.
    let get = async |uri: &str| {
        let (_, text) = family
            .send(&family.taro, Method::GET, uri, Value::Null)
            .await;
        serde_json::from_str::<Value>(&text).unwrap()
    };
    assert_eq!(
        names(&get("/api/family").await["members"]),
        ["そら", "太郎", "千代", "花子"]
    );
    let subscribers = get("/api/subscribers").await;
    let subscribers: Vec<_> = subscribers.as_array().unwrap().iter().collect();
    let subscribers: Vec<_> = subscribers.iter().map(|s| &s["name"]).collect();
    assert_eq!(subscribers, ["太郎", "千代", "花子"]);

    // A page from before there were readings does not wipe one out.
    let people = family
        .change(Method::PATCH, taro, person("太郎", "member"))
        .await;
    assert_eq!(people["members"][1]["reading"], "たろう");
    // But it does not belong to another name, and one in kana needs none.
    let people = family
        .change(Method::PATCH, taro, person("次郎", "member"))
        .await;
    assert_eq!(names(&people["members"]).last(), Some(&"次郎"));
    let people = family
        .change(Method::PATCH, taro, read("あきら", "member", "わたる"))
        .await;
    assert_eq!(names(&people["members"])[0], "あきら");
    assert_eq!(people["members"][0]["reading"], "");

    for reading in ["太郎", "taro", &"あ".repeat(41)] {
        let body = read("太郎", "member", reading);
        let (status, text) = family.send(&family.hanako, Method::PATCH, taro, body).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert!(text.contains("よみがな"), "{text}");
    }
}

#[tokio::test]
async fn the_people_in_a_photo_are_in_that_order_and_its_file_stays_where_it_is() {
    let album = Album::new().await;
    let photo = album.post(&["hanako", "taro"]).await;
    album.assert_settled().await;
    let files = album.photos();
    assert!(files.contains(&at("はなこ", &photo)));

    let people = async || {
        let get = |uri: &str| request("GET", uri, &album.cookie);
        let list = json_of(call(&album.app, get("/api/moments"), Body::empty()).await).await;
        let show = json_of(call(&album.app, get("/api/slideshow"), Body::empty()).await).await;
        assert_eq!(list["moments"][0]["people"], show[0]["people"]);
        list["moments"][0]["people"].clone()
    };
    assert_eq!(people().await, json!(["taro", "hanako"]));

    // Whoever comes first in the list, the file stays with who was in the album first.
    album
        .sql("UPDATE members SET sort_key = '' WHERE id = 'hanako'")
        .await;
    assert_eq!(people().await, json!(["hanako", "taro"]));
    album.assert_settled().await;
    assert_eq!(album.photos(), files);
}

#[tokio::test]
async fn removing_ends_every_login_at_once_and_the_code_does_not_help() {
    let family = Family::new().await;
    let tablet = session_cookie(&family.state, Some("taro"), "U-taro").await;
    family
        .sql(
            "INSERT INTO push_subscriptions (id, session_id, member_id, endpoint, p256dh, auth, server_key)
             SELECT 'p', id_hash, 'taro', 'https://push.test/1', '', '', '' FROM sessions
             WHERE member_id = 'taro' LIMIT 1",
        )
        .await;
    assert!(family.is_in(&family.taro).await && family.is_in(&tablet).await);

    let people = family.remove("taro").await;
    assert_eq!(names(&people["members"]), ["そら", "はなこ"]);
    assert_eq!(names(&people["removed"]), ["たろう"]);
    assert!(!family.is_in(&family.taro).await && !family.is_in(&tablet).await);
    assert_eq!(
        family
            .count("SELECT COUNT(*) FROM push_subscriptions")
            .await,
        0
    );

    // Someone new waits to be picked, and Taro still knows the code.
    let people = family
        .change(Method::POST, PEOPLE, person("じろう", "member"))
        .await;
    let jiro = id_of(&people, "じろう");
    let again = session_cookie(&family.state, None, "U-taro").await;
    for uri in ["/api/auth/join/options", "/api/auth/join"] {
        let (status, text) = family.send(&again, Method::POST, uri, invited(jiro)).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert!(
            text.contains("オーナー") && !text.contains("はなこ"),
            "{text}"
        );
    }
    assert_eq!(
        db::claim_member(&family.state.db, jiro, "U-taro", "")
            .await
            .unwrap(),
        Claim::ShutOut
    );

    // Put back, the LINE account opens the album again without the code.
    let people = family
        .change(Method::POST, "/api/family/people/taro/restore", Value::Null)
        .await;
    assert_eq!(
        names(&people["members"]),
        ["じろう", "そら", "たろう", "はなこ"]
    );
    assert_eq!(people["removed"], json!([]));
    let taro = db::get_member_by_line_id(&family.state.db, "U-taro").await;
    assert_eq!(taro.unwrap().unwrap().id, "taro");
}

/// Passes on who would get a LINE message.
struct FakeLine(UnboundedSender<Vec<String>>);

#[async_trait]
impl Notifier for FakeLine {
    fn name(&self) -> &'static str {
        "fake"
    }
    async fn send(&self, _: &MomentCreatedEvent, targets: &NotifyTargets) -> anyhow::Result<()> {
        Ok(self.0.send(targets.line_user_ids.clone())?)
    }
}

#[tokio::test]
async fn whoever_is_removed_or_loses_the_login_gets_no_line_messages() {
    let mut state = test_state("http://unused", None).await;
    let (tx, mut line) = unbounded_channel();
    Arc::get_mut(&mut state.notifier)
        .unwrap()
        .replace_notifiers(Arc::new(FakeLine(tx)));
    let family = Family::with(state).await;
    let taro = "/api/family/people/taro";
    for (step, id) in ["m-1", "m-2", "m-3", "m-4"].into_iter().enumerate() {
        match step {
            1 => drop(
                family
                    .change(Method::PATCH, taro, person("たろう", "album"))
                    .await,
            ),
            2 => drop(
                family
                    .change(Method::PATCH, taro, person("たろう", "member"))
                    .await,
            ),
            3 => drop(family.remove("taro").await),
            _ => {}
        }
        family
            .sql(&format!(
                "INSERT INTO moments (id, author_id, media_type, title, caption, storage_backend, object_key, mime_type, captured_at, created_at)
                 VALUES ('{id}', 'hanako', 'photo', 't', '', 'gdrive', '{id}', 'image/jpeg', 1, unixepoch())"
            ))
            .await;
        let ids = json!({ "moment_ids": [id] });
        let (status, text) = family
            .send(&family.hanako, Method::POST, "/api/moments/announce", ids)
            .await;
        assert_eq!(status, StatusCode::OK, "{text}");
        let expected: &[&str] = if step % 2 == 0 { &["U-taro"] } else { &[] };
        assert_eq!(line.recv().await.unwrap(), expected, "step {step}");
    }
}

#[tokio::test]
async fn an_owner_always_stays() {
    let family = Family::new().await;
    let (hanako, taro) = ("/api/family/people/hanako", "/api/family/people/taro");
    for (method, body) in [
        (Method::DELETE, Value::Null),
        (Method::PATCH, person("はなこ", "member")),
        (Method::PATCH, person("はなこ", "album")),
    ] {
        let (status, _) = family.send(&family.hanako, method, hanako, body).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }
    // One's own name is free to change.
    let people = family
        .change(Method::PATCH, hanako, person("はな", "owner"))
        .await;
    assert_eq!(names(&people["members"]).last(), Some(&"はな"));

    // Another owner may take over. Whoever is not an owner any more changes nothing.
    family
        .change(Method::PATCH, taro, person("たろう", "owner"))
        .await;
    let (status, _) = family
        .send(
            &family.taro,
            Method::PATCH,
            hanako,
            person("はな", "member"),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = family
        .send(&family.hanako, Method::DELETE, taro, Value::Null)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn taking_the_login_away_works_like_removing_but_the_album_stays() {
    let family = Family::new().await;
    let taro = "/api/family/people/taro";
    let people = family
        .change(Method::PATCH, taro, person("たろう", "album"))
        .await;
    assert_eq!(people["members"][1]["role"], "album");
    assert_eq!(people["members"][1]["joined"], false);
    assert!(!family.is_in(&family.taro).await);
    let again = session_cookie(&family.state, None, "U-taro").await;
    let (status, _) = family
        .send(&again, Method::POST, "/api/auth/join/options", invited(""))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn somebody_added_by_mistake_leaves_nothing_behind() {
    let family = Family::new().await;
    let people = family.remove("sora").await;
    assert_eq!(people["removed"], json!([]));
    assert_eq!(
        family
            .count("SELECT COUNT(*) FROM members WHERE id = 'sora'")
            .await,
        0
    );
    let (status, _) = family
        .send(
            &family.hanako,
            Method::DELETE,
            "/api/family/people/sora",
            Value::Null,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn photos_tags_comments_and_files_outlast_the_person() {
    let mut album = Album::new().await;
    let hanako = album.cookie.clone();
    let taro = session_cookie(&album.state, Some("taro"), "U-taro").await;
    assert_eq!(
        db::claim_member(&album.state.db, "taro", "U-taro", "")
            .await
            .unwrap(),
        Claim::Done
    );
    album.cookie = taro.clone();
    let alone = album.post(&["taro"]).await;
    let together = album.post(&["hanako", "taro"]).await;
    album
        .sql(&format!(
            "INSERT INTO comments VALUES ('c-1', '{}', 'taro', 'いいね', 1)",
            together.id
        ))
        .await;
    let link = async |cookie: &str, scope: &str, target: &str| {
        let body = json!({ "scope": scope, "target_ids": [target] }).to_string();
        let req = request("POST", "/api/shares", cookie);
        let made = json_of(call(&album.app, req, body.into()).await).await;
        made["token"].as_str().unwrap().to_string()
    };
    let ended = [
        link(&taro, "moment", &alone.id).await,
        link(&hanako, "album", "taro").await,
    ];
    let kept = link(&hanako, "moment", &alone.id).await;
    album.cookie = hanako;
    let opens = async |token: &String| {
        let req = request("GET", &format!("/api/s/{token}"), &album.cookie);
        call(&album.app, req, Body::empty()).await.status() == StatusCode::OK
    };
    let get = async |uri: &str| {
        json_of(
            call(
                &album.app,
                request("GET", uri, &album.cookie),
                Body::empty(),
            )
            .await,
        )
        .await
    };
    let files = album.photos();
    let before = get("/api/moments").await;
    assert_eq!(get(PEOPLE).await["members"][1]["share_links"], 2);

    let req = request("DELETE", "/api/family/people/taro", &album.cookie);
    json_of(call(&album.app, req, Body::empty()).await).await;

    let after = get("/api/moments").await;
    assert_eq!(after["total"], 2);
    for moment in after["moments"].as_array().unwrap() {
        assert_eq!(moment["author_name"], "たろう");
        let hanako_only = if moment["id"] == together.id.as_str() {
            json!(["hanako"])
        } else {
            json!([])
        };
        assert_eq!(moment["people"], hanako_only);
    }
    let reactions = get(&format!("/api/reactions?moments={}", together.id)).await;
    assert_eq!(
        reactions[&together.id]["comments"][0]["author_name"],
        "たろう"
    );
    // Nothing moves in Drive, and nothing goes to the trash.
    album.assert_settled().await;
    assert_eq!(album.photos(), files);
    assert!(files.contains(&at("たろう", &alone)));
    assert!(album.plays(&alone).await && album.plays(&together).await);
    for token in &ended {
        assert!(!opens(token).await);
    }
    assert!(opens(&kept).await);

    let req = request("POST", "/api/family/people/taro/restore", &album.cookie);
    json_of(call(&album.app, req, Body::empty()).await).await;
    assert_eq!(get("/api/moments").await, before);
    album.assert_settled().await;
}

#[tokio::test]
async fn a_new_album_takes_its_first_owner_with_the_code_and_only_once() {
    let state = test_state("http://unused", None).await;
    sqlx::raw_sql("DELETE FROM members; DELETE FROM family_list")
        .execute(&state.db)
        .await
        .unwrap();
    let me = session_cookie(&state, None, "U-me").await;
    let other = session_cookie(&state, None, "U-other").await;
    let app = build_router(state);
    let post = async |uri: &str, cookie: &str, code: &str| {
        let body = json!({ "invite_code": code, "short_name": "はなこ" }).to_string();
        let res = call(&app, request("POST", uri, cookie), body.into()).await;
        (res.status(), text_of(res).await)
    };

    for cookie in ["", &me] {
        let (status, _) = post("/api/auth/found", cookie, "wrong").await;
        assert!(status.is_client_error());
    }
    let (_, options) = post("/api/auth/join/options", &me, INVITE_CODE).await;
    let options: Value = serde_json::from_str(&options).unwrap();
    assert_eq!(
        (&options["is_new"], &options["members"]),
        (&json!(true), &json!([]))
    );

    let (status, text) = post("/api/auth/found", &me, INVITE_CODE).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let req = request("GET", "/api/auth/me", &me);
    let profile = json_of(call(&app, req, Body::empty()).await).await;
    assert_eq!(profile["member"]["role"], "owner");

    let (status, _) = post("/api/auth/found", &other, INVITE_CODE).await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (_, options) = post("/api/auth/join/options", &other, INVITE_CODE).await;
    let options: Value = serde_json::from_str(&options).unwrap();
    assert_eq!(options["is_new"], false);
    assert_eq!(options["members"][0]["taken"], true);
}
