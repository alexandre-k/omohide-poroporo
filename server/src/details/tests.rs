//! What files say about themselves, from made-up ones, and what the album makes of it.

use axum::body::Bytes;
use serde_json::Value;

use super::{Position, photo, place, read_new_files, video};
use crate::{
    routes::{
        test_drive::{Drive, start_fake_drive},
        timeline_tests::{Album, ids},
    },
    without_metadata::video::sample::boxed,
};

fn seconds(iso: &str) -> i64 {
    chrono::DateTime::parse_from_rfc3339(iso)
        .unwrap()
        .timestamp()
}

enum Field {
    Text(u16, &'static str),
    /// Degrees, minutes and hundredths of seconds.
    Angle(u16, [u32; 3]),
}
use Field::{Angle, Text};

/// Exif with a main, a photo and a position directory, in either byte order.
fn exif(little: bool, main: &[Field], photo: &[Field], gps: &[Field]) -> Vec<u8> {
    let u16s = |n: u16| match little {
        true => n.to_le_bytes(),
        false => n.to_be_bytes(),
    };
    let u32s = |n: u32| match little {
        true => n.to_le_bytes(),
        false => n.to_be_bytes(),
    };
    let size = |fields: usize| (2 + fields * 12 + 4) as u32;
    let photo_at = 8 + size(main.len() + 2);
    let gps_at = photo_at + size(photo.len());
    let mut free = gps_at + size(gps.len());
    let mut out = if little {
        b"II".to_vec()
    } else {
        b"MM".to_vec()
    };
    out.extend(u16s(42));
    out.extend(u32s(8));
    let mut data = Vec::new();
    for (fields, links) in [
        (main, vec![(0x8769, photo_at), (0x8825, gps_at)]),
        (photo, vec![]),
        (gps, vec![]),
    ] {
        out.extend(u16s((fields.len() + links.len()) as u16));
        for field in fields {
            let (tag, kind, count, bytes) = match field {
                Text(tag, text) => {
                    let bytes = [text.as_bytes(), b"\0"].concat();
                    (*tag, 2, bytes.len() as u32, bytes)
                }
                Angle(tag, [d, m, s]) => {
                    let parts = [*d, 1, *m, 1, *s, 100];
                    (*tag, 5, 3, parts.map(u32s).concat())
                }
            };
            out.extend(u16s(tag));
            out.extend(u16s(kind));
            out.extend(u32s(count));
            if bytes.len() <= 4 {
                out.extend(&bytes);
                out.resize(out.len() + 4 - bytes.len(), 0);
            } else {
                out.extend(u32s(free));
                free += bytes.len() as u32;
                data.extend(bytes);
            }
        }
        for (tag, at) in links {
            out.extend(u16s(tag));
            out.extend(u16s(4));
            out.extend(u32s(1));
            out.extend(u32s(at));
        }
        out.extend(u32s(0));
    }
    [out, data].concat()
}

/// A photo taken in Kyoto with an iPhone.
fn kyoto(little: bool) -> Vec<u8> {
    exif(
        little,
        &[Text(0x010F, "Apple"), Text(0x0110, "iPhone 15 Pro")],
        &[Text(0x9003, "2024:08:03 15:20:11")],
        &[
            Text(1, "N"),
            Angle(2, [35, 1, 3700]),
            Text(3, "E"),
            Angle(4, [135, 46, 5200]),
        ],
    )
}

fn jpeg(exif: &[u8]) -> Vec<u8> {
    [b"\xFF\xD8\xFF\xE1\0\0Exif\0\0", exif, b"\xFF\xD9"].concat()
}

#[test]
fn a_photo_says_when_where_and_with_what_it_was_taken() {
    for little in [true, false] {
        for before in [
            b"\xFF\xD8\xFF\xE1\0\0Exif\0\0".as_slice(),
            b"RIFF\0\0\0\0WEBPEXIF\0\0\0\0",
            b"\x89PNG\r\n\x1a\n\0\0\0\0eXIf",
        ] {
            let details = photo::details(&[before, &kyoto(little)].concat());
            assert_eq!(details.taken_at, Some(seconds("2024-08-03T15:20:11+09:00")));
            assert_eq!(details.camera.as_deref(), Some("iPhone 15 Pro"));
            let at = details.position.unwrap();
            assert!((at.latitude - 35.02694).abs() < 1e-4, "{at:?}");
            assert!((at.longitude - 135.78111).abs() < 1e-4, "{at:?}");
        }
    }
}

#[test]
fn a_photo_from_abroad_keeps_its_time_zone_and_its_side_of_the_earth() {
    let file = exif(
        true,
        &[Text(0x010F, "NIKON CORPORATION"), Text(0x0110, "Z 6")],
        &[Text(0x9003, "2024:08:03 23:30:00"), Text(0x9011, "+10:00")],
        &[
            Text(1, "S"),
            Angle(2, [33, 51, 0]),
            Text(3, "W"),
            Angle(4, [70, 30, 0]),
        ],
    );
    let details = photo::details(&jpeg(&file));
    assert_eq!(details.taken_at, Some(seconds("2024-08-03T23:30:00+10:00")));
    assert_eq!(details.position, Position::new(-33.85, -70.5));
    assert_eq!(details.camera.as_deref(), Some("NIKON Z 6"));
}

#[test]
fn a_photo_that_says_nothing_or_nonsense_leaves_everything_open() {
    let nowhere = exif(
        true,
        &[],
        &[Text(0x9003, "0000:00:00 00:00:00")],
        &[
            Text(1, "N"),
            Angle(2, [0, 0, 0]),
            Text(3, "E"),
            Angle(4, [0, 0, 0]),
        ],
    );
    for file in [
        jpeg(&nowhere),
        jpeg(b"II*\0"),
        b"no picture".to_vec(),
        vec![],
    ] {
        assert_eq!(photo::details(&file), Default::default());
    }
    // Cut off anywhere, it is never a crash.
    let whole = jpeg(&kyoto(false));
    for len in 0..whole.len() {
        photo::details(&whole[..len]);
    }
}

/// The description of a film, as iPhones write it.
fn moov() -> Vec<u8> {
    let counted = (seconds("2026-12-28T00:00:00Z") + 2_082_844_800) as u32;
    let mvhd = boxed(b"mvhd", &[&[0; 4], &counted.to_be_bytes(), &[0; 20]]);
    let words = boxed(
        b"meta",
        &[
            b"\0\0+35.0269+135.7811+050.000/\0\0",
            b"2024-08-03T15:20:11+0900\0",
        ],
    );
    boxed(b"moov", &[&mvhd, &words])
}

#[test]
fn a_video_is_dated_by_its_recording_and_knows_its_place() {
    let details = video::details(&moov());
    assert_eq!(details.taken_at, Some(seconds("2024-08-03T15:20:11+09:00")));
    assert_eq!(details.position, Position::new(35.0269, 135.7811));

    let plain = boxed(
        b"mvhd",
        &[&[0; 4], &2_082_844_805u32.to_be_bytes(), &[0; 20]],
    );
    let details = video::details(&plain);
    assert_eq!((details.taken_at, details.position), (Some(5), None));
    assert_eq!(video::details(b""), Default::default());
}

#[test]
fn places_have_the_names_that_people_use() {
    for (latitude, longitude, name) in [
        (35.0269, 135.7811, "京都府 京都市左京区"),
        (35.6595, 139.7005, "東京都 渋谷区"),
        (36.3486, 138.5970, "長野県 軽井沢町"),
        // Its wards changed after these borders were drawn.
        (34.7038, 137.7351, "静岡県 浜松市"),
        (26.2173, 127.7192, "沖縄県 那覇市"),
        // On a pier.
        (35.4527, 139.6490, "神奈川県 横浜市中区"),
        (48.8584, 2.2945, "フランス パリ"),
        (21.2793, -157.8292, "アメリカ ホノルル"),
        (37.5665, 126.9780, "韓国 ソウル特別市"),
        (25.0330, 121.5654, "台湾 台北市"),
        (1.2834, 103.8607, "シンガポール"),
        // In the desert, far from any town.
        (23.0, 11.0, "アルジェリア"),
    ] {
        let at = Position::new(latitude, longitude).unwrap();
        assert_eq!(place::name(at).as_deref(), Some(name));
    }
    assert_eq!(place::name(Position::new(20.0, 170.0).unwrap()), None);
}

struct World {
    album: Album,
    drive: Drive,
}

impl World {
    async fn new() -> Self {
        let (url, drive) = start_fake_drive().await;
        let album = Album::with_drive(&url).await;
        World { album, drive }
    }

    /// Posted at `posted`, dated `captured`, with this file in Drive.
    async fn add(&self, name: &str, kind: &str, file: Vec<u8>, captured: i64, posted: i64) {
        let id = {
            let mut drive = self.drive.lock();
            let id = drive.add(name, "image/jpeg", "root");
            drive.nodes.get_mut(&id).unwrap().content = Bytes::from(file);
            id
        };
        self.album.add(name, kind, "sora", captured, posted).await;
        sqlx::query("UPDATE moments SET object_key = ? WHERE id = ?")
            .bind(id)
            .bind(name)
            .execute(&self.album.state.db)
            .await
            .unwrap();
    }

    async fn moment(&self, id: &str) -> Value {
        self.album.get(&format!("/api/moments/{id}")).await
    }
}

const POSTED: i64 = 1_798_500_000;

#[tokio::test]
async fn photos_from_before_get_their_date_and_place_and_move_in_the_timeline() {
    let w = World::new().await;
    w.add("old", "photo", jpeg(&kyoto(true)), POSTED, POSTED)
        .await;
    w.add(
        "plain",
        "photo",
        b"no exif".to_vec(),
        POSTED - 5,
        POSTED - 5,
    )
    .await;
    let film = [
        boxed(b"ftyp", &[b"isom"]),
        boxed(b"mdat", &[&[1; 5000]]),
        moov(),
    ]
    .concat();
    w.add("film", "video", film, POSTED + 5, POSTED + 5).await;

    let before = w.moment("old").await;
    assert_eq!(before["date_known"], false);
    assert_eq!(before["place"], Value::Null);

    read_new_files(&w.album.state).await.unwrap();

    let taken = seconds("2024-08-03T15:20:11+09:00");
    for id in ["old", "film"] {
        let moment = w.moment(id).await;
        assert_eq!(moment["captured_at"], taken, "{id}");
        assert_eq!(moment["date_known"], true);
        assert_eq!(moment["place"], "京都府 京都市左京区");
        // Only to about a kilometre.
        assert_eq!(moment["latitude"], 35.03);
        assert_eq!(moment["longitude"], 135.78);
    }
    assert_eq!(w.moment("old").await["camera"], "iPhone 15 Pro");
    let plain = w.moment("plain").await;
    assert_eq!(
        (&plain["date_known"], &plain["place"]),
        (&false.into(), &Value::Null)
    );
    assert_eq!(
        ids(&w.album.get("/api/moments").await),
        ["plain", "film", "old"]
    );
    let found = w.album.get("/api/moments?text=%E4%BA%AC%E9%83%BD").await;
    assert_eq!(ids(&found), ["film", "old"]);

    // Each file is read once.
    let read = w.drive.lock().downloaded;
    read_new_files(&w.album.state).await.unwrap();
    assert_eq!(w.drive.lock().downloaded, read);
}

#[tokio::test]
async fn a_date_that_someone_set_stays() {
    let w = World::new().await;
    let set = seconds("2001-01-01T00:00:00+09:00");
    w.add("set", "photo", jpeg(&kyoto(true)), set, POSTED).await;
    read_new_files(&w.album.state).await.unwrap();
    let moment = w.moment("set").await;
    assert_eq!(moment["captured_at"], set);
    assert_eq!(moment["place"], "京都府 京都市左京区");
}

#[tokio::test]
async fn a_file_that_cannot_be_read_now_is_read_later_and_holds_up_no_other() {
    let w = World::new().await;
    w.add("fine", "photo", jpeg(&kyoto(true)), POSTED, POSTED)
        .await;
    w.add("away", "photo", jpeg(&kyoto(true)), POSTED + 1, POSTED + 1)
        .await;
    let key: String = sqlx::query_scalar("SELECT object_key FROM moments WHERE id = 'away'")
        .fetch_one(&w.album.state.db)
        .await
        .unwrap();
    let node = w.drive.lock().nodes.remove(&key).unwrap();
    read_new_files(&w.album.state).await.unwrap();
    assert_eq!(w.moment("fine").await["place"], "京都府 京都市左京区");
    assert_eq!(w.moment("away").await["place"], Value::Null);

    w.drive.lock().nodes.insert(key, node);
    read_new_files(&w.album.state).await.unwrap();
    assert_eq!(w.moment("away").await["place"], "京都府 京都市左京区");
}
