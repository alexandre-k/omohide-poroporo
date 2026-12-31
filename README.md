**English** | [日本語](README.ja.md)

<div align="center">

<img src="public/icon-192.png" alt="" width="88" />

# おもひでぽろぽろ (Omohide Poroporo)

**A private photo and video album for one family, on your own server and your own Google Drive.**

Relatives log in with LINE, so nobody needs a new account or a password. The album speaks Japanese.

[![React](https://img.shields.io/badge/Frontend-React%2019%20%2B%20Vite-61DAFB?logo=react&logoColor=white)](./src)
[![Rust](https://img.shields.io/badge/Backend-Rust%20%2B%20axum-DEA584?logo=rust&logoColor=white)](./server)
[![Storage](https://img.shields.io/badge/Storage-Google%20Drive%20%7C%20S3-4285F4?logo=googledrive&logoColor=white)](./server/src/storage)
[![Container](https://img.shields.io/badge/Runs%20as-one%20container-2496ED?logo=docker&logoColor=white)](#deployment)

<br />

<img src="docs/assets/demo.gif" alt="A walk through the album: logging in, the timeline, where a photo was taken, comments, adding photos, a child's album and the photo frame" width="380" />

</div>

---

## Contents

- [What it does](#what-it-does) · [Screens](#screenshots) · [How it is built](#architecture)
- **Setting it up:** [what you need](#what-you-need) · [deployment](#deployment) · [**step by step on your own server**](docs/self-hosting.md) · [your family](#your-family) · [Google Drive](#google-drive) · [places for the long run](docs/storage.md) · [S3 instead](#switching-storage-to-aws-s3) · [local development](#local-development)
- **Using it:** [editing and deleting](#editing-and-deleting) · [dates and places](#dates-and-places) · [on this day](#on-this-day) · [notifications](#the-albums-own-notifications) · [share links](#share-links) · [photo frame](#digital-photo-frame)
- **Looking after it:** [when something breaks](#when-something-breaks) · [encryption](#encryption) · [database backup](#database-backup)

---

## What it does

**For the family**

- **Timeline:** everything in one place, by the date it was taken or by when it was added, for everyone or for the people you pick. It loads as you scroll, back to the first photo.
- **An album for each person:** say who is in a photo, and it shows up in the album of each of them.
- **Up to 100 photos and videos at once:** sending starts as soon as they are picked. Meanwhile, pick a name and tap everything that person is in. The family gets one notification for the whole batch.
- **No duplicates:** a file that is byte for byte in the album already is left out, with a way to add it anyway. One from the same second is only marked, because phones often convert a video each time it is picked.
- **Hearts and comments:** answers go to whoever posted, in the album's own news. They send no LINE message.
- **When and where:** the date comes from the photo itself, and so does the town, shown on a [small map](#dates-and-places).
- **Search:** by a word in a caption or comment, by name or by place, however it is typed (かめら, カメラ, ｶﾒﾗ), or straight to a day.
- **[On this day](#on-this-day):** what was taken on the same date in past years, in the morning.
- **[Notifications](#the-albums-own-notifications):** the album's own, free and without a monthly limit, on iPhone, Android and computers. Whoever does not set them up keeps getting LINE messages.
- **[Digital photo frame](#digital-photo-frame):** a tablet or TV that shows the album all day.
- **[Share links](#share-links):** one photo, up to five, or a whole album, for people who have joined.
- **[Edit and delete](#editing-and-deleting):** captions, people and dates can be corrected, and anything can be deleted, always after a question. The original can be saved in full quality.

**For whoever runs it**

- **[Owners manage the family](#your-family) in the album:** adding, removing and putting back people takes no setting and no restart.
- **Your storage:** a personal [Google Drive](#google-drive), sorted into a folder per person, or [any S3 bucket](#switching-storage-to-aws-s3). Photos and videos go straight from the phone to it.
- **[Optional encryption](#encryption):** with your own key, Google stores the photos, videos and backups but cannot look into them ([how it works](docs/encryption.md)).
- **[Daily database backup](#database-backup)** to Google Drive, checked after each copy.
- **[How full it is](#how-full-google-drive-is):** owners see how much of the Google Drive is used, and how much of that is the album. For the years ahead, [a guide compares places to keep the photos](docs/storage.md).
- **[Alerts](#when-something-breaks):** owners hear once when the backup, Google Drive or the disk stays broken, and again when it works.
- **Small:** one container with a Rust server, the web app and a SQLite database.

---

## Screenshots

<table>
  <tr>
    <td align="center" width="20%"><img src="docs/assets/01-login.png" alt="The front page with the LINE login button" /><br /><sub><b>Logging in</b><br />With LINE, no password</sub></td>
    <td align="center" width="20%"><img src="docs/assets/02-timeline.png" alt="The timeline, with photos from the same day in past years on top" /><br /><sub><b>Timeline</b><br />Today, and this day in past years</sub></td>
    <td align="center" width="20%"><img src="docs/assets/06-photo.png" alt="An open photo with its place, caption, hearts and comments" /><br /><sub><b>A photo</b><br />Hearts and comments</sub></td>
    <td align="center" width="20%"><img src="docs/assets/07-comments.png" alt="Comments under a photo" /><br /><sub><b>Comments</b><br />Answers from the grandparents</sub></td>
    <td align="center" width="20%"><img src="docs/assets/08-place.png" alt="When, where and with what a photo was taken, on a map" /><br /><sub><b>When and where</b><br />From the photo itself</sub></td>
  </tr>
  <tr>
    <td align="center" width="20%"><img src="docs/assets/04-upload.png" alt="Adding many photos and tapping everything one person is in" /><br /><sub><b>Adding</b><br />Many at once, tagged in taps</sub></td>
    <td align="center" width="20%"><img src="docs/assets/03-albums.png" alt="One album for each person in the family" /><br /><sub><b>Albums</b><br />One for each person</sub></td>
    <td align="center" width="20%"><img src="docs/assets/09-family.png" alt="The list of the family, for owners" /><br /><sub><b>Family</b><br />Owners add and remove people</sub></td>
    <td align="center" width="20%"><img src="docs/assets/05-notifications.png" alt="News, and who gets notifications" /><br /><sub><b>News</b><br />And who gets notifications</sub></td>
    <td align="center" width="20%"><img src="docs/assets/10-frame.png" alt="The page of the photo frame with its settings" /><br /><sub><b>Photo frame</b><br />Whom to show, and how</sub></td>
  </tr>
</table>

<table>
  <tr>
    <td align="center" width="56%"><img src="docs/assets/11-computer.png" alt="The timeline on a computer" /><br /><sub><b>On a computer</b></sub></td>
    <td align="center" width="44%"><img src="docs/assets/12-frame-tablet.png" alt="The photo frame filling a tablet" /><br /><sub><b>The photo frame on a tablet</b></sub></td>
  </tr>
</table>

<sub>The family is invented and the photos are drawings. The pictures are drawn from the album's own screens and styles without a browser, so small details can look different on a phone.</sub>

---

## Architecture

```mermaid
flowchart LR
  Browser["Phone, tablet, computer<br/>(React web app)"]
  Proxy["HTTPS in front<br/>(reverse proxy or tunnel)"]
  Server["The album<br/>(Rust / axum, one container)"]
  DB[("SQLite<br/>in /data")]
  LINE["LINE Login"]
  Drive["Google Drive"]
  S3["S3, R2, MinIO, B2"]
  Push["Apple, Google, Mozilla,<br/>Microsoft push services"]
  LINEMsg["LINE Messaging API"]
  Ntfy["ntfy"]

  Browser --> Proxy --> Server
  Browser -- "log in" --> LINE
  Server --> DB
  Server -- "photos, backups" --> Drive
  Server -. "or" .-> S3
  Browser -- "uploads go straight there" --> Drive
  Browser -. "uploads and downloads" .-> S3
  Server -- "notifications" --> Push
  Server -. "optional" .-> LINEMsg
  Server -. "optional" .-> Ntfy
```

People log in with LINE Login v2.1 (PKCE). The server checks the signature of LINE's ID token, and keeps the login in an `HttpOnly` cookie, which no script on the page can read.

The server also serves the web app, so nothing else is needed. The web app can be hosted on a CDN instead: build it with `VITE_API_BASE_URL` set to the server's address, and leave `STATIC_DIR` empty on the server.

---

## What you need

| | |
|---|---|
| **A server** | Anything that runs a Linux container, with a real disk that lasts for the database. The image is for x86-64; for ARM you [build it yourself](docs/self-hosting.md#building-the-image-yourself). |
| **An address with HTTPS** | Phones have to reach it. LINE sends people back to it after the login, and notifications work only over HTTPS. |
| **A LINE Login channel** | Made in the [LINE Developers Console](https://developers.line.biz/en/docs/line-login/getting-started/), with **Web app** as its type. Enter `https://your-address/api/auth/line/callback` as the callback URL. Set the channel to **Published**; until then only its admins and testers can log in. |
| **Storage** | A personal Google account, of which the album uses the Drive space, or an S3 bucket. |
| **LINE messages** (optional) | A Messaging API channel **under the same provider** as the login channel, because LINE gives people another ID under each provider and a channel cannot be moved later. Relatives add its LINE account as a friend to get messages. |
| **ntfy** (optional) | A topic. Its messages carry names and captions, and whoever knows a public topic can read it, so protect it with a token. |

Every setting is in [`.env.example`](.env.example), with a comment. The server does not start without `SESSION_SECRET` (a long random text), `FAMILY_INVITE_CODE`, the LINE Login channel and the storage.

---

## Deployment

**[Running the album on your own server](docs/self-hosting.md)** goes through it step by step: LINE, Google Drive or S3, HTTPS, updates, backup and restore, and what to check when it does not start.

The album is one ordinary container, so nothing ties it to one kind of server:

| | Start from |
|---|---|
| **Docker** | [`deploy/compose`](deploy/compose), with HTTPS through Caddy or a Cloudflare Tunnel ([steps](docs/self-hosting.md#docker)) |
| **Podman** | [`deploy/podman`](deploy/podman) as a service, or the same Compose file ([steps](docs/self-hosting.md#podman)) |
| **Kubernetes** | [`deploy/kubernetes`](deploy/kubernetes) for any cluster, [`deploy/k3s`](deploy/k3s) for k3s with Traefik and cert-manager ([steps](docs/self-hosting.md#kubernetes)) |
| **A hosting platform** | Fly.io, Railway and Render should fit. Platforms without a disk that lasts do not ([which and why](docs/self-hosting.md#hosting-platforms)) |

If you build a setup of your own:

- Every version of `main` is at `ghcr.io/alexandre-k/omohide-poroporo`, and [`Dockerfile`](Dockerfile) builds it.
- It listens on port 8080. `/healthz` answers when it runs.
- The database is in `/data`. Keep that folder on a real disk, not a network drive, and let user `10001` write to it: the container does not run as root.
- Run **one** container at a time. SQLite wants a single writer.
- `FRONTEND_ORIGIN` is the address that people open, exactly. `API_BASE_URL` follows it, and `COOKIE_DOMAIN` stays empty. Both are for an API on a subdomain of its own.

### How this repository deploys itself

Every push to `main` that changes more than documentation runs [`deploy.yml`](.github/workflows/deploy.yml): the checks, a build to `ghcr.io`, then a commit in the author's `homelab-gitops` repository that pins the new `tag@digest`, which Flux rolls out. It needs one Actions secret here. In a fork, without that secret, the last step fails and the image is built all the same.

| Secret | What it is |
|---|---|
| `GITOPS_REPO_TOKEN` | Fine-grained GitHub token for `homelab-gitops` only, **Contents: read and write** |

App credentials (LINE, Google Drive) and the family's name live in `homelab-gitops`, in `apps/omohide-poroporo/omohide-poroporo-secrets.sops.yaml`.

### A new version on the phones

Whoever opens the album or comes back to it gets the newest version, without doing anything:

- The browser does not keep the start page, so every visit asks the server. The files it names carry a hash of their content and are kept for a year.
- A page that is still open looks for a new version when somebody comes back to it, and every ten minutes. It loads it by itself and opens where it was.
- An open dialog or photo, typed text, chosen photos, an upload or a video that plays is not interrupted. The page loads the new version when that is over or on the way to another screen, and until then shows 「アルバムが新しくなりました」 with a button.
- It loads each version by itself once in ten minutes at most, so it cannot go in circles.
- A running photo frame stays as it is until it is closed.

---

## Your family

`FAMILY_NAME` is the album's name, and the only thing about your family in the settings. The people are managed in the album.

**Starting a new album.** Nobody is in it yet. Log in with LINE and enter `FAMILY_INVITE_CODE`: the first person to do so gives their own name and becomes the owner, so do that before you give the code to anyone else. Everybody without the code sees only the login page.

**Adding and removing people.** An owner opens アルバム → 家族を編集. Everybody else reads there who the owners are.

| | Logs in with LINE | Has an album, can be tagged |
|---|---|---|
| オーナー | yes, manages the family, and can [edit and delete](#editing-and-deleting) what anyone made | yes |
| ログインする | yes | yes |
| ログインしない | no (a small child, for example) | yes |

- The album shows the short name (呼び名) everywhere. A full name can be added; it helps people find themselves when they join, and the search finds it too.
- People are listed in あいうえお order of their short names. A name in kanji or the alphabet needs its reading (よみがな), which an owner fills in on the same screen. Those without one come last, in the order in which they were added.
- Whoever is added with a login gets the album's address and the invite code from you, logs in with LINE and picks their name. Only then can they be made an owner, because until then anyone with the code could pick that name.
- Owners cannot remove themselves or change their own role. Another owner does that, so there is always one left.

**What removing somebody does**

| Ends at once | Stays |
|---|---|
| Their logins on every phone, and joining again with the same LINE account | Every photo and video, in the album and in Drive. Nothing moves there |
| Notifications and LINE messages to them | What they posted, their comments and hearts, with their name |
| The share links they made, and those to their album | Their tags, hidden until they are put back |
| Their album in the list, and their name as someone to tag | |

- 「戻す」 on the same screen puts them back: the album, the tags and the login with the same LINE account. Ended share links stay ended.
- Somebody without a photo, comment or login is simply gone.
- Somebody who should stay out still knows the invite code. With another LINE account they could take a name that nobody has picked yet, so change `FAMILY_INVITE_CODE` as well. That affects nobody who has joined.

Names are shown only after the invite code, so keep `FAMILY_NAME` and `FAMILY_INVITE_CODE` in a secret and out of this public repository. The server does not start without `FAMILY_INVITE_CODE`.

**Coming from `FAMILY_MEMBERS`.** Older versions listed the people in that setting. The first start of a version with the family screen takes the list over, with everyone's logins, photos, tags and comments, and writes `the family moved from FAMILY_MEMBERS into the album` in the log. After that the setting is ignored and can be removed. Going back to an older version then takes a [database copy](#restoring) from before, and the setting.

---

## Google Drive

### A refresh token

The album works in a personal Google account through a token that you make once. (A service account would not do: it has no Drive space of its own.) With the scope `drive.file`, the album sees only the files that it made itself, and nothing else in the Drive.

1. In [Google Cloud](https://console.cloud.google.com/), make a project, turn on the **Google Drive API**, and set up the OAuth consent screen. Switch it to **In production**: while it is in *Testing*, the token ends after 7 days.
2. Under Credentials, make an OAuth client of the type **Desktop app**.
3. Run this with its ID and secret. It needs [Rust](https://rustup.rs/); with Docker or Podman, [the image does it too](docs/self-hosting.md#google-drive):

   ```bash
   cd server
   GDRIVE_CLIENT_ID=... GDRIVE_CLIENT_SECRET=... cargo run -- gdrive-auth
   ```

4. Open the address that it prints, signed in with the Google account that is to hold the album, and allow it. The browser then lands on a page that does not load. That is fine: copy the part of its address between `code=` and `&`, and paste it into the terminal.
5. Put what it prints into the settings as `GDRIVE_REFRESH_TOKEN`, together with `GDRIVE_CLIENT_ID` and `GDRIVE_CLIENT_SECRET`.

### How uploads travel

Photos and videos go straight from the browser to Google Drive. The server opens a resumable upload for each file and gives the browser an address that is good for that file only; the Google token never leaves the server. After a broken connection the browser asks the server how far Drive got and sends the rest. Before a post counts, the server checks with Drive that the whole file is there.

- Captions, tags and the small preview pictures go through the server. So do files from a browser that cannot reach Drive at all; the log then says `a file comes through the server`, and a proxy's size limit applies (100 MB on Cloudflare's Free and Pro plans).
- The phone makes the preview of a video while adding it. When it cannot in time, the video is posted without one, and the next phone that opens it in the album makes the preview then. Until it is there, the album says so in place of the black that a phone would show.
- Drive answers only pages from `FRONTEND_ORIGIN`, so it must be exactly the address people open.
- What was sent but never posted moves to Drive's trash after a week.
- Without a network the page says so and waits, however long it takes; tags and captions stay. While it sends, it asks the server whether the album can be reached, because a phone often believes to be online when nothing gets through. Tries that a lost network or a locked phone cut short do not count. The page has to stay open: iOS stops it while the phone is locked, it goes on after unlocking, and a page that was closed or reloaded has forgotten what was not posted yet.

### How photos and videos come back

- They come through the server. A device keeps what it has seen, and photos have a copy in the size of a screen, so that the original is loaded only when somebody zooms in or saves it.
- With [encryption](#encryption), the family's devices can [load videos and full-size photos straight from Google Drive](docs/direct-viewing.md). It is off until you set it up.

### Folders in Google Drive

```text
おもひでぽろぽろ/
├── はなこ/
│   └── 2026-12/
│       ├── 2026-12-29 2232 3f9a1c.jpg
│       └── 2026-12-30 0915 b07d42.mov      (shortcut to たろう's file)
├── たろう/
│   └── 2026-12/
│       └── 2026-12-30 0915 b07d42.mov
└── アプリ用データ/                           (the app's own: previews, uploads not posted yet,
                                              database backups, the keys of encrypted files)
```

- A photo goes under the person tagged in it. With several people it is stored once, with whoever of them was added to the family first, and the others get a shortcut. With no one tagged it goes under whoever uploaded it.
- Folder names are the short names in the album and follow a change there. Dates and times are Japanese time.
- Filing happens in the background after the post. The server files whatever is not in place yet when it starts, after every post or delete, and every 10 minutes, so photos from an older version move in by themselves and a Drive error only delays it.
- Files keep their Drive id, so you can rename or move files and folders in Drive yourself; the app still plays them and does not move them back. Moving a file to the trash removes it from the app too, once Drive empties the trash.
- A photo deleted in the app goes to Drive's trash, where the owner of the Drive can get it back for 30 days.
- The server never deletes a folder: with `drive.file` it cannot see what else is in there. Month folders that an older version left at the top of the Drive stay behind without the app's files, for you to delete.

### How full Google Drive is

<img src="docs/assets/13-space.png" alt="The space used in Google Drive, at the end of the news screen" width="360" />

Owners see it at the end of 通知: how much of the Drive's space is used, and how much of that is the album's photos and videos. Gmail and Google Photos use the same space. When the trash takes up much of it, the album says so, and when less than 5 GB is left, owners [get a message](#when-something-breaks).

[Keeping the photos for many years](docs/storage.md) compares what more space costs, other places for the photos, and ways to keep a second copy.

---

## Switching Storage to AWS S3

Any S3-compatible storage works, such as AWS S3, Cloudflare R2, MinIO or Backblaze B2. The web app stays the same; the server gets other settings:

```env
STORAGE_BACKEND=s3
S3_BUCKET=your-family-bucket
S3_REGION=ap-northeast-1
AWS_ACCESS_KEY_ID=
AWS_SECRET_ACCESS_KEY=
# For R2, MinIO or Backblaze B2:
S3_ENDPOINT_URL=
S3_FORCE_PATH_STYLE=false
```

The server hands out addresses that are good for one file and a short time (`S3_PRESIGN_TTL_SECS`, 15 minutes), and the browser sends and loads photos and videos there directly. So the bucket needs a CORS rule that allows `PUT` from `FRONTEND_ORIGIN` with the header `Content-Type`. Only photos behind a [share link](#share-links) go through the server, which takes the position out of them.

**What only Google Drive has:** the [daily backup](#database-backup), [encryption](#encryption), folders per person, a trash for deleted photos, and going on with a half-sent file. With S3, copy the database yourself.

---

## Local development

You need [Bun](https://bun.sh/) and [Rust](https://rustup.rs/).

1. Copy the settings:

   ```bash
   cp .env.example .env
   ```

2. The example is written for a server. For your own computer, change these lines in `.env`, or the page looks for the album at `api.example.com`:

   ```env
   VITE_API_BASE_URL=
   DATABASE_URL=sqlite:///tmp/omohide-dev.db?mode=rwc
   FRONTEND_ORIGIN=http://localhost:3000
   API_BASE_URL=http://localhost:3000
   COOKIE_DOMAIN=
   COOKIE_SECURE=false
   LINE_REDIRECT_URI=http://localhost:3000/api/auth/line/callback
   ```

   Then fill in `SESSION_SECRET` (any long text), `FAMILY_INVITE_CODE`, the LINE Login channel, which needs the same callback URL, and the [Google Drive token](#a-refresh-token).

3. Start the server. It answers at `http://127.0.0.1:8080/healthz`:

   ```bash
   cd server
   cargo run
   ```

4. In a second terminal, start the web app and open `http://localhost:3000`. It passes `/api` on to the server:

   ```bash
   bun install
   bun run dev
   ```

The checks that every pull request has to pass:

```bash
bun run lint && bun run test && bun run build
cd server && cargo fmt --all -- --check && cargo clippy --all-targets --locked -- -D warnings && cargo test --locked
```

---

## Editing and deleting

The "…" on a photo or video shows when, where and with what it was taken (撮影情報), saves the original, edits its caption, the people in it and its date, or deletes it. The picture itself cannot be changed. An edit notifies nobody.

| What | Who can delete it | What goes | What stays |
|---|---|---|---|
| Photo, video | whoever posted it, an `owner` | the post with its hearts and comments, for everyone | the file, in Drive's trash for 30 days |
| Album | an `owner` | photos of only that person, and the album's share links | photos with someone else in them, without this person's tag; the person, with an empty album |
| Share link | whoever made it, an `owner` | access through the link | the photos |
| Comment | whoever wrote it, an `owner` | the comment | the photo |
| News of a new photo | whoever posted, an `owner` | the entry, for everyone | the photo |
| News of a heart or comment | whoever it is for | the entry | the photo, the heart or comment |

- 「保存」 in the same menu gives anyone in the family the original in full quality, named by its date. On an iPhone or iPad it goes through the share sheet into Photos; a file over 50 MB goes to the Files app instead, so that it never has to fit in memory. A share link shows photos but does not offer the original as a download.
- Editing follows the same rule as deleting a photo. The server enforces both.
- A person disappears from the album list only when an owner [removes them](#your-family).
- Taking a file out of Drive's trash does not put it back in the app. Post it again.
- With `STORAGE_BACKEND=s3` there is no trash, and a deleted file is gone at once.

---

## Dates and places

After a photo or video is posted, the server reads its file once: the date, the position and the phone or camera (`server/src/details/`). Those that were in the album before are read the same way at the next start. A date that someone corrected by hand always stays.

- **Nobody outside is asked.** The place names and the two maps come with the album, because a map service would learn where the family has been. `server/places/build.py` makes them from [国土数値情報（行政区域データ）](https://nlftp.mlit.go.jp/ksj/) (国土交通省) by way of [japan-topography](https://github.com/smartnews-smri/japan-topography), and from [Natural Earth](https://www.naturalearthdata.com/).
- **How exact:** 市区町村 in Japan, the country and the nearest larger town abroad. The borders are simplified, so right beside one the name can be the neighbour's. Only the position to about a kilometre is stored.
- **Who sees it:** the family. Share links never show a place.
- **When it is missing:** the file says nothing. Chat apps such as LINE take the date and the position out of photos they send, and some phones leave out the position when a photo is picked for a website. The card then says 撮影日の記録なし, and the date can be set with 編集.

---

## On This Day

When there are photos or videos from the same date in past years, the timeline shows them at the top all day, and the family hears of them in the morning. Whoever has [the album's own notifications](#the-albums-own-notifications) gets one there. Everybody else gets a LINE message like this:

```text
12月29日、あの日の思い出です。

1年前（2025年）の写真2枚と動画1本
そら「はじめての雪だるま」

アルバムで見る
https://app.example.com/?memories=2026-12-29
```

| | |
|---|---|
| **When** | From 09:00 Japanese time, at most once a day. If the server was down then, later that day until 20:00. Restarts never send it again. |
| **Which photos** | Taken on this date in an earlier year (`moments.captured_at`, Japanese time). A post without a known date has the time it was posted in both `captured_at` and `created_at`, and does not count. Neither does a date taken only from the file (`date_is_guess`), until someone corrects it. |
| **LINE's monthly limit** | The album's own notifications are free and come on every such day. LINE counts every recipient. The server asks LINE for the limit and what is used. Memories take at most a quarter of the month's messages, spread over the month, and pause when new photos have used more than their even pace. If LINE does not say how many are left, no LINE message goes out. |
| **What it needs** | `LINE_MESSAGING_CHANNEL_ACCESS_TOKEN`. Without it nothing is sent in the morning, not even the album's own notifications. The timeline shows the photos all the same. |
| **Turning it off** | Each person has a switch under 通知. |
| **The pictures** | Not in the message: LINE could only show them from an address that is open to everyone. The message links to the album, which asks for the login. |

The server's log has a line per day with `on this day`.

---

## The Album's Own Notifications

A phone can show the album's notifications like those of any app. LINE counts every message; these are free. There is nothing to set up on the server.

**Who gets what.** Somebody whose phone has shown and confirmed a notification gets no LINE message for the same photo. Everybody else gets LINE as before. LINE also takes over by itself when the push service refuses a notification, when the album is removed from the phone, after a logout, and when a phone has not confirmed anything for a day (for example because notifications were turned off in its settings, which the push service does not report). The switches under 通知 count for both ways.

**On an iPhone or iPad** (iOS 16.4 or later) Apple allows this only for a site on the home screen. The guide shows the next step for wherever the album is open:

| Open in | Step |
|---|---|
| LINE's own browser | Open the album in the phone's browser, with LINE's `openExternalBrowser=1`, and log in there |
| Safari or Chrome | Save the album to the home screen. The order matters: iOS copies the login only when the album is saved, so people log in first |
| The album on the home screen | Tap お知らせを受け取る, then 許可 |

LINE's login always comes back to the phone's browser, never to the album on the home screen. If that one is not logged in, it asks for a six-digit number, which Safari shows (通知 → 番号を出す). A number works once and for ten minutes.

Once a device is set up, the offer is gone. What is left is a small この端末のお知らせを止める under the switches on 通知. The offer comes back when the phone or browser no longer allows notifications.

An album that somebody saved before this version opens in Safari. Remove it and save it again.

- **Keys:** the server derives its key pair from `SESSION_SECRET`, so nothing is stored, and the database copies in Drive hold no key. With a new `SESSION_SECRET`, each phone subscribes again the next time the album is opened there, and gets LINE messages until then.
- **Logins:** whoever keeps visiting stays logged in (`SESSION_TTL_DAYS` counts from the last visit). A phone with notifications stays logged in for 180 days after each visit.
- **On a locked screen:** who posted, and whether it was a photo or a video. No captions and no children's names.
- **Outgoing connections:** `*.push.apple.com`, `fcm.googleapis.com`, `*.push.services.mozilla.com` and `*.notify.windows.com`, port 443.

**Logging in on an iPhone.** The LINE app opens its answer in the default browser, wherever the login started, and only the browser that started it can finish it. A login from Safari or Chrome that lands elsewhere therefore shows one button that goes back there. From any other browser, people log in once more where they landed.

---

## Share Links

A link opens a page of its own (`/?share=<token>`), in Japanese, and only for family: whoever opens it logs in with LINE and must have joined the album. Someone who has not joined yet can enter the invite code right there, and then sees the photos. Everyone else sees none of them.

- **Shown:** the shared photos and videos, and until when the link works.
- **Not shown:** names, comments, dates, who posted, and everything else in the album. The server sends the page only the kind and the address of each photo.
- **An album link follows the album:** photos tagged with that person later on are in it, too, also when others are in the picture.
- **How long:** 24 hours, to the second. It opens nothing after that, and within ten minutes the server deletes it. The photos and albums stay. `SHARE_LINK_MAX_DAYS` sets a longer period, in whole days up to 365. A start with a shorter one shortens the links that are already out; a longer one only counts for new links. Anything else, like `0` or `1 day`, counts as 1 day, and the server's log says so.
- **Passed on:** someone outside the family can open nothing with it.
- **Position and device are taken out:** an original file says where, when and with what it was taken. The page gets JPEG, PNG and WebP photos with only the picture (and how the phone was held), and MP4 and MOV videos with those parts overwritten. Of any other photo, like HEIC, it gets the preview; any other video does not play.
- **Kept to those who have it:** every page asks search engines to stay away, and other sites are not told the address.

---

## Digital Photo Frame

**アルバム → フォトフレーム** hangs the album's videos and photos in a frame, one after another. The page has everything there is to choose, and ⛶ on the picture fills the screen of a tablet, a phone or a TV with the frame. **フォトフレームで飾る** in the menu of an open photo fills the screen with that one and stays on it. `/?slideshow` opens the page directly, for a shortcut on a tablet's home screen.

- **To choose:** whom to show and from which year, the order (newest first), the frame (wood, terracotta, linen), how long a photo stays (3, 5 or 10 seconds), and the clock. Every device keeps its own choices. A video always plays to its end.
- **Touch:** swipe for the previous or next one, tap to stay on the current one (a video repeats), tap again to go on. The 自動再生中 button does the same. In full screen the buttons show up at a touch and leave by themselves.
- **Keys and remotes:** in full screen left and right, OK to stay or go on, down for the buttons, back to leave. On the page the arrows move between the buttons. Media keys work too.
- **Running for days:** it looks for changes every 10 minutes, and a new photo comes right after the current one. Without a network it says so and carries on when it is back. Every look also renews the login (`SESSION_TTL_DAYS`). It holds two items in memory at most.
- **Keeping the screen on:** it asks the browser (Screen Wake Lock: Safari 16.4, and 18.4 for an album saved to the home screen). A device may refuse, for example in Low Power Mode, so set Auto-Lock to Never on a tablet that hangs on the wall.
- **Sound** may need one tap: a browser can keep the first video silent until someone touches the frame, and it says so.
- **On a TV:** the easiest way is to play it on an iPad or iPhone and send the screen to an Apple TV or AirPlay TV, or to connect a computer or tablet with a cable. Nobody has to log in on the TV then.
- **In a TV's own browser:** the app needs a Chrome 111 or Safari 16.4 generation browser (Tailwind v4), which Samsung and LG TVs have from their 2025 models on. Someone has to log in with LINE there.
- A video that the device cannot play (HEVC from an iPhone, in some browsers) is shown as a picture for as long as a photo, and the show goes on.

---

## When Something Breaks

Every ten minutes the server looks for problems that nobody would notice. Owners who have joined with LINE get one message when a problem lasts, and one when it is solved. While it is there, owners also see it at the top of the album, with the same explanation. Other members see and hear nothing.

| Problem | Told after | What to do |
|---|---|---|
| Google does not accept the token | 15 minutes | [Make a new token](#a-new-google-token) |
| Google Drive does not answer | 3 hours | Wait if Google has an outage; otherwise look at the server's network and log |
| Less than 5 GB left in Google Drive | 1 hour | Free some space, also in Gmail and the trash, or get more |
| Today's [backup](#database-backup) is not in Drive | 6 hours, so 09:00 | Look for `database backup FAILED` in the log. The next try is within an hour |
| Less than 1 GB (or a tenth) left on the disk with the database | 15 minutes | Free some space on the server |
| LINE does not accept the access token | 15 minutes, album only | Issue a new channel access token in LINE Developers and replace `LINE_MESSAGING_CHANNEL_ACCESS_TOKEN` |
| LINE does not answer | 3 hours, album only | Wait, or look at the server's network and log |
| The month's LINE messages do not reach for one more post | at once, album only | Wait for the next month, or change the plan |
| An owner has not added the album's LINE account as a friend, or blocked it | 1 hour, album only | Add it. If that does not help, the Messaging API channel and the LINE Login channel are not under the same provider |

- LINE messages go out between 08:00 and 21:00 Japanese time. What is solved during the night is not mentioned. Each one counts once per owner towards the month's messages.
- The switches under 通知 are for new photos and do not turn these messages off.
- If LINE does not take a message, the server tries again every ten minutes without sending it twice. Restarts repeat nothing.
- With `s3`, only the disk and LINE are checked.
- **Not covered:** a server that is off or has no internet cannot tell anyone. That takes a check from outside, such as an uptime monitor that opens `/healthz`. The server also does not check whether every single photo is still in Drive.

### A new Google token

1. Make one, signed in with the Google account that holds the album:

   ```bash
   cd server
   GDRIVE_CLIENT_ID=... GDRIVE_CLIENT_SECRET=... cargo run -- gdrive-auth
   ```

2. Put it in as `GDRIVE_REFRESH_TOKEN`, in the settings of the server. (On the author's server: `apps/omohide-poroporo/omohide-poroporo-secrets.sops.yaml` in `homelab-gitops`, and push.)
3. Restart the server, which reads it when it starts. On the author's server the pod restarts by itself; if not: `kubectl -n omohide-poroporo rollout restart deploy/omohide-poroporo`.

If this happens every week, the OAuth consent screen is still in *Testing*. Switch it to *In production* first.

---

## Encryption

Google encrypts what it stores, but holds the key. With this turned on, the album encrypts photos, videos, previews and the nightly database copies with **your** key first, so Google cannot look into them. It is off until an owner turns it on, and needs `STORAGE_BACKEND=gdrive`.

| | |
|---|---|
| **What changes** | Encrypted files end in `.age` and open in the album, no longer in the Google Drive app. Uploads still go straight to Drive, videos still play from anywhere, and share links work as before. |
| **What Google still sees** | File names (the date and time taken), the folders with the short names of the people, sizes, when files came and how many there are. They stay readable on purpose: opened with nothing but the key, the files are still sorted by person and month. |
| **Who can open the files** | Whoever has the key and access to the Drive. The server has it, so this is no protection from someone who controls the server. A browser only ever gets the key of the one file it is uploading. |
| **The keys** | The album makes keys of its own for the files. They are in one small file, `アプリ用データ/album-keys.age`, that only your key opens. So [your key can change](#changing-the-key) in seconds, however many photos there are. |
| **If the key is lost** | Every encrypted photo, video and backup is lost with it. Nobody can bring them back. |

Each file is an ordinary [age](https://age-encryption.org/v1) file with a random key of its own, so the [`age`](https://github.com/FiloSottile/age) tool opens it [without the album](#without-the-album).

[How the encryption works](docs/encryption.md) explains the rest, with pictures: the keys, what happens to a photo on its way, and what it does not protect from.

### Making the key

1. Make it on your own computer (`age-keygen` comes with `age`):

   ```bash
   age-keygen -o omohide-key.txt
   ```

2. Put the whole content of `omohide-key.txt` into your password manager **before anything else**. It is the only way back to the photos if the server is gone. Check the copy: `age-keygen -y omohide-key.txt` prints the public key, which begins with `age1` and is no secret.

3. Give the server the line that starts with `AGE-SECRET-KEY-1` as `DRIVE_ENCRYPTION_KEY`. On the author's server that is a new key in `apps/omohide-poroporo/omohide-poroporo-secrets.sops.yaml` in `homelab-gitops`:

   ```bash
   sops apps/omohide-poroporo/omohide-poroporo-secrets.sops.yaml
   ```

   The checks there want every secret in `scripts/rotation.yaml`. This one must never be rotated by a script:

   ```yaml
     omohide-drive-encryption-key:
       description: Opens the album's files in Google Drive. Losing it loses the photos; see "Encryption" in alexandre-k/omohide-poroporo
       auto: false
       generator: {type: manual}
       targets:
         - {file: apps/omohide-poroporo/omohide-poroporo-secrets.sops.yaml, key: DRIVE_ENCRYPTION_KEY}
   ```

4. In the album, an owner opens 通知 and turns on 「写真・動画を暗号化」. The question before it shows the public key: compare it with the one from step 2.

The key alone changes nothing. A post-quantum key (`age-keygen -pq`, age 1.3 or newer) works too; then every computer that is to open the files needs such a version.

### Older photos

Once it is on, everything that is not encrypted yet is encrypted in the background, one file after the other, also after a restart. 通知 shows how many are left. A file that slips in unencrypted later, for example from a page that was open since before, is picked up too.

The server stores the encrypted copy, downloads it again, opens it and compares it with the original. Only then the album uses the copy and the original goes to Drive's trash. Older database copies are encrypted too.

- **Nobody should notice.** It uses at most 8 MB/s (100 GB take about seven hours), and nearly stops while someone looks at photos or sends new ones.
- **Space:** the originals stay in Drive's trash for 30 days, where Google can still read them and they count toward the storage. Empty the trash yourself to end both sooner. It pauses when less than 5 GB would be left, and goes on by itself.
- A database copy from before a photo was encrypted points to its original. Once that is gone from the trash, restore only copies made after it.

### Changing the key

No photo is encrypted again. The server only locks `album-keys.age` with the new key.

1. Make a new key and put it into your password manager, as [above](#making-the-key):

   ```bash
   age-keygen -o omohide-key-new.txt
   ```

2. In `DRIVE_ENCRYPTION_KEY`, put the new `AGE-SECRET-KEY-1...` **in front of** the old one, with a space between them. Keep the old one for now: without it the server cannot open the album's keys and does not start.

3. After the restart, 通知 says that the change is done, usually within a minute. Then remove the old key from `DRIVE_ENCRYPTION_KEY`. It opens nothing in the Drive any more, and you need no copy of it.

New photos also get a new album key from then on. So somebody who had the old key and a copy of the old `album-keys.age` cannot open what came after the change. What they could open before stays readable to them, as with every change of a key.

Files that were encrypted before the album had `album-keys.age` (the first version, 29 December 2026) still open with the old key itself. To end that, turn encryption off, press 「元の形に戻す」, and turn it on again.

### Checking that it works

An owner opens 通知 and presses a button under 「きちんと守られているか確かめる」. The album then opens the keys, the newest backup, and photos and videos, and says for each whether it is as it should be. 「すぐに確かめる」 takes about ten of them, 「すべて確かめる」 takes them all (about four hours for 100 GB). It only reads, and changes nothing.

Whether the key in your password manager is the right one, only a check on your own computer can show: it needs neither the server nor the album. Do both once after turning encryption on, and again after changing your key. [Checking that it works](docs/encryption.md#checking-that-it-works) has the steps and what each answer means.

<img src="docs/assets/14-encryption.png" alt="The encryption switch and a finished check: the key, opening without the album, the backup and the photos are all fine" width="320" />

### Turning it off

New files are stored as they are again. Encrypted ones still open in the album, **as long as the key stays where it is**; 「元の形に戻す」 turns them back into ordinary files, and can be stopped at any time. Encrypted database copies stay encrypted, so keep the key at least until they are gone (a year).

### Without the album

Download the folder おもひでぽろぽろ from Drive, unpack it and run this inside it. The first command opens the album's keys with yours. The second puts the opened file next to each encrypted one:

```bash
age -d -i ~/omohide-key.txt -o ~/album-keys.txt アプリ用データ/album-keys.age
find . -name '*.age' ! -name album-keys.age -exec sh -c 'for f; do age -d -i "$0" -o "${f%.age}" "$f"; done' ~/album-keys.txt {} +
```

One file, for example a database copy to [restore](#restoring):

```bash
age -d -i ~/album-keys.txt -o omohide-2026-12-29.db omohide-2026-12-29.db.age
```

`album-keys.txt` opens everything, so delete it when you are done.

### When the key is missing or wrong

The server does not start, names the public key it needs, and changes nothing. Put the key back from your copy.

If `album-keys.age` disappears from Drive, the server puts it back at the next start or that night. Please do not delete it: without it and without the server, your key alone opens nothing.

---

## Database Backup

The photos are in Google Drive; who is in them, captions, albums and share links are only in the SQLite database on the server. With `STORAGE_BACKEND=gdrive` the server saves a copy of it every day. With `s3` there is no backup, and the log says so at the start.

| | |
|---|---|
| **When** | From 03:00 Japanese time. If the server was down then, about a minute after its next start. Restarts never make a second copy for the same day. |
| **Where** | `おもひでぽろぽろ/アプリ用データ/データベースのバックアップ/omohide-2026-12-29.db` in Google Drive, with `.age` at the end when it is [encrypted](#encryption) |
| **Kept** | The newest 30 copies, plus the first copy of each of the newest 12 months. Old ones are removed only after a new one is stored, so a stopped backup never uses up the good ones. |
| **Checked** | SQLite's integrity check on the copy, then the stored file is downloaded again and compared. Until that is done its name ends in `.unchecked`. |

- **Did it work?** Today's file is in that folder, and the server's log has a line with `database backup`. A failure is logged as `database backup FAILED` with the reason and tried again every hour. The album keeps running either way.
- **Who can see it:** the copy holds names, LINE user ids and share links, but no logins (sessions) and none of the server's keys. The app has no way to show it. The folder is set to *limited access*, so sharing the album folder in Drive does not share the copies. Don't share the backup folder itself.
- To keep a copy for good, move it out of that folder or rename it.

### Restoring

The settings are not in the copy: the LINE and Google keys, `SESSION_SECRET` and, with encryption, your key. Keep them somewhere other than the server as well. (On the author's server they are in `homelab-gitops`, encrypted, so that is the age key that opens those.)

1. Download the copy from Drive, for example `omohide-2026-12-29.db`, to the server. One that ends in `.age` is [opened with your key](#without-the-album) first. After a disk failure take the newest one from **before** it: a server that starts with an empty disk begins a new, empty album and backs that up too.
2. Stop the album.
3. In the folder that is `/data` in the container, set the current database aside. All three files (`omohide.db`, `omohide.db-wal`, `omohide.db-shm`) have to go, because a leftover `-wal` would damage the restored one.
4. Put the copy in its place as `omohide.db`, readable and writable for user `10001`.
5. Start the album.

On the author's server (k3s with Flux), steps 2 to 5 are:

```bash
flux suspend kustomization omohide-poroporo
kubectl -n omohide-poroporo scale deploy/omohide-poroporo --replicas=0
kubectl -n omohide-poroporo wait --for=delete pod -l app.kubernetes.io/name=omohide-poroporo --timeout=90s

sudo sh -c 'cd /external/app-data/omohide-poroporo/data && mkdir before-restore && mv omohide.db* before-restore/'
# From the folder with the downloaded copy:
sudo install -o 10001 -g 10001 -m 600 omohide-2026-12-29.db /external/app-data/omohide-poroporo/data/omohide.db

flux resume kustomization omohide-poroporo
kubectl -n omohide-poroporo scale deploy/omohide-poroporo --replicas=1
```

Everyone logs in with LINE again, without the invite code. Photos open as before, because the database points to them by Drive id, which stays the same. Photos posted after the copy was made are still in Drive but not in the album, so post them again. Photos deleted after it are listed again, without a picture once Drive has emptied its trash. Once all is well, delete the `before-restore` folder.

---

## Project Layout

```text
.
├── src/                   # Web app (React 19, Vite, Tailwind CSS 4)
│   ├── components/        # Timeline, albums, family, news, dialogs
│   ├── direct/            # Loading encrypted files straight from Google Drive
│   ├── upload/            # Adding many files: sending, resuming, dates, duplicates, encryption
│   ├── slideshow/         # Digital photo frame
│   ├── notify/            # Setting up the album's own notifications
│   ├── shared/            # The page of a share link
│   ├── artwork/           # The drawings on the front page
│   └── api/client.ts      # Everything the web app asks the server
├── public/                # Icons, maps, and the script that shows notifications (sw.js)
├── server/                # Server (Rust, axum, SQLite)
│   ├── migrations/        # Database schema
│   ├── places/            # Place names and borders, and the script that makes them
│   └── src/
│       ├── routes/        # The API, and its tests
│       ├── auth/          # LINE login, sessions, the six-digit number
│       ├── storage/       # Google Drive and S3: files, folders, backups, encryption
│       ├── encryption/    # Files that only the album's key opens (age format)
│       ├── details/       # When, where and with what a photo was taken
│       ├── without_metadata/ # Takes the position out of what a share link shows
│       ├── notify/, push/ # LINE and ntfy; the album's own notifications
│       ├── problems/      # Tells owners when something stays broken
│       ├── metrics/       # Figures for Prometheus, off unless it is set
│       ├── link_ends.rs   # Ends share links and deletes them
│       ├── on_this_day.rs # The morning message
│       └── backup.rs      # The daily copy of the database
├── docs/                  # Running it yourself, the encryption, loading straight from Drive, where to keep the photos, the pictures here
├── deploy/                # Files to start from: Docker, Podman, Kubernetes, k3s, Fly.io
├── scripts/               # The check of the encryption that runs on your own computer
└── Dockerfile             # Server and web app in one container
```

---

## License

Private family project. Customize and self-host freely.
