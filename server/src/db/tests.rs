use sqlx::SqlitePool;

use super::*;
use crate::family::parse_members;

const FAMILY: &str = "hanako, owner, はなこ, 見本 花子\n\
                      taro, member, たろう, 見本 太郎\n\
                      sora, album, そら, 見本 そら";

fn temp_db_url() -> String {
    let file = std::env::temp_dir().join(format!("omohide-{}.db", uuid::Uuid::new_v4()));
    format!("sqlite://{}?mode=rwc", file.display())
}

async fn exec(pool: &SqlitePool, sql: &str) {
    sqlx::raw_sql(sql).execute(pool).await.unwrap();
}

async fn strings(pool: &SqlitePool, sql: &str) -> Vec<String> {
    sqlx::query_scalar(sql).fetch_all(pool).await.unwrap()
}

async fn migrate(url: &str, keep: impl Fn(i64) -> bool) -> SqlitePool {
    let options = SqliteConnectOptions::from_str(url)
        .unwrap()
        .create_if_missing(true)
        .foreign_keys(true);
    let pool = SqlitePool::connect_with(options).await.unwrap();
    let mut migrator = sqlx::migrate!("./migrations");
    migrator.migrations = migrator
        .migrations
        .iter()
        .filter(|m| keep(m.version))
        .cloned()
        .collect::<Vec<_>>()
        .into();
    migrator.run(&pool).await.unwrap();
    pool
}

/// A database as the first version left it: the sample family, with one real person who joined
/// as maya on two devices, uploaded photos and shared an album.
async fn old_database() -> String {
    let url = temp_db_url();
    let pool = migrate(&url, |version| version == 1).await;
    exec(
        &pool,
        "INSERT INTO members (id, line_user_id, short_name, full_name, email, role, avatar_url, can_login, created_at) VALUES
           ('milo', NULL,    'ミロ', 'ミロ・チェン', 'milo@chen.family', 'member', '', 0, 1),
           ('maya', 'U-real', 'マヤ', 'マヤ・チェン', 'maya@chen.family', 'owner', 'https://line.test/me', 1, 1),
           ('leo',  NULL,    'レオ', 'レオ・チェン', 'leo@chen.family',  'member', '', 1, 1);
         INSERT INTO subscriber_settings (member_id, enabled, role_label) VALUES ('milo', 0, 'x'), ('maya', 1, 'x'), ('leo', 1, 'x');
         INSERT INTO sessions (id_hash, member_id, line_user_id, expires_at, created_at) VALUES
           ('phone', 'maya', 'U-real', 9999999999, 1), ('laptop', 'maya', 'U-real', 9999999999, 1);
         INSERT INTO moments (id, author_id, media_type, title, caption, storage_backend, object_key, mime_type, captured_at, created_at) VALUES
           ('m-child', 'maya', 'photo', 't', 'c', 'gdrive', 'k1', 'image/jpeg', 1, 1),
           ('m-self',  'maya', 'photo', 't', 'c', 'gdrive', 'k2', 'image/jpeg', 2, 2);
         INSERT INTO moment_people VALUES ('m-child', 'milo'), ('m-self', 'maya'), ('m-self', 'leo');
         INSERT INTO uploads (id, member_id, backend, object_key, mime_type, media_type, status, created_at) VALUES
           ('u-1', 'maya', 'gdrive', 'k1', 'image/jpeg', 'photo', 'committed', 1);
         INSERT INTO notifications (id, moment_id, author_id, target_label, media_label, created_at) VALUES
           ('n-1', 'm-child', 'maya', 'ミロ', '写真', 1);
         INSERT INTO album_subscriptions VALUES ('maya', 'leo', 0);
         INSERT INTO share_links (token, scope, target_ids_json, created_by, created_at) VALUES
           ('tok', 'album', '[\"maya\"]', 'maya', 1);",
    )
    .await;
    pool.close().await;
    url
}

#[tokio::test]
async fn fresh_database_holds_exactly_the_configured_family() {
    let pool = init_pool(&temp_db_url(), Some(FAMILY)).await.unwrap();
    let members = list_members(&pool).await.unwrap();
    let got: Vec<_> = members
        .iter()
        .map(|m| (m.id.as_str(), m.role.as_str(), m.can_login))
        .collect();
    assert_eq!(
        got,
        [
            ("sora", "member", false),
            ("taro", "member", true),
            ("hanako", "owner", true)
        ]
    );
}

/// Numbers are handed out while several changes are in review, so 0008 can go live before 0004.
#[tokio::test]
async fn a_migration_with_a_lower_number_can_arrive_later() {
    let url = temp_db_url();
    migrate(&url, |version| version != 3).await.close().await;
    let pool = init_pool(&url, Some(FAMILY)).await.unwrap();
    assert_eq!(
        strings(
            &pool,
            "SELECT name FROM sqlite_master WHERE name = 'drive_folders'"
        )
        .await,
        ["drive_folders"]
    );
}

#[tokio::test]
async fn the_timeline_is_read_from_an_index() {
    let pool = init_pool(&temp_db_url(), Some(FAMILY)).await.unwrap();
    for (column, index) in [
        ("captured_at", "idx_moments_captured_at"),
        ("created_at", "idx_moments_created_at"),
    ] {
        let plan: Vec<(i64, i64, i64, String)> = sqlx::query_as(&format!(
            "EXPLAIN QUERY PLAN SELECT * FROM moments m
             WHERE (m.{column}, m.rowid) < (5, 5) ORDER BY m.{column} DESC, m.rowid DESC LIMIT 31"
        ))
        .fetch_all(&pool)
        .await
        .unwrap();
        assert!(plan[0].3.contains(index), "{plan:?}");
    }
}

#[tokio::test]
async fn upgrade_drops_the_sample_family_and_joining_brings_the_uploads_along() {
    let url = old_database().await;
    let pool = init_pool(&url, Some(FAMILY)).await.unwrap();

    // Before the person has picked who they are: nothing lost, no made-up name left.
    assert_eq!(
        strings(&pool, "SELECT id FROM moments ORDER BY id").await,
        ["m-child", "m-self"]
    );
    let everyone = strings(
        &pool,
        "SELECT id || ' ' || full_name || email FROM members ORDER BY retired, sort_order",
    )
    .await;
    assert_eq!(
        everyone,
        [
            "hanako 見本 花子",
            "taro 見本 太郎",
            "sora 見本 そら",
            "maya 家族"
        ]
    );
    assert_eq!(
        strings(&pool, "SELECT target_label FROM notifications").await,
        ["家族"]
    );
    // Made on January 1 1970, it ends with January 31 in Japan.
    let end = "SELECT datetime(expires_at, 'unixepoch', '+9 hours') FROM share_links";
    assert_eq!(strings(&pool, end).await, ["1970-01-31 23:59:59"]);
    assert!(get_member_by_id(&pool, "maya").await.unwrap().is_none());
    assert!(
        get_member_by_line_id(&pool, "U-real")
            .await
            .unwrap()
            .is_none()
    );

    assert_eq!(
        claim_member(&pool, "hanako", "U-real", "https://line.test/new")
            .await
            .unwrap(),
        Claim::Done
    );
    let me = get_member_by_line_id(&pool, "U-real")
        .await
        .unwrap()
        .unwrap();
    assert_eq!((me.id.as_str(), me.role.as_str()), ("hanako", "owner"));
    for sql in [
        "SELECT DISTINCT author_id FROM moments",
        "SELECT DISTINCT member_id FROM uploads",
        "SELECT DISTINCT author_id FROM notifications",
        "SELECT DISTINCT member_id FROM sessions",
        "SELECT created_by FROM share_links",
        "SELECT json_extract(target_ids_json, '$[0]') FROM share_links",
    ] {
        assert_eq!(strings(&pool, sql).await, ["hanako"], "{sql}");
    }
    assert_eq!(
        strings(
            &pool,
            "SELECT moment_id || ' ' || member_id FROM moment_people ORDER BY 1"
        )
        .await,
        ["m-child hanako", "m-self hanako"]
    );
    assert_eq!(
        strings(&pool, "SELECT id_hash FROM sessions").await.len(),
        2
    );

    // The next start changes nothing.
    prepare_family(&pool, Some(FAMILY)).await.unwrap();
    assert_eq!(
        strings(&pool, "SELECT id FROM members ORDER BY sort_order").await,
        ["hanako", "taro", "sora"]
    );
    assert_eq!(strings(&pool, "SELECT id FROM moments").await.len(), 2);
}

#[tokio::test]
async fn a_member_can_be_renamed_removed_and_put_back_without_losing_anything() {
    let pool = init_pool(&temp_db_url(), Some(FAMILY)).await.unwrap();
    assert_eq!(
        claim_member(&pool, "taro", "U-2", "").await.unwrap(),
        Claim::Done
    );
    exec(
        &pool,
        "INSERT INTO moments (id, author_id, media_type, title, caption, storage_backend, object_key, mime_type, captured_at, created_at)
           VALUES ('m-1', 'taro', 'photo', 't', 'c', 'gdrive', 'k', 'image/jpeg', 1, 1);
         INSERT INTO moment_people VALUES ('m-1', 'sora');
         UPDATE subscriber_settings SET enabled = 0 WHERE member_id = 'taro';",
    )
    .await;

    // taro and sora leave the list: hidden, but the photo and its tag survive.
    let only_hanako = parse_members("hanako, owner, はな, 見本 花子").unwrap();
    sync_members(&pool, &only_hanako).await.unwrap();
    let members = list_members(&pool).await.unwrap();
    assert_eq!(members.len(), 1);
    assert_eq!(members[0].short_name, "はな");
    assert!(get_member_by_line_id(&pool, "U-2").await.unwrap().is_none());

    sync_members(&pool, &parse_members(FAMILY).unwrap())
        .await
        .unwrap();
    assert_eq!(
        get_member_by_line_id(&pool, "U-2")
            .await
            .unwrap()
            .unwrap()
            .id,
        "taro"
    );
    assert_eq!(
        strings(
            &pool,
            "SELECT author_id || ' ' || member_id FROM moments JOIN moment_people ON moment_id = id"
        )
        .await,
        ["taro sora"]
    );
    let (enabled,): (i64,) =
        sqlx::query_as("SELECT enabled FROM subscriber_settings WHERE member_id = 'taro'")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(enabled, 0, "their own notification choice is kept");
}

#[tokio::test]
async fn a_member_held_by_another_account_cannot_be_claimed() {
    let pool = init_pool(&old_database().await, Some(FAMILY))
        .await
        .unwrap();
    assert_eq!(
        claim_member(&pool, "hanako", "U-other", "").await.unwrap(),
        Claim::Done
    );
    assert_eq!(
        claim_member(&pool, "hanako", "U-real", "").await.unwrap(),
        Claim::Unavailable
    );
    // The refused attempt left the earlier uploads where they were.
    assert_eq!(
        strings(&pool, "SELECT DISTINCT author_id FROM moments").await,
        ["maya"]
    );
    assert_eq!(
        claim_member(&pool, "taro", "U-real", "").await.unwrap(),
        Claim::Done
    );
}

/// Features are merged in any order, so a later number can reach the live database first.
#[tokio::test]
async fn a_migration_that_arrives_after_a_later_one_is_still_applied() {
    let options = SqliteConnectOptions::from_str(&temp_db_url())
        .unwrap()
        .create_if_missing(true);
    let pool = SqlitePool::connect_with(options).await.unwrap();
    let all = sqlx::migrate!("./migrations");
    let mut without_third = sqlx::migrate!("./migrations");
    without_third.migrations = all
        .migrations
        .iter()
        .filter(|m| m.version != 3)
        .cloned()
        .collect::<Vec<_>>()
        .into();
    without_third.run(&pool).await.unwrap();
    all.run(&pool).await.unwrap();
    assert_eq!(
        strings(&pool, "SELECT name FROM sqlite_master WHERE name IN ('drive_folders', 'on_this_day_messages') ORDER BY 1").await,
        ["drive_folders", "on_this_day_messages"]
    );
}

#[tokio::test]
async fn hearts_and_comments_survive_leaving_the_list_and_joining_as_someone_else() {
    let url = temp_db_url();
    let pool = init_pool(&url, Some(FAMILY)).await.unwrap();
    assert_eq!(
        claim_member(&pool, "taro", "U-taro", "").await.unwrap(),
        Claim::Done
    );
    exec(
        &pool,
        "INSERT INTO moments (id, author_id, media_type, title, caption, storage_backend, object_key, mime_type, captured_at, created_at)
           VALUES ('m-1', 'hanako', 'photo', 't', 'c', 'gdrive', 'k', 'image/jpeg', 1, 1);
         INSERT INTO hearts VALUES ('m-1', 'taro', 1);
         INSERT INTO comments VALUES ('c-1', 'm-1', 'taro', 'いいね', 1);",
    )
    .await;

    // Off the list and without a LINE account, but still the author of a comment.
    exec(
        &pool,
        "UPDATE members SET line_user_id = NULL WHERE id = 'taro'",
    )
    .await;
    let without_taro = parse_members("hanako, owner, はなこ, 見本 花子").unwrap();
    sync_members(&pool, &without_taro).await.unwrap();
    assert_eq!(
        strings(&pool, "SELECT body FROM comments").await,
        ["いいね"]
    );

    exec(
        &pool,
        "UPDATE members SET line_user_id = 'U-taro' WHERE id = 'taro'",
    )
    .await;
    let renamed =
        parse_members("hanako, owner, はなこ, 見本 花子\njiro, member, じろう, 見本 次郎").unwrap();
    sync_members(&pool, &renamed).await.unwrap();
    assert_eq!(
        claim_member(&pool, "jiro", "U-taro", "").await.unwrap(),
        Claim::Done
    );
    for table in ["hearts", "comments"] {
        let sql = format!("SELECT member_id FROM {table}");
        assert_eq!(strings(&pool, &sql).await, ["jiro"], "{table}");
    }
}

/// A database as the version before the family moved into the album left it.
async fn database_with_the_setting() -> String {
    let url = temp_db_url();
    let pool = migrate(&url, |version| version < 16).await;
    sync_members(&pool, &parse_members(FAMILY).unwrap())
        .await
        .unwrap();
    exec(
        &pool,
        "UPDATE members SET line_user_id = 'U-' || id WHERE can_login = 1;
         UPDATE subscriber_settings SET enabled = 0 WHERE member_id = 'taro';
         INSERT INTO sessions (id_hash, member_id, line_user_id, expires_at, created_at)
           VALUES ('phone', 'taro', 'U-taro', 9999999999, 1);
         INSERT INTO moments (id, author_id, media_type, title, caption, storage_backend, object_key, mime_type, captured_at, created_at)
           VALUES ('m-1', 'taro', 'video', 't', 'c', 'gdrive', 'k', 'video/mp4', 1, 1);
         INSERT INTO moment_people VALUES ('m-1', 'sora'), ('m-1', 'taro');
         INSERT INTO comments VALUES ('c-1', 'm-1', 'hanako', 'いいね', 1);
         INSERT INTO hearts VALUES ('m-1', 'hanako', 1);",
    )
    .await;
    pool.close().await;
    url
}

/// Everything about the family that must not change by itself.
async fn family_state(pool: &SqlitePool) -> Vec<String> {
    let mut all = Vec::new();
    for sql in [
        "SELECT id || short_name || full_name || role || can_login || retired || sort_order
                || COALESCE(line_user_id, '-') FROM members ORDER BY id",
        "SELECT member_id || enabled || role_label FROM subscriber_settings ORDER BY 1",
        "SELECT id_hash || member_id FROM sessions",
        "SELECT id || author_id FROM moments",
        "SELECT moment_id || member_id FROM moment_people ORDER BY 1",
        "SELECT id || member_id || body FROM comments",
        "SELECT moment_id || member_id FROM hearts",
    ] {
        all.extend(strings(pool, sql).await);
    }
    all
}

#[tokio::test]
async fn an_album_from_before_the_order_by_name_gets_it_and_nothing_else_changes() {
    let url = database_with_the_setting().await;
    let pool = migrate(&url, |version| version < 22).await;
    exec(
        &pool,
        "INSERT INTO family_list VALUES (1, 1);
         UPDATE members SET short_name = '花子' WHERE id = 'hanako';",
    )
    .await;
    let before = family_state(&pool).await;
    pool.close().await;

    // With the second start as well.
    for _ in 0..2 {
        let pool = init_pool(&url, None).await.unwrap();
        assert_eq!(family_state(&pool).await, before);
        let members = list_members(&pool).await.unwrap();
        let names: Vec<_> = members.iter().map(|m| m.short_name.as_str()).collect();
        assert_eq!(names, ["そら", "たろう", "花子"]);
        assert!(members.iter().all(|m| m.reading.is_empty()));
        pool.close().await;
    }
}

#[tokio::test]
async fn the_family_moves_from_the_setting_into_the_album_once() {
    let url = database_with_the_setting().await;
    let before = {
        let pool = migrate(&url, |version| version < 16).await;
        family_state(&pool).await
    };
    let pool = init_pool(&url, Some(FAMILY)).await.unwrap();
    assert_eq!(family_state(&pool).await, before);

    // Changed in the album: taro is removed, sora renamed, somebody added.
    exec(
        &pool,
        "UPDATE members SET retired = 1, removed_at = 5 WHERE id = 'taro';
         UPDATE members SET short_name = 'そらちゃん' WHERE id = 'sora';",
    )
    .await;
    let mut tx = pool.begin().await.unwrap();
    let names = Names {
        short: "うめ".into(),
        full: String::new(),
        reading: String::new(),
    };
    let ume = add_member(&mut tx, &names, FamilyRole::Member)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert!(ume.len() <= 32 && ume.starts_with("p-"));
    let changed = family_state(&pool).await;
    pool.close().await;

    // Whatever the setting says from now on, and once it is gone.
    for setting in [Some(FAMILY), None, Some("not a family"), Some(FAMILY)] {
        let pool = init_pool(&url, setting).await.unwrap();
        assert_eq!(family_state(&pool).await, changed, "{setting:?}");
        pool.close().await;
    }
}

#[tokio::test]
async fn an_older_database_keeps_its_family_also_when_the_setting_is_gone_already() {
    let url = database_with_the_setting().await;
    let pool = init_pool(&url, None).await.unwrap();
    assert_eq!(
        strings(
            &pool,
            "SELECT id FROM members WHERE retired = 0 ORDER BY sort_order"
        )
        .await,
        ["hanako", "taro", "sora"]
    );
    assert!(has_owner(&pool).await.unwrap());
    // From here on the setting is not looked at either.
    pool.close().await;
    let pool = init_pool(&url, Some("jiro, owner, じろう")).await.unwrap();
    assert!(get_member_by_id(&pool, "jiro").await.unwrap().is_none());
}

#[tokio::test]
async fn a_mistake_in_the_setting_stops_the_start_before_anything_changes() {
    let url = database_with_the_setting().await;
    assert!(init_pool(&url, Some("hanako, boss, はなこ")).await.is_err());
    let pool = SqlitePool::connect(&url).await.unwrap();
    assert_eq!(
        strings(
            &pool,
            "SELECT name FROM sqlite_master WHERE name = 'family_list'"
        )
        .await,
        [""; 0]
    );
}

#[tokio::test]
async fn an_album_without_the_setting_waits_for_its_first_owner() {
    let url = temp_db_url();
    let pool = init_pool(&url, None).await.unwrap();
    assert!(!has_owner(&pool).await.unwrap());
    pool.close().await;
    // Nobody started it, so the setting still counts.
    let pool = init_pool(&url, Some(FAMILY)).await.unwrap();
    assert!(has_owner(&pool).await.unwrap());
}
