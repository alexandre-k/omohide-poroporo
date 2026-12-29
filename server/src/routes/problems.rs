use axum::{Json, extract::State};

use crate::{
    auth::session::AuthMember,
    error::AppError,
    problems::{self, Explanation},
    state::AppState,
};

/// What is broken, for owners. For everybody else the list is empty: they cannot fix it.
pub async fn list_problems(
    State(state): State<AppState>,
    auth: AuthMember,
) -> Result<Json<Vec<Explanation>>, AppError> {
    if auth.member.role != "owner" {
        return Ok(Json(Vec::new()));
    }
    Ok(Json(problems::open(&state.db).await?))
}
