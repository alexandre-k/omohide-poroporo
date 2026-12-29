//! Finds moments by the words written with them, before or after posting, by who is in them,
//! and by where they were taken.
//!
//! Japanese has no spaces between words and many words are one or two characters long, which
//! SQLite's text index cannot look up. What a family writes is little enough to read through.

use sqlx::SqlitePool;
use unicode_normalization::UnicodeNormalization;

/// What the app writes when someone posts without a caption.
const NO_CAPTION: &str = "新しい思い出を追加しました。";

/// The moments that fit every word of `text`, or None when there is nothing to look for.
pub async fn find_moments(db: &SqlitePool, text: &str) -> Result<Option<Vec<String>>, sqlx::Error> {
    let text = fold(text);
    let words: Vec<&str> = text.split_whitespace().collect();
    if words.is_empty() {
        return Ok(None);
    }

    let moments: Vec<(String, String, String, String, String)> = sqlx::query_as(
        "SELECT m.id,
                CASE WHEN m.caption = ? THEN '' ELSE m.caption END,
                COALESCE((SELECT group_concat(c.body, char(10))
                          FROM comments c
                          WHERE c.moment_id = m.id), ''),
                COALESCE((SELECT group_concat(
                                     p.short_name || char(10) || p.full_name || char(10)
                                     || replace(replace(p.full_name, ' ', ''), '　', ''), char(10))
                          FROM moment_people mp
                          JOIN members p ON p.id = mp.member_id AND p.retired = 0
                          WHERE mp.moment_id = m.id), ''),
                COALESCE(m.place || char(10) || replace(m.place, ' ', ''), '')
         FROM moments m",
    )
    .bind(NO_CAPTION)
    .fetch_all(db)
    .await?;

    Ok(Some(
        moments
            .into_iter()
            .filter(|(_, caption, comments, people, place)| {
                let written = fold(&format!("{caption}\n{comments}\n{people}\n{place}"));
                words.iter().all(|word| written.contains(word))
            })
            .map(|(id, ..)| id)
            .collect(),
    ))
}

/// Makes spellings equal that a person would call the same: full and half width, upper and lower
/// case, katakana and hiragana.
fn fold(text: &str) -> String {
    text.nfkc()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'ァ'..='ヶ' => char::from_u32(c as u32 - 0x60).unwrap_or(c),
            _ => c,
        })
        .collect()
}
