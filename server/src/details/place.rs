//! The name of a place, from borders that come with this program (see server/places/build.py).
//! A map service would learn where the family has been.

use super::Position;

/// Municipalities, with the prefecture in front.
const JAPAN: &[u8] = include_bytes!("../../places/japan.bin");
const COUNTRIES: &[u8] = include_bytes!("../../places/countries.bin");
const CITIES: &[u8] = include_bytes!("../../places/cities.bin");
/// Of a degree, in the files.
const SCALE: f64 = 10_000.0;
const KM_PER_DEGREE: f64 = 111.2;
/// The borders are simplified: a beach or a pier can lie outside.
const COAST_KM: f64 = 5.0;
/// A city further away says little about the place.
const CITY_KM: f64 = 50.0;

/// 京都府 京都市左京区, or フランス パリ abroad. None on the open sea.
pub fn name(at: Position) -> Option<String> {
    let japan = Reader(JAPAN).nearest_area(at)?;
    if japan.km == 0.0 {
        return Some(japan.name.into());
    }
    let country = Reader(COUNTRIES).nearest_area(at)?;
    if country.km == 0.0 || country.km < japan.km {
        if country.km > COAST_KM * 4.0 {
            return None;
        }
        let city = Reader(CITIES).nearest_city(at, country.index);
        return Some(match city {
            // Singapore is both.
            Some(city) if city != country.name => format!("{} {city}", country.name),
            _ => country.name.into(),
        });
    }
    (japan.km <= COAST_KM).then(|| japan.name.into())
}

struct Area {
    index: i64,
    name: &'static str,
    /// 0 inside.
    km: f64,
}

/// Walks through a file. They are made together with this program, so they are never damaged.
struct Reader(&'static [u8]);

impl Reader {
    fn unsigned(&mut self) -> i64 {
        let mut value = 0;
        for shift in (0..).step_by(7) {
            let byte = self.0[0];
            self.0 = &self.0[1..];
            value |= i64::from(byte & 0x7F) << shift;
            if byte < 0x80 {
                break;
            }
        }
        value
    }

    fn number(&mut self) -> i64 {
        let value = self.unsigned();
        (value >> 1) ^ -(value & 1)
    }

    fn text(&mut self) -> &'static str {
        let len = self.number() as usize;
        let (text, rest) = self.0.split_at(len);
        self.0 = rest;
        std::str::from_utf8(text).expect("a place name")
    }

    /// The area that holds the point, or the one that comes closest.
    fn nearest_area(mut self, at: Position) -> Option<Area> {
        let flat = Flat::around(at);
        let mut nearest: Option<Area> = None;
        for index in 0..self.number() {
            let name = self.text();
            let mut inside = false;
            let mut km = f64::MAX;
            for _ in 0..self.number() {
                let (mut lon, mut lat) = (0, 0);
                let mut before: Option<(f64, f64)> = None;
                for _ in 0..self.number() {
                    lon += self.number();
                    lat += self.number();
                    let point = flat.km_from_here(lon, lat);
                    if let Some(before) = before {
                        // An odd number of borders to the east: inside. Holes count by themselves.
                        inside ^= crosses_east(before, point);
                        km = km.min(distance_to_line(before, point));
                    }
                    before = Some(point);
                }
            }
            if inside {
                km = 0.0;
            }
            if nearest.as_ref().is_none_or(|n| km < n.km) {
                nearest = Some(Area { index, name, km });
            }
            if inside {
                break;
            }
        }
        nearest
    }

    fn nearest_city(mut self, at: Position, country: i64) -> Option<&'static str> {
        let flat = Flat::around(at);
        let mut nearest = (CITY_KM, None);
        for _ in 0..self.number() {
            let name = self.text();
            let in_country = self.number() == country;
            let (x, y) = flat.km_from_here(self.number(), self.number());
            let km = x.hypot(y);
            if in_country && km < nearest.0 {
                nearest = (km, Some(name));
            }
        }
        nearest.1
    }
}

/// The earth around a point as if it were flat, which is right nearby and enough to compare.
struct Flat {
    at: Position,
    km_per_degree_east: f64,
}

impl Flat {
    fn around(at: Position) -> Self {
        let km_per_degree_east = KM_PER_DEGREE * at.latitude.to_radians().cos().max(0.01);
        Self {
            at,
            km_per_degree_east,
        }
    }

    fn km_from_here(&self, lon: i64, lat: i64) -> (f64, f64) {
        (
            (lon as f64 / SCALE - self.at.longitude) * self.km_per_degree_east,
            (lat as f64 / SCALE - self.at.latitude) * KM_PER_DEGREE,
        )
    }
}

/// Whether a line from here straight to the east meets the one from `a` to `b`.
fn crosses_east(a: (f64, f64), b: (f64, f64)) -> bool {
    (a.1 > 0.0) != (b.1 > 0.0) && a.0 - a.1 * (b.0 - a.0) / (b.1 - a.1) > 0.0
}

fn distance_to_line(a: (f64, f64), b: (f64, f64)) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let length = dx * dx + dy * dy;
    let along = if length == 0.0 {
        0.0
    } else {
        (-(a.0 * dx + a.1 * dy) / length).clamp(0.0, 1.0)
    };
    (a.0 + along * dx).hypot(a.1 + along * dy)
}
