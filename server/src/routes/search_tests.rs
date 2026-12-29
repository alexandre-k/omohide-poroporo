//! Finding a photo by the words written with it or by who is in it.

use super::timeline_tests::{Album, ids};

impl Album {
    /// A photo with a caption, taken at second `at`.
    async fn photo(&self, id: &str, person: &str, at: i64, caption: &str) {
        self.add(id, "photo", person, at, at).await;
        sqlx::query("UPDATE moments SET caption = ? WHERE id = ?")
            .bind(caption)
            .bind(id)
            .execute(&self.state.db)
            .await
            .unwrap();
    }

    async fn find(&self, text: &str) -> Vec<String> {
        self.find_with(text, "").await
    }

    async fn find_with(&self, text: &str, more: &str) -> Vec<String> {
        let uri = format!("/api/moments?text={}{more}", urlencoding::encode(text));
        ids(&self.get(&uri).await)
    }
}

#[tokio::test]
async fn words_are_found_inside_japanese_text_however_they_are_typed() {
    let album = Album::new().await;
    album.photo("sea", "sora", 1, "家族で海に行った日").await;
    album.photo("camera", "sora", 2, "新しいカメラで撮影").await;
    album
        .photo("park", "sora", 3, "ガーデンParkで100メートル走")
        .await;

    for (typed, expected) in [
        ("海", "sea"),
        ("行った", "sea"),
        ("カメラ", "camera"),
        ("かめら", "camera"),
        ("ｶﾒﾗ", "camera"),
        ("ｶﾞｰﾃﾞﾝ", "park"),
        ("park", "park"),
        ("ＰＡＲＫ", "park"),
        ("１００めーとる", "park"),
    ] {
        assert_eq!(album.find(typed).await, [expected], "{typed}");
    }
    assert_eq!(album.find("山").await.len(), 0);
    // Not patterns: these signs stand for themselves.
    assert_eq!(album.find("%").await.len(), 0);
    assert_eq!(album.find("_").await.len(), 0);
    // Nothing typed is no search.
    assert_eq!(album.find(" 　").await.len(), 3);
}

#[tokio::test]
async fn every_word_has_to_fit_and_a_word_can_be_the_name_of_someone_in_the_photo() {
    let album = Album::new().await;
    album.photo("sora-sea", "sora", 1, "はじめての海").await;
    album.photo("taro-sea", "taro", 2, "夏の海").await;
    album.photo("sora-snow", "sora", 3, "雪だるま").await;

    assert_eq!(album.find("海").await, ["taro-sea", "sora-sea"]);
    assert_eq!(album.find("そら").await, ["sora-snow", "sora-sea"]);
    assert_eq!(album.find("ソラ　海").await, ["sora-sea"]);
    assert_eq!(album.find("見本 太郎").await, ["taro-sea"]);
    assert_eq!(album.find("見本太郎").await, ["taro-sea"]);
    // Everything was posted by hanako, who is in none of them.
    assert_eq!(album.find("花子").await.len(), 0);
}

#[tokio::test]
async fn the_words_people_and_date_narrow_the_search_together() {
    let album = Album::new().await;
    album.photo("old", "sora", 100, "運動会").await;
    album.photo("new", "sora", 200, "運動会").await;
    album.photo("taro", "taro", 150, "運動会").await;
    album.photo("other", "sora", 120, "遠足").await;

    assert_eq!(
        album.find_with("運動会", "&person=sora").await,
        ["new", "old"]
    );
    assert_eq!(
        album.find_with("運動会", "&person=sora&before=180").await,
        ["old"]
    );
    let uri = format!(
        "/api/moments?limit=1&text={}",
        urlencoding::encode("運動会")
    );
    assert_eq!(album.get(&uri).await["total"], 3);
    assert_eq!(album.pages(&uri).await, [["new"], ["taro"], ["old"]]);
}

#[tokio::test]
async fn the_sentence_put_in_for_an_empty_caption_is_not_searched() {
    let album = Album::new().await;
    album
        .photo("no-words", "sora", 1, "新しい思い出を追加しました。")
        .await;
    album.photo("words", "sora", 2, "夏の思い出").await;
    assert_eq!(album.find("思い出").await, ["words"]);
    assert_eq!(album.find("そら").await, ["words", "no-words"]);
}

#[tokio::test]
async fn what_the_family_wrote_under_a_photo_is_found_too() {
    let album = Album::new().await;
    album.photo("race", "sora", 1, "運動会").await;
    album.photo("other", "sora", 2, "運動会").await;
    sqlx::raw_sql(
        "INSERT INTO comments (id, moment_id, member_id, body, created_at) VALUES
           ('c-1', 'race', 'taro', 'リレーの一等賞！', 1),
           ('c-2', 'race', 'hanako', '転ばなくてよかった', 2)",
    )
    .execute(&album.state.db)
    .await
    .unwrap();
    assert_eq!(album.find("りれー").await, ["race"]);
    assert_eq!(album.find("一等 よかった 運動会").await, ["race"]);
}
