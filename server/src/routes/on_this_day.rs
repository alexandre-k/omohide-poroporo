use axum::{
    Json,
    extract::{Query, State},
};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

use crate::{auth::session::AuthMember, error::AppError, on_this_day, state::AppState};

use super::moments::{MomentDto, hydrate_moments};

#[derive(Debug, Deserialize)]
pub struct OnThisDayQuery {
    /// Unset: today in Japan. The LINE message links to its own day, for whoever opens it later.
    pub day: Option<NaiveDate>,
}

#[derive(Debug, Serialize)]
pub struct OnThisDayResponse {
    pub day: NaiveDate,
    pub years: Vec<YearDto>,
}

#[derive(Debug, Serialize)]
pub struct YearDto {
    pub year: i32,
    pub years_ago: i32,
    pub moments: Vec<MomentDto>,
}

pub async fn get_on_this_day(
    State(state): State<AppState>,
    _auth: AuthMember,
    Query(query): Query<OnThisDayQuery>,
) -> Result<Json<OnThisDayResponse>, AppError> {
    let day = query.day.unwrap_or_else(on_this_day::today);
    let moments = on_this_day::moments_on(&state.db, day).await?;
    let mut years = Vec::new();
    for year in on_this_day::by_year(moments, day) {
        years.push(YearDto {
            year: year.year,
            years_ago: year.years_ago,
            moments: hydrate_moments(&state, year.moments).await?,
        });
    }
    Ok(Json(OnThisDayResponse { day, years }))
}
