//! Deleting what people made: a photo or video, a person's album, a share link, a news entry.
//!
//! The database changes in one step and answers at once. The files follow in the background, so
//! a Drive error or a restart delays them but never leaves half an album.

use axum::{
    Json,
    extract::{Path, Query, State},
};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::SqliteConnection;

use crate::{auth::session::AuthMember, db::MomentRow, error::AppError, state::AppState, storage};

use super::edits::{find_moment, relabel_notifications};

pub async fn delete_moment(
    State(state): State<AppState>,
    auth: AuthMember,
    Path(moment_id): Path<String>,
) -> Result<Json<Value>, AppError> {
    // The write lock from the start, so that nothing changes between the check and the delete.
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let moment = find_moment(&mut tx, &moment_id).await?;
    if !auth.member.can_change(&moment.author_id) {
        return Err(AppError::Forbidden(
            "Only author or owner can delete".into(),
        ));
    }
    let moments = [moment];
    remove_moments(&mut tx, &moments).await?;
    tx.commit().await?;
    remove_files(&state, &moments);
    Ok(Json(json!({ "ok": true })))
}

async fn remove_moments(tx: &mut SqliteConnection, moments: &[MomentRow]) -> Result<(), AppError> {
    for moment in moments {
        storage::queue_drive_removal(tx, moment).await?;
        // Tags, hearts, comments and news go along.
        sqlx::query("DELETE FROM moments WHERE id = ?")
            .bind(&moment.id)
            .execute(&mut *tx)
            .await?;
    }
    Ok(())
}

/// To be called once the moments are gone from the database for good.
fn remove_files(state: &AppState, moments: &[MomentRow]) {
    state.album_sync.notify_one();
    storage::spawn_s3_removal(state.storage.clone(), moments);
}

/// An album is every photo a person is in, so a photo with someone else in it is in several.
/// Deleting one album deletes the photos that are in no other, and takes the person's tag off
/// the rest. The person stays, with an empty album, until an owner removes them (see `family`).
struct AlbumDeletion {
    deleted: Vec<MomentRow>,
    /// Ids of the photos other people are in too.
    kept: Vec<String>,
    share_links: Vec<String>,
}

/// What the confirmation tells the person before they delete an album.
#[derive(Debug, Serialize)]
pub struct AlbumDeletionPreview {
    pub photos: usize,
    pub videos: usize,
    pub kept: usize,
    pub share_links: usize,
    /// Stands for exactly these photos and links. The delete has to name it.
    pub version: String,
}

#[derive(Debug, Deserialize)]
pub struct DeleteAlbumQuery {
    pub version: String,
}

impl AlbumDeletion {
    async fn plan(
        tx: &mut SqliteConnection,
        auth: &AuthMember,
        member_id: &str,
    ) -> Result<Self, AppError> {
        // An album holds what other people posted, so its author rule is the owner's.
        if auth.member.role != "owner" {
            return Err(AppError::Forbidden(
                "Only an owner can delete an album".into(),
            ));
        }
        let known: Option<i64> =
            sqlx::query_scalar("SELECT 1 FROM members WHERE id = ? AND retired = 0")
                .bind(member_id)
                .fetch_optional(&mut *tx)
                .await?;
        if known.is_none() {
            return Err(AppError::NotFound("Album member not found".into()));
        }

        // People who left the family list count too: their photos are kept.
        let deleted = sqlx::query_as::<_, MomentRow>(
            "SELECT m.* FROM moments m
             JOIN moment_people mp ON mp.moment_id = m.id AND mp.member_id = ?1
             WHERE NOT EXISTS (
                 SELECT 1 FROM moment_people o WHERE o.moment_id = m.id AND o.member_id != ?1
             )
             ORDER BY m.id",
        )
        .bind(member_id)
        .fetch_all(&mut *tx)
        .await?;
        let kept = sqlx::query_scalar(
            "SELECT mp.moment_id FROM moment_people mp
             WHERE mp.member_id = ?1 AND EXISTS (
                 SELECT 1 FROM moment_people o
                 WHERE o.moment_id = mp.moment_id AND o.member_id != ?1
             )
             ORDER BY mp.moment_id",
        )
        .bind(member_id)
        .fetch_all(&mut *tx)
        .await?;
        // Left alone, a link would show strangers whatever is added to the album later.
        let share_links = sqlx::query_scalar(
            "SELECT token FROM share_links
             WHERE scope = 'album' AND json_extract(target_ids_json, '$[0]') = ?
               AND revoked_at IS NULL AND (expires_at IS NULL OR expires_at > ?)
             ORDER BY token",
        )
        .bind(member_id)
        .bind(Utc::now().timestamp())
        .fetch_all(tx)
        .await?;
        Ok(Self {
            deleted,
            kept,
            share_links,
        })
    }

    fn preview(&self) -> AlbumDeletionPreview {
        let mut hash = Sha256::new();
        for moment in &self.deleted {
            hash.update(format!("delete {}\n", moment.id));
        }
        for id in &self.kept {
            hash.update(format!("keep {id}\n"));
        }
        for token in &self.share_links {
            hash.update(format!("link {token}\n"));
        }
        let is_video = |m: &&MomentRow| m.media_type == "video";
        let videos = self.deleted.iter().filter(is_video).count();
        AlbumDeletionPreview {
            photos: self.deleted.len() - videos,
            videos,
            kept: self.kept.len(),
            share_links: self.share_links.len(),
            version: hex::encode(hash.finalize()),
        }
    }
}

pub async fn preview_album_deletion(
    State(state): State<AppState>,
    auth: AuthMember,
    Path(member_id): Path<String>,
) -> Result<Json<AlbumDeletionPreview>, AppError> {
    let mut tx = state.db.begin().await?;
    let plan = AlbumDeletion::plan(&mut tx, &auth, &member_id).await?;
    Ok(Json(plan.preview()))
}

/// Refuses when the album is not what the person saw when they confirmed, for example because
/// someone added a photo meanwhile.
pub async fn delete_album(
    State(state): State<AppState>,
    auth: AuthMember,
    Path(member_id): Path<String>,
    Query(query): Query<DeleteAlbumQuery>,
) -> Result<Json<Value>, AppError> {
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let plan = AlbumDeletion::plan(&mut tx, &auth, &member_id).await?;
    if plan.preview().version != query.version {
        return Err(AppError::Conflict(
            "The album changed since it was shown".into(),
        ));
    }

    remove_moments(&mut tx, &plan.deleted).await?;
    for id in &plan.kept {
        sqlx::query("DELETE FROM moment_people WHERE moment_id = ? AND member_id = ?")
            .bind(id)
            .bind(&member_id)
            .execute(&mut *tx)
            .await?;
        relabel_notifications(&mut tx, id).await?;
    }
    for token in &plan.share_links {
        revoke(&mut tx, token).await?;
    }
    tx.commit().await?;
    remove_files(&state, &plan.deleted);
    Ok(Json(json!({ "ok": true })))
}

async fn revoke(tx: &mut SqliteConnection, token: &str) -> Result<(), AppError> {
    sqlx::query("UPDATE share_links SET revoked_at = ? WHERE token = ? AND revoked_at IS NULL")
        .bind(Utc::now().timestamp())
        .bind(token)
        .execute(tx)
        .await?;
    Ok(())
}

/// Whoever has the link can no longer open it. The photos stay in the album.
pub async fn delete_share(
    State(state): State<AppState>,
    auth: AuthMember,
    Path(token): Path<String>,
) -> Result<Json<Value>, AppError> {
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let created_by: String =
        sqlx::query_scalar("SELECT created_by FROM share_links WHERE token = ?")
            .bind(&token)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or_else(|| AppError::NotFound("Share link not found".into()))?;
    if !auth.member.can_change(&created_by) {
        return Err(AppError::Forbidden(
            "Only who made the link or an owner can delete it".into(),
        ));
    }
    revoke(&mut tx, &token).await?;
    tx.commit().await?;
    Ok(Json(json!({ "ok": true })))
}

/// Takes a piece of news off the list; what it is about stays. News of a new photo is on
/// everyone's list, so its poster or an owner decides. A comment or heart is news for one person
/// only, and nobody else gets to see or delete that.
pub async fn delete_notification(
    State(state): State<AppState>,
    auth: AuthMember,
    Path(notification_id): Path<String>,
) -> Result<Json<Value>, AppError> {
    let (author_id, recipient_id): (String, Option<String>) =
        sqlx::query_as("SELECT author_id, recipient_id FROM notifications WHERE id = ?")
            .bind(&notification_id)
            .fetch_optional(&state.db)
            .await?
            .ok_or_else(|| AppError::NotFound("Notification not found".into()))?;
    let allowed = match recipient_id {
        Some(recipient) => recipient == auth.member.id,
        None => auth.member.can_change(&author_id),
    };
    if !allowed {
        return Err(AppError::Forbidden(
            "Only author or owner can delete".into(),
        ));
    }
    sqlx::query("DELETE FROM notifications WHERE id = ?")
        .bind(&notification_id)
        .execute(&state.db)
        .await?;
    Ok(Json(json!({ "ok": true })))
}
