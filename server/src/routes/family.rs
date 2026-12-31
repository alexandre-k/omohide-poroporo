//! Managing who is in the family. Only owners do.
//!
//! Removing somebody ends what they can do and see at once, and deletes no photo, comment or tag:
//! the person is only hidden, and can be put back. Owners cannot remove themselves or change
//! their own role. So whoever makes a change is still an owner afterwards, and the album never
//! ends up without one.

use axum::{
    Json,
    extract::{Path, State},
};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use sqlx::{Sqlite, SqliteConnection, Transaction};

use crate::{
    auth::session::AuthMember,
    db::{self, LEAVES_TRACES, MemberRow, Names},
    error::AppError,
    family::FamilyRole,
    reading::{needs_reading, sort_key, tidy_reading},
    state::AppState,
};

const MAX_SHORT_NAME: usize = 20;
const MAX_FULL_NAME: usize = 40;
const MAX_READING: usize = 40;

/// Joined under a made-up name of the first version and never picked a real one (see
/// migrations/0002_real_family.sql). There is no name to show and nobody to put back.
const NAMELESS: &str = "short_name = '家族' AND full_name = '家族'";

#[derive(Debug, Deserialize)]
pub struct PersonRequest {
    pub short_name: String,
    #[serde(default)]
    pub full_name: String,
    /// Missing from a page that was opened before there were readings.
    pub reading: Option<String>,
    pub role: FamilyRole,
}

#[derive(Debug, Serialize)]
pub struct PersonDto {
    pub id: String,
    pub short_name: String,
    /// Empty when nobody gave one.
    pub full_name: String,
    /// How the short name is read. Empty when nobody gave it or it is in kana anyway.
    pub reading: String,
    pub role: FamilyRole,
    pub avatar: String,
    /// Has logged in with LINE and picked this name.
    pub joined: bool,
    /// Photos, tags, comments or a login: removing them hides the person, who can come back.
    /// Without any of that they are simply gone.
    pub leaves_traces: bool,
    /// Links that stop working when they are removed: the ones they made, and those to their
    /// album.
    pub share_links: i64,
}

#[derive(Debug, Serialize)]
pub struct PeopleResponse {
    pub members: Vec<PersonDto>,
    /// Off the list, and can be put back.
    pub removed: Vec<PersonDto>,
}

impl PersonRequest {
    fn names(&self) -> Result<Names, AppError> {
        let reading = self.reading.as_deref().unwrap_or_default();
        tidy_names(&self.short_name, &self.full_name, reading)
    }
}

pub fn tidy_names(short: &str, full: &str, reading: &str) -> Result<Names, AppError> {
    let tidy = |name: &str| name.split_whitespace().collect::<Vec<_>>().join(" ");
    let short = tidy(short);
    let reading = if needs_reading(&short) {
        tidy_reading(reading).ok_or_else(|| {
            AppError::BadRequest("よみがなは、ひらがなで入力してください。".into())
        })?
    } else {
        String::new()
    };
    let names = Names {
        short,
        full: tidy(full),
        reading,
    };
    if names.short.is_empty() {
        return Err(AppError::BadRequest("呼び名を入力してください。".into()));
    }
    if names.short.chars().count() > MAX_SHORT_NAME || names.full.chars().count() > MAX_FULL_NAME {
        return Err(AppError::BadRequest(format!(
            "名前が長すぎます。呼び名は{MAX_SHORT_NAME}文字、フルネームは{MAX_FULL_NAME}文字までにしてください。"
        )));
    }
    if names.reading.chars().count() > MAX_READING {
        return Err(AppError::BadRequest(format!(
            "よみがなは{MAX_READING}文字までにしてください。"
        )));
    }
    if names
        .short
        .chars()
        .chain(names.full.chars())
        .any(char::is_control)
    {
        return Err(AppError::BadRequest(
            "名前に使えない文字が入っています。".into(),
        ));
    }
    Ok(names)
}

/// Takes the write lock and then looks again whether the person is an owner, so that of two
/// owners who remove each other only the first succeeds.
async fn begin(
    state: &AppState,
    auth: &AuthMember,
) -> Result<Transaction<'static, Sqlite>, AppError> {
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let is_owner: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM members
                        WHERE id = ? AND role = 'owner' AND can_login = 1 AND retired = 0)",
    )
    .bind(&auth.member.id)
    .fetch_one(&mut *tx)
    .await?;
    if !is_owner {
        return Err(AppError::Forbidden(
            "家族を変更できるのは、オーナーだけです。".into(),
        ));
    }
    Ok(tx)
}

async fn people(tx: &mut SqliteConnection) -> Result<PeopleResponse, AppError> {
    #[derive(sqlx::FromRow)]
    struct Row {
        #[sqlx(flatten)]
        member: MemberRow,
        leaves_traces: bool,
        share_links: i64,
    }
    let rows: Vec<Row> = sqlx::query_as(&format!(
        "SELECT *, ({LEAVES_TRACES}) AS leaves_traces,
                (SELECT COUNT(*) FROM share_links s WHERE {LINKS_THAT_END}) AS share_links
         FROM members
         WHERE retired = 0 OR NOT ({NAMELESS})
         ORDER BY sort_key, sort_order, id"
    ))
    .bind(Utc::now().timestamp())
    .fetch_all(tx)
    .await?;
    let (removed, members): (Vec<Row>, Vec<Row>) =
        rows.into_iter().partition(|row| row.member.retired);
    let dtos = |rows: Vec<Row>| {
        rows.into_iter()
            .map(|row| PersonDto {
                role: row.member.family_role(),
                joined: row.member.can_login && row.member.line_user_id.is_some(),
                id: row.member.id,
                short_name: row.member.short_name,
                full_name: row.member.full_name,
                reading: row.member.reading,
                avatar: row.member.avatar_url,
                leaves_traces: row.leaves_traces,
                share_links: row.share_links,
            })
            .collect()
    };
    Ok(PeopleResponse {
        members: dtos(members),
        removed: dtos(removed),
    })
}

/// For `share_links s` beside `members`: still open, and made by the person or showing their
/// album.
const LINKS_THAT_END: &str = "s.revoked_at IS NULL AND (s.expires_at IS NULL OR s.expires_at > ?)
    AND (s.created_by = members.id
         OR (s.scope = 'album' AND json_extract(s.target_ids_json, '$[0]') = members.id))";

pub async fn list_people(
    State(state): State<AppState>,
    auth: AuthMember,
) -> Result<Json<PeopleResponse>, AppError> {
    let mut tx = begin(&state, &auth).await?;
    Ok(Json(people(&mut tx).await?))
}

pub async fn add_person(
    State(state): State<AppState>,
    auth: AuthMember,
    Json(req): Json<PersonRequest>,
) -> Result<Json<PeopleResponse>, AppError> {
    let names = req.names()?;
    let mut tx = begin(&state, &auth).await?;
    check_name_is_free(&mut tx, &names, None).await?;
    if req.role == FamilyRole::Owner {
        return Err(not_joined_yet());
    }
    db::add_member(&mut tx, &names, req.role).await?;
    let people = people(&mut tx).await?;
    tx.commit().await?;
    Ok(Json(people))
}

pub async fn update_person(
    State(state): State<AppState>,
    auth: AuthMember,
    Path(member_id): Path<String>,
    Json(req): Json<PersonRequest>,
) -> Result<Json<PeopleResponse>, AppError> {
    let mut names = req.names()?;
    let mut tx = begin(&state, &auth).await?;
    let person = find_person(&mut tx, &member_id).await?;
    if names.short == person.short_name {
        if req.reading.is_none() {
            names.reading = person.reading.clone();
        }
    } else {
        check_name_is_free(&mut tx, &names, Some(&member_id)).await?;
    }
    sqlx::query(
        "UPDATE members SET short_name = ?, full_name = ?, reading = ?, sort_key = ? WHERE id = ?",
    )
    .bind(&names.short)
    .bind(&names.full)
    .bind(&names.reading)
    .bind(sort_key(&names.short, &names.reading))
    .bind(&member_id)
    .execute(&mut *tx)
    .await?;

    if req.role != person.family_role() {
        if member_id == auth.member.id {
            return Err(AppError::BadRequest(
                "自分の役割は変えられません。ほかのオーナーに頼んでください。".into(),
            ));
        }
        if req.role == FamilyRole::Owner && (person.line_user_id.is_none() || !person.can_login) {
            return Err(not_joined_yet());
        }
        sqlx::query("UPDATE members SET role = ?, can_login = ? WHERE id = ?")
            .bind(req.role.db_role())
            .bind(req.role.can_login())
            .bind(&member_id)
            .execute(&mut *tx)
            .await?;
        db::label_role(&mut tx, &member_id, req.role).await?;
        if !req.role.can_login() {
            end_access(&mut tx, &member_id).await?;
        } else if !person.can_login {
            // There was nothing to switch on before.
            sqlx::query("UPDATE subscriber_settings SET enabled = 1 WHERE member_id = ?")
                .bind(&member_id)
                .execute(&mut *tx)
                .await?;
        }
    }
    let people = people(&mut tx).await?;
    tx.commit().await?;
    // The folder in Drive has the short name.
    state.album_sync.notify_one();
    Ok(Json(people))
}

pub async fn remove_person(
    State(state): State<AppState>,
    auth: AuthMember,
    Path(member_id): Path<String>,
) -> Result<Json<PeopleResponse>, AppError> {
    let mut tx = begin(&state, &auth).await?;
    find_person(&mut tx, &member_id).await?;
    if member_id == auth.member.id {
        return Err(AppError::BadRequest(
            "自分を外すことはできません。ほかのオーナーに頼んでください。".into(),
        ));
    }
    let now = Utc::now().timestamp();
    end_access(&mut tx, &member_id).await?;
    // Nobody could see any more what a link to a hidden album shows.
    sqlx::query(
        "UPDATE share_links SET revoked_at = ?
         WHERE revoked_at IS NULL AND scope = 'album' AND json_extract(target_ids_json, '$[0]') = ?",
    )
    .bind(now)
    .bind(&member_id)
    .execute(&mut *tx)
    .await?;
    sqlx::query("UPDATE members SET retired = 1, removed_at = ? WHERE id = ?")
        .bind(now)
        .bind(&member_id)
        .execute(&mut *tx)
        .await?;
    db::forget_people_without_traces(&mut tx).await?;
    let people = people(&mut tx).await?;
    tx.commit().await?;
    Ok(Json(people))
}

/// Their album, their tags and their LINE account's access are back. Ended links stay ended.
pub async fn restore_person(
    State(state): State<AppState>,
    auth: AuthMember,
    Path(member_id): Path<String>,
) -> Result<Json<PeopleResponse>, AppError> {
    let mut tx = begin(&state, &auth).await?;
    let restored = sqlx::query(&format!(
        "UPDATE members SET retired = 0, removed_at = NULL
         WHERE id = ? AND retired = 1 AND NOT ({NAMELESS})"
    ))
    .bind(&member_id)
    .execute(&mut *tx)
    .await?;
    if restored.rows_affected() == 0 {
        return Err(not_found());
    }
    let people = people(&mut tx).await?;
    tx.commit().await?;
    state.album_sync.notify_one();
    Ok(Json(people))
}

/// Logs the person out on every phone, which also ends the album's own notifications there, and
/// closes the links they gave to others. LINE messages only go to people who can log in.
async fn end_access(tx: &mut SqliteConnection, member_id: &str) -> Result<(), AppError> {
    sqlx::query(
        "DELETE FROM sessions
         WHERE member_id = ?1 OR line_user_id = (SELECT line_user_id FROM members WHERE id = ?1)",
    )
    .bind(member_id)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "UPDATE share_links SET revoked_at = ? WHERE revoked_at IS NULL AND created_by = ?",
    )
    .bind(Utc::now().timestamp())
    .bind(member_id)
    .execute(tx)
    .await?;
    Ok(())
}

async fn find_person(tx: &mut SqliteConnection, member_id: &str) -> Result<MemberRow, AppError> {
    sqlx::query_as("SELECT * FROM members WHERE id = ? AND retired = 0")
        .bind(member_id)
        .fetch_optional(tx)
        .await?
        .ok_or_else(not_found)
}

/// The album shows only short names, and Drive has a folder for each.
async fn check_name_is_free(
    tx: &mut SqliteConnection,
    names: &Names,
    except: Option<&str>,
) -> Result<(), AppError> {
    let holder: Option<bool> = sqlx::query_scalar(&format!(
        "SELECT retired FROM members
         WHERE short_name = ? AND id IS NOT ? AND NOT (retired = 1 AND {NAMELESS})
         ORDER BY retired LIMIT 1"
    ))
    .bind(&names.short)
    .bind(except)
    .fetch_optional(tx)
    .await?;
    match holder {
        None => Ok(()),
        Some(false) => Err(AppError::Conflict(
            "同じ呼び名の人がいます。見分けられる呼び名にしてください。".into(),
        )),
        Some(true) => Err(AppError::Conflict(
            "前に外した人に、同じ呼び名の人がいます。同じ人なら「家族から外した人」で「戻す」を押してください。別の人なら、少し違う呼び名にしてください。".into(),
        )),
    }
}

/// Until somebody joins, everyone with the invite code can pick the name. That must not make
/// them an owner.
fn not_joined_yet() -> AppError {
    AppError::BadRequest(
        "オーナーにできるのは、もう参加している人だけです。参加してから変えてください。".into(),
    )
}

fn not_found() -> AppError {
    AppError::NotFound("この人は見つかりませんでした。画面を開き直してください。".into())
}
