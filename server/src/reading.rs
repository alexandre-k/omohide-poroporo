//! Puts names in あいうえお order.
//!
//! Kanji do not say how they are read, so a name that is not all kana needs its reading from the
//! family. People without one come last, in the order in which they were added.

use unicode_normalization::UnicodeNormalization;

/// The columns of the kana table: what a long vowel mark after one of these stands for.
const VOWELS: [(char, &str); 5] = [
    ('あ', "あかさたなはまやらわ"),
    ('い', "いきしちにひみりゐ"),
    ('う', "うくすつぬふむゆる"),
    ('え', "えけせてねへめれゑ"),
    ('お', "おこそとのほもよろを"),
];
const SMALL: &str = "ぁぃぅぇぉっゃゅょゎゕゖ";
const LARGE: &str = "あいうえおつやゆよわかけ";

/// Whether the name has letters that do not say how they are read. The page asks the same
/// question (src/reading.ts).
pub fn needs_reading(name: &str) -> bool {
    name.nfkc()
        .any(|c| c.is_alphabetic() && !matches!(c, 'ぁ'..='ゖ' | 'ゝ'..='ゟ' | 'ァ'..='ヿ'))
}

/// The reading in hiragana, however the kana were typed. None when it has anything else in it.
pub fn tidy_reading(typed: &str) -> Option<String> {
    let kana: String = typed.nfkc().map(to_hiragana).collect();
    let words = kana.split_whitespace().collect::<Vec<_>>().join(" ");
    words
        .chars()
        .all(|c| matches!(c, 'ぁ'..='ゖ' | 'ゝ' | 'ゞ' | 'ー' | '・' | ' ' | '0'..='9'))
        .then_some(words)
}

/// Text that sorts like the name. First only the kana count, then が comes after か, and っ before
/// つ. Hiragana and katakana are the same.
pub fn sort_key(short_name: &str, reading: &str) -> String {
    let name = if reading.is_empty() {
        short_name
    } else {
        reading
    };
    let mut kana: Vec<char> = Vec::new();
    let mut details: Vec<u8> = Vec::new();
    // Takes が apart into か and its mark.
    for c in name.nfkd().map(to_hiragana) {
        let detail = match c {
            '\u{3099}' | '\u{309A}' => {
                if let Some(last) = details.last_mut() {
                    *last += if c == '\u{3099}' { 2 } else { 4 };
                }
                continue;
            }
            _ => u8::from(!SMALL.contains(c)),
        };
        let plain = match c {
            'ー' => kana.last().and_then(|last| {
                let column = VOWELS.iter().find(|(_, column)| column.contains(*last));
                column.map(|(vowel, _)| *vowel)
            }),
            'ゝ' => kana.last().copied(),
            'ぁ'..='ゖ' => Some(
                SMALL
                    .chars()
                    .position(|small| small == c)
                    .and_then(|i| LARGE.chars().nth(i))
                    .unwrap_or(c),
            ),
            '0'..='9' => Some(c),
            _ => None,
        };
        if let Some(plain) = plain {
            kana.push(plain);
            details.push(detail);
        }
    }
    if kana.is_empty() || needs_reading(name) {
        return "1".into();
    }
    let kana: String = kana.into_iter().collect();
    let details: String = details.iter().map(|d| char::from(b'0' + d)).collect();
    // The space sorts before every kana, so あき comes before あきこ.
    format!("0{kana} {details}")
}

fn to_hiragana(c: char) -> char {
    match c {
        'ァ'..='ヶ' | 'ヽ' | 'ヾ' => char::from_u32(c as u32 - 0x60).unwrap_or(c),
        _ => c,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_go_in_the_order_of_a_japanese_dictionary() {
        let sorted = [
            "あき",
            "アキ1",
            "あき2",
            "あきこ",
            "おかあさん",
            "おとうさん",
            "おばあちゃん",
            "カッコ",
            "かつこ",
            "がつこ",
            "さくら",
            "じろう",
            "ジロー",
            "すず",
            "すゞえ",
            "はは",
            "はば",
            "ばば",
            "ぱぱ",
            "ママ",
            "ﾕｷ",
            "ゆき🌸え",
            "よ",
            "わ",
            "ゐ",
            "を",
            "ん",
        ];
        for pair in sorted.windows(2) {
            let keys = [sort_key(pair[0], ""), sort_key(pair[1], "")];
            assert!(keys[0] < keys[1], "{pair:?} gave {keys:?}");
        }
    }

    #[test]
    fn spellings_of_one_name_are_the_same() {
        let key = sort_key("ばあば", "");
        for same in [
            "バアバ",
            "ﾊﾞｱﾊﾞ",
            "は\u{3099}あは\u{3099}",
            "ばあば♪",
            "ばーば",
        ] {
            assert_eq!(sort_key(same, ""), key, "{same}");
        }
        assert_eq!(sort_key("馬場", "ばあば"), key);
    }

    #[test]
    fn a_name_without_a_reading_comes_last() {
        for name in ["花子", "はな子", "佐々木", "Anna", "Ａｎｎａ", "🌸"] {
            assert_eq!(sort_key(name, ""), "1", "{name}");
        }
        assert!(sort_key("を", "") < sort_key("花子", ""));
        assert!(sort_key("花子", "はなこ") < sort_key("ひろ", ""));
        for (name, needs) in [
            ("花子", true),
            ("はな子", true),
            ("Anna", true),
            ("はなこ", false),
            ("ジロー", false),
            ("ﾊﾅｺ", false),
            ("みすゞ 2", false),
            ("ママ・パパ🌸", false),
        ] {
            assert_eq!(needs_reading(name), needs, "{name}");
        }
    }

    #[test]
    fn a_reading_is_kept_in_hiragana_and_nothing_else() {
        for (typed, kept) in [
            ("はなこ", Some("はなこ")),
            (" ミホン　ﾊﾅｺ ", Some("みほん はなこ")),
            ("ジロー", Some("じろー")),
            ("", Some("")),
            ("花子", None),
            ("hanako", None),
            ("はな\u{7}こ", None),
        ] {
            assert_eq!(tidy_reading(typed).as_deref(), kept, "{typed:?}");
        }
    }
}
