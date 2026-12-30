//! What can go wrong, how long it may last before it matters, and how an owner reads about it.

use chrono::{DateTime, TimeDelta, Utc};
use serde::Serialize;

use crate::backup::japan;

const HELP_URL: &str =
    "https://github.com/alexandre-k/omohide-poroporo/blob/main/README.ja.md#when-something-breaks";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    /// Google turned the refresh token down. It stays that way until someone makes a new one.
    DriveRefused,
    DriveUnreachable,
    DriveSpace,
    Backup,
    Disk,
    LineRefused,
    LineUnreachable,
    LineQuota,
    /// An owner has not added the album's LINE account as a friend, or has blocked it.
    LineFriend,
}

/// For the album. The LINE message is made of the same words.
#[derive(Debug, Serialize)]
pub struct Explanation {
    pub id: &'static str,
    pub title: &'static str,
    pub happened: String,
    pub means: &'static str,
    pub fix: &'static str,
    pub help_url: &'static str,
}

impl Problem {
    pub const ALL: [Problem; 9] = [
        Problem::DriveRefused,
        Problem::DriveUnreachable,
        Problem::DriveSpace,
        Problem::Backup,
        Problem::Disk,
        Problem::LineRefused,
        Problem::LineUnreachable,
        Problem::LineQuota,
        Problem::LineFriend,
    ];

    /// As it is written in the database.
    pub fn code(self) -> &'static str {
        match self {
            Problem::DriveRefused => "drive_refused",
            Problem::DriveUnreachable => "drive_unreachable",
            Problem::DriveSpace => "drive_space",
            Problem::Backup => "backup",
            Problem::Disk => "disk",
            Problem::LineRefused => "line_refused",
            Problem::LineUnreachable => "line_unreachable",
            Problem::LineQuota => "line_quota",
            Problem::LineFriend => "line_friend",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.code() == code)
    }

    pub fn area(self) -> &'static str {
        match self {
            Problem::DriveRefused | Problem::DriveUnreachable => "drive",
            Problem::LineRefused | Problem::LineUnreachable => "line",
            other => other.code(),
        }
    }

    /// How long it has to last. One failed check is not enough, except for a count that is used up.
    pub fn patience(self) -> TimeDelta {
        match self {
            Problem::DriveRefused | Problem::LineRefused | Problem::Disk => TimeDelta::minutes(15),
            Problem::DriveSpace | Problem::LineFriend => TimeDelta::hours(1),
            Problem::DriveUnreachable | Problem::LineUnreachable => TimeDelta::hours(3),
            // Due at 03:00 and tried again every hour, so this is 09:00.
            Problem::Backup => TimeDelta::hours(6),
            Problem::LineQuota => TimeDelta::zero(),
        }
    }

    /// Whether it asks for something else of the owner than `other`, which may pass by itself.
    pub fn is_worse_than(self, other: Problem) -> bool {
        matches!(
            (self, other),
            (Problem::DriveRefused, Problem::DriveUnreachable)
                | (Problem::LineRefused, Problem::LineUnreachable)
        )
    }

    /// Problems with LINE cannot be told on LINE.
    pub fn goes_to_line(self) -> bool {
        match self {
            Problem::DriveRefused
            | Problem::DriveUnreachable
            | Problem::DriveSpace
            | Problem::Backup
            | Problem::Disk => true,
            Problem::LineRefused
            | Problem::LineUnreachable
            | Problem::LineQuota
            | Problem::LineFriend => false,
        }
    }

    pub fn explain(self, since: DateTime<Utc>) -> Explanation {
        let since = japan(since).format("%-m月%-d日 %-H:%M");
        let (title, happened, means, fix) = match self {
            Problem::DriveRefused => (
                "Google Driveとの接続が切れました",
                format!("{since}ごろから、Googleがアルバムからの接続を受け付けていません。"),
                "つながるまで、写真や動画を見ることも追加することもできず、毎日のバックアップも止まります。\
                 Google Driveにある写真や動画は消えていません。",
                "Googleのトークンを新しく作り、サーバーの設定にあるGDRIVE_REFRESH_TOKENを入れ替えてください。",
            ),
            Problem::DriveUnreachable => (
                "Google Driveにつながりません",
                format!("{since}ごろから、Google Driveとやり取りができていません。"),
                "つながるまで、写真や動画を見ることも追加することもできず、毎日のバックアップも止まります。\
                 Google Driveにある写真や動画は消えていません。",
                "Google側の障害なら、待っていれば直ります。\
                 ほかのGoogleのサービスが使えるのに直らないときは、サーバーのネットワークとログを確認してください。",
            ),
            Problem::DriveSpace => (
                "Google Driveの空き容量が残りわずかです",
                "Google Driveの空きが5GBを切りました。".into(),
                "いっぱいになると、新しい写真や動画も毎日のバックアップも保存できなくなります。\
                 今ある写真や動画はそのまま見られます。",
                "Google DriveやGmailのいらないものを消してゴミ箱も空にするか、Googleの容量を増やしてください。",
            ),
            Problem::Backup => (
                "毎日のバックアップが保存できていません",
                format!(
                    "{since}ごろから、アルバムの記録（だれが写っているか、説明文など）のバックアップを\
                     保存できていません。"
                ),
                "写真や動画そのものはGoogle Driveにあり、消えません。\
                 ただ、このままサーバーが壊れると、最後のバックアップより後の記録は元に戻せません。",
                "サーバーのログで「database backup FAILED」の行を探し、書かれている原因を直してください。\
                 直れば、1時間以内に自動で保存されます。",
            ),
            Problem::Disk => (
                "サーバーの空き容量が残りわずかです",
                "アルバムの記録を置いているサーバーのディスクが、いっぱいになりかけています。".into(),
                "いっぱいになると、ログインも投稿もできなくなり、毎日のバックアップも止まります。\
                 写真や動画そのものはGoogle Driveにあり、消えません。",
                "サーバーのディスクからいらないファイルを消すか、容量を増やしてください。",
            ),
            Problem::LineRefused => (
                "LINEでお知らせを送れません",
                format!("{since}ごろから、LINEがアルバムからの送信を受け付けていません。"),
                "新しい写真のお知らせが、家族のLINEに届いていません。アルバムはいつもどおり使えます。",
                "LINE Developersでチャネルアクセストークンを新しく作り、\
                 サーバーの設定にあるLINE_MESSAGING_CHANNEL_ACCESS_TOKENを入れ替えてください。",
            ),
            Problem::LineUnreachable => (
                "LINEにつながりません",
                format!("{since}ごろから、LINEとやり取りができていません。"),
                "新しい写真のお知らせが、家族のLINEに届いていません。アルバムはいつもどおり使えます。",
                "LINE側の障害なら、待っていれば直ります。\
                 LINEがふつうに使えるのに直らないときは、サーバーのネットワークとログを確認してください。",
            ),
            Problem::LineQuota => (
                "今月LINEで送れる数を使い切りました",
                "LINEで今月あと何通送れるかを調べたところ、家族みんなに送る分が残っていません。".into(),
                "来月になるまで、新しい写真のお知らせがLINEに届きません。アルバムはいつもどおり使えます。",
                "急がなければ、来月また自動で届き始めます。\
                 今月も送りたいときは、LINE公式アカウントのプランを変えてください。",
            ),
            Problem::LineFriend => (
                "LINEのお知らせが届かない管理者がいます",
                "アルバムのLINE公式アカウントを友だちに追加していないか、ブロックしている管理者がいます。"
                    .into(),
                "その人のLINEには、新しい写真のお知らせも、アルバムに問題が起きたときのお知らせも届きません。",
                "LINEで公式アカウントを友だちに追加するか、ブロックを解除してください。",
            ),
        };
        Explanation {
            id: self.area(),
            title,
            happened,
            means,
            fix,
            help_url: HELP_URL,
        }
    }

    pub fn alert(self, since: DateTime<Utc>) -> String {
        let Explanation {
            title,
            happened,
            means,
            fix,
            help_url,
            ..
        } = self.explain(since);
        message(
            title,
            &format!("{happened}\n\n{means}\n\n【直し方】\n{fix}\n{help_url}"),
        )
    }

    pub fn all_clear(self) -> String {
        match self {
            Problem::DriveRefused | Problem::DriveUnreachable => message(
                "Google Driveとの接続が戻りました",
                "写真や動画を見ることも追加することも、またできるようになりました。",
            ),
            Problem::DriveSpace => message(
                "Google Driveの空き容量が戻りました",
                "新しい写真や動画も毎日のバックアップも、このまま保存できます。",
            ),
            Problem::Backup => message(
                "毎日のバックアップが保存できるようになりました",
                "新しいバックアップをGoogle Driveに保存しました。",
            ),
            Problem::Disk => message(
                "サーバーの空き容量が戻りました",
                "ログインも投稿も、このままいつもどおり使えます。",
            ),
            Problem::LineRefused
            | Problem::LineUnreachable
            | Problem::LineQuota
            | Problem::LineFriend => message(
                "LINEのお知らせが元に戻りました",
                "新しい写真のお知らせが、またLINEに届きます。",
            ),
        }
    }
}

fn message(title: &str, body: &str) -> String {
    format!("【おもひでぽろぽろ】{title}\n\n{body}")
}
