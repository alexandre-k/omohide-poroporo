//! The people in the album. Owners manage them in the album (see `routes::family`).
//!
//! Before that they were a setting, `FAMILY_MEMBERS`: one person per line,
//! `id, role, short name, full name`. The full name can be left out. An album from that time reads
//! it once more, so the parser stays. The names are private, so errors name the line only.

use std::collections::HashSet;

use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FamilyRole {
    /// Can log in, can edit and delete what anyone made, and manages the family.
    Owner,
    /// Can log in.
    Member,
    /// Has an album and can be tagged, but cannot log in (a small child, a pet).
    Album,
}

impl FamilyRole {
    pub fn can_login(self) -> bool {
        self != FamilyRole::Album
    }

    pub fn db_role(self) -> &'static str {
        match self {
            FamilyRole::Owner => "owner",
            FamilyRole::Member | FamilyRole::Album => "member",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            FamilyRole::Owner => "オーナー · 即時通知",
            FamilyRole::Member => "メンバー · 即時通知",
            FamilyRole::Album => "アルバム対象",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FamilyMember {
    pub id: String,
    pub role: FamilyRole,
    pub short_name: String,
    /// Empty when nobody gave one.
    pub full_name: String,
}

/// Blank lines and lines starting with `#` are skipped. The Japanese commas an IME
/// produces separate fields too.
pub fn parse_members(raw: &str) -> Result<Vec<FamilyMember>> {
    let mut members: Vec<FamilyMember> = Vec::new();
    let mut ids = HashSet::new();

    for (idx, line) in raw.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let n = idx + 1;
        let fields: Vec<&str> = line.split([',', '，', '、']).map(str::trim).collect();
        let (id, role, short_name, full_name) = match fields[..] {
            [id, role, short_name] => (id, role, short_name, ""),
            [id, role, short_name, full_name] => (id, role, short_name, full_name),
            _ => bail!(
                "FAMILY_MEMBERS line {n}: expected 3 or 4 comma-separated fields \
                 (id, role, short name and, if you like, full name), found {}",
                fields.len()
            ),
        };
        let id_ok = (1..=32).contains(&id.len())
            && id
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
        if !id_ok {
            bail!("FAMILY_MEMBERS line {n}: the id must be 1 to 32 of a-z, 0-9 and '-'");
        }
        if !ids.insert(id.to_string()) {
            bail!("FAMILY_MEMBERS line {n}: the id is already used on an earlier line");
        }
        let role = match role.to_ascii_lowercase().as_str() {
            "owner" => FamilyRole::Owner,
            "member" => FamilyRole::Member,
            "album" => FamilyRole::Album,
            _ => bail!("FAMILY_MEMBERS line {n}: the role must be owner, member or album"),
        };
        if short_name.is_empty() {
            bail!("FAMILY_MEMBERS line {n}: the short name is needed");
        }
        members.push(FamilyMember {
            id: id.to_string(),
            role,
            short_name: short_name.to_string(),
            full_name: full_name.to_string(),
        });
    }

    if !members.iter().any(|m| m.role == FamilyRole::Owner) {
        bail!("FAMILY_MEMBERS needs at least one person with the role owner");
    }
    Ok(members)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_roles_comments_and_japanese_commas() {
        let members = parse_members(
            "# our family\n\nhanako, owner, はなこ, 見本 花子\n  taro、member、たろう、見本 太郎\nsora, Album, そら, 見本 そら\n",
        )
        .unwrap();
        let got: Vec<_> = members
            .iter()
            .map(|m| (m.id.as_str(), m.role, m.full_name.as_str()))
            .collect();
        assert_eq!(
            got,
            [
                ("hanako", FamilyRole::Owner, "見本 花子"),
                ("taro", FamilyRole::Member, "見本 太郎"),
                ("sora", FamilyRole::Album, "見本 そら"),
            ]
        );
        assert!(!FamilyRole::Album.can_login());
    }

    #[test]
    fn the_full_name_can_be_left_out() {
        for line in ["hanako, owner, はなこ", "hanako, owner, はなこ, "] {
            let members = parse_members(line).unwrap();
            assert_eq!(members[0].short_name, "はなこ");
            assert_eq!(members[0].full_name, "");
        }
    }

    #[test]
    fn errors_name_the_line_and_never_the_person() {
        for (raw, expected) in [
            ("hanako, 花子", "line 1: expected 3 or 4"),
            (
                "a, owner, 花子, 花子\na, member, 花子, 花子",
                "line 2: the id is already",
            ),
            ("花子, owner, 花子, 花子", "line 1: the id must"),
            ("a, admin, 花子, 花子", "line 1: the role must"),
            ("a, owner, , 花子", "line 1: the short name"),
            ("a, member, 花子, 花子", "at least one person"),
            ("", "at least one person"),
        ] {
            let err = parse_members(raw).unwrap_err().to_string();
            assert!(err.contains(expected), "{raw:?} gave {err}");
            assert!(!err.contains("花子"));
        }
    }
}
