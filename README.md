<div align="center">

# おもひでぽろぽろ (Omohide Poroporo)

**A warm, private family photo & video album built for everyday sharing.**

LINE Login · Google Drive (AI Pro) or AWS S3 · LINE Messaging & ntfy Alerts · Minimal Rust API on k3s

[![React](https://img.shields.io/badge/Frontend-React%2019%20%2B%20Vite-61DAFB?logo=react&logoColor=white)](./src)
[![Rust](https://img.shields.io/badge/Backend-Rust%20%2B%20axum-DEA584?logo=rust&logoColor=white)](./server)
[![Storage](https://img.shields.io/badge/Storage-Google%20Drive%20%7C%20S3-4285F4?logo=googledrive&logoColor=white)](./server/src/storage)
[![Deploy](https://img.shields.io/badge/Deploy-k3s%20%2B%20Cloudflare%20Tunnel-326CE5?logo=kubernetes&logoColor=white)](./deploy/k3s)

<br />

<img src="docs/assets/demo.gif" alt="Omohide Poroporo app walkthrough demo" width="380" />

</div>

---

## Features

- **Private Family Space (Single-Family)** — Relatives join with an invite code, and owners [add and remove people](#your-family) in the album, so only the family can browse and upload.
- **LINE Login v2.1 (PKCE)** — Passwordless sign-in with `S256` PKCE, HS256 ID-token verification, and `HttpOnly` session cookies.
  - On an iPhone, the LINE app opens its answer in the default browser, wherever the login started, and only the browser that started it can finish it. A login from Safari or Chrome that lands elsewhere therefore shows one button that goes back there. From any other browser, people log in once more where they landed.
- **Every Photo Within Reach** — The timeline loads as you scroll, sorted by the date a photo was taken or by when it was added, for everyone or for the people you pick.
- **Search** — Find a photo by a word in its caption or comments or by a name, however it is typed (かめら, カメラ, ｶﾒﾗ), or go straight to a day.
- **Auto-Organized Member Albums** — Tag who appears in a photo or video and it automatically shows up in each member's album.
- **Add Up to 100 at Once** — Files start sending as soon as they are picked. Meanwhile, pick a name and tap everything that person is in. Each file keeps the date it was taken, and the family gets one notification for the whole batch.
- **No Duplicates** — A picked file that is byte for byte in the album already is left out, with a way to add it anyway. A post from the same second is only marked, because phones often convert a video each time it is picked.
- **Edit & Delete** — Correct a caption, the people in a photo or its date, and delete photos, albums, share links and news entries, always after a confirmation ([details](#editing-and-deleting)).
- **Optional Encryption** — With your own key, Google stores the photos, videos and backups but cannot look into them ([setting it up](#encryption), [how it works](docs/encryption.md)).
- **Swappable Media Storage (`STORAGE_BACKEND`)** —
  - **`gdrive` (default)**: Uses a personal **Google AI Pro** account's Drive quota via a one-time OAuth refresh token (`drive.file` least-privilege scope), [uploads straight from the browser to Drive](#how-uploads-travel), and HTTP `Range` streaming for smooth video seeking. Files are sorted into [a folder per person](#folders-in-google-drive).
  - **`s3`**: Direct browser-to-S3 presigned `PUT`/`GET` URLs — works with AWS S3, Cloudflare R2, MinIO, or Backblaze B2 with zero pod bandwidth.
- **Daily Database Backup** — With `gdrive`, a checked copy of the database goes to Google Drive every night ([details and restore](#database-backup)).
- **Alerts for Owners** — When the backup, Google Drive or the server's disk stays broken, owners hear of it [once on LINE](#when-something-breaks), and again when it works.
- **The Album's Own Notifications** — Free and without a monthly limit, on iPhone, Android and computers. A picture guide in Japanese leads the way, and whoever does nothing [keeps getting LINE messages](#the-albums-own-notifications).
- **Dual Push Notifications** — Async best-effort fan-out to both **LINE Messaging API** (multicast) and **ntfy** (with deep links back to the moment).
- **Hearts & Comments** — Relatives answer a photo right in the album. The poster sees it in the in-app news (no LINE message, so it never counts toward the monthly limit), and share links never show any of it.
- **When and Where** — The timeline goes by the date in the photo itself, and shows the town it was taken in with a small map ([where that comes from](#dates-and-places)).
- **On This Day** — A message in the morning with what was photographed on the same date in past years, kept within a [share of the free messages](#on-this-day).
- **Share Links** — Share an individual moment, a 1–5 photo bundle, or a whole member album without making your bucket or Drive public. A link opens only for people who joined the album ([what it shows](#share-links)).
- **Minimal Footprint** — One container: a tiny Rust (`axum`) binary that serves the API and the built SPA, backed by SQLite (WAL mode). The SPA can also be hosted on a CDN.

---

## Screenshots

<table>
  <tr>
    <td align="center" width="20%">
      <img src="docs/assets/01-login.png" alt="LINE Login screen" /><br />
      <sub><b>Sign In</b><br />LINE Login & invite code</sub>
    </td>
    <td align="center" width="20%">
      <img src="docs/assets/02-timeline.png" alt="Family timeline" /><br />
      <sub><b>Timeline</b><br />Filter by family member</sub>
    </td>
    <td align="center" width="20%">
      <img src="docs/assets/03-albums.png" alt="Individual member albums" /><br />
      <sub><b>Albums</b><br />Auto-grouped by person</sub>
    </td>
    <td align="center" width="20%">
      <img src="docs/assets/04-upload.png" alt="Upload photo or video" /><br />
      <sub><b>Upload</b><br />Thumbnails & progress bar</sub>
    </td>
    <td align="center" width="20%">
      <img src="docs/assets/05-notifications.png" alt="Notifications and subscriptions" /><br />
      <sub><b>Notifications</b><br />LINE Messaging & ntfy</sub>
    </td>
  </tr>
</table>

---

## Architecture

```mermaid
flowchart LR
  Browser["Browser (React + Vite SPA)"]
  CDN["CDN Hosting"]
  Traefik["k3s Ingress / Cloudflare Tunnel"]
  API["Rust / axum API"]
  DB[("SQLite (WAL, PVC)")]
  LINE["LINE Login v2.1"]
  GDrive["Google Drive API v3\n(drive.file OAuth)"]
  S3["AWS S3 / R2 / MinIO\n(Presigned PUT/GET)"]
  LINEMsg["LINE Messaging API"]
  Ntfy["ntfy"]

  CDN --> Browser
  Browser -- "HTTPS /api/*" --> Traefik --> API
  Browser -- "OAuth Redirect" --> LINE
  API -- "Token Exchange" --> LINE
  API --> DB
  API -- "STORAGE_BACKEND=gdrive" --> GDrive
  API -- "STORAGE_BACKEND=s3" --> S3
  Browser -- "Photos and videos (upload)" --> GDrive
  Browser -. "Direct upload/download (S3)" .-> S3
  API -. "Async push" .-> LINEMsg
  API -. "Async push" .-> Ntfy
```

---

## Quick Start (Local Development)

### 1. Environment variables

Copy `.env.example` and fill in your credentials:

```bash
cp .env.example .env
```

#### Your family

`FAMILY_NAME` is the album's name, and the only thing about your family in the settings. The people are managed in the album.

**Starting a new album.** Nobody is in it yet. Log in with LINE and enter `FAMILY_INVITE_CODE`: the first person to do so becomes the owner, so do that before you give the code to anyone else. Everybody without the code sees only the login page.

**Adding and removing people.** An owner opens アルバム → 家族を編集. Everybody else reads there who the owners are.

| | Logs in with LINE | Has an album, can be tagged |
|---|---|---|
| オーナー | yes, manages the family, and can [edit and delete](#editing-and-deleting) what anyone made | yes |
| ログインする | yes | yes |
| ログインしない | no (a small child, for example) | yes |

- The album shows the short name (呼び名) everywhere. A full name can be added; it helps people find themselves when they join, and the search finds it too.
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

### 2. Google Drive refresh token (one-time, when `STORAGE_BACKEND=gdrive`)

Personal Google AI Pro accounts cannot use standalone Service Accounts (which have 0 bytes of Drive quota). Instead, authorize once with the owner account using the narrow `https://www.googleapis.com/auth/drive.file` scope:

```bash
cd server
GDRIVE_CLIENT_ID=... GDRIVE_CLIENT_SECRET=... cargo run -- gdrive-auth
```

The OAuth client is one from Google Cloud > Credentials (type **Desktop app**), in a project with the Google Drive API enabled.

> **Tip:** Switch your Google Cloud OAuth consent screen to **In production** so the refresh token does not expire every 7 days.

#### How uploads travel

Photos and videos go straight from the browser to Google Drive. The server opens a resumable upload for each file and gives the browser an address that is good for that file only; the Google token never leaves the server. After a broken connection the browser asks the server how far Drive got and sends the rest. Before a post counts, the server checks with Drive that the whole file is there.

- Captions, tags and the small preview pictures go through the server. So do files from a browser that cannot reach Drive at all; the log then says `a file comes through the server`, and a proxy's size limit applies (100 MB on Cloudflare's Free and Pro plans).
- The phone makes the preview of a video while adding it. When it cannot in time, the video is posted without one, and the next phone that opens it in the album makes the preview then. Until it is there, the album says so in place of the black that a phone would show.
- Drive answers only pages from `FRONTEND_ORIGIN`, so it must be exactly the address people open.
- What was sent but never posted moves to Drive's trash after a week.
- Without a network the page says so and waits, however long it takes; tags and captions stay. While it sends, it asks the server whether the album can be reached, because a phone often believes to be online when nothing gets through. Tries that a lost network or a locked phone cut short do not count. The page has to stay open: iOS stops it while the phone is locked, it goes on after unlocking, and a page that was closed or reloaded has forgotten what was not posted yet.

#### Folders in Google Drive

```text
おもひでぽろぽろ/
├── はなこ/
│   └── 2026-12/
│       ├── 2026-12-29 2232 3f9a1c.jpg
│       └── 2026-12-30 0915 b07d42.mov      (shortcut to たろう's file)
├── たろう/
│   └── 2026-12/
│       └── 2026-12-30 0915 b07d42.mov
└── アプリ用データ/                           (the app's own: thumbnails, uploads not posted yet,
                                              database backups)
```

- A photo goes under the person tagged in it. With several people it is stored once, with the first of them in the family list, and the others get a shortcut. With no one tagged it goes under whoever uploaded it.
- Folder names are the short names in the album and follow a change there. Dates and times are Japanese time.
- Filing happens in the background after the post. The server files whatever is not in place yet when it starts, after every post or delete, and every 10 minutes, so photos from an older version move in by themselves and a Drive error only delays it.
- Files keep their Drive id, so you can rename or move files and folders in Drive yourself; the app still plays them and does not move them back. Moving a file to the trash removes it from the app too, once Drive empties the trash.
- A photo deleted in the app goes to Drive's trash, where the owner of the Drive can get it back for 30 days.
- The server never deletes a folder: with `drive.file` it cannot see what else is in there. Month folders that an older version left at the top of the Drive stay behind without the app's files, for you to delete.

#### Editing and deleting

The "…" on a photo or video saves the original, edits its caption, the people in it and its date, or deletes it. The picture itself cannot be changed. An edit notifies nobody.

| What | Who can delete it | What goes | What stays |
|---|---|---|---|
| Photo, video | whoever posted it, an `owner` | the post with its hearts and comments, for everyone | the file, in Drive's trash for 30 days |
| Album | an `owner` | photos of only that person, and the album's share links | photos with someone else in them, without this person's tag; the person, with an empty album |
| Share link | whoever made it, an `owner` | access through the link | the photos |
| News of a new photo | whoever posted, an `owner` | the entry, for everyone | the photo |
| News of a heart or comment | whoever it is for | the entry | the photo, the heart or comment |

- 「保存」 in the same menu gives anyone in the family the original in full quality, named by its date. On an iPhone or iPad it goes through the share sheet into Photos; a file over 50 MB goes to the Files app instead, so that it never has to fit in memory. A share link shows photos but does not offer the original as a download.
- Editing follows the same rule as deleting a photo. The server enforces both.
- A person disappears from the album list only when an owner [removes them](#your-family).
- Taking a file out of Drive's trash does not put it back in the app. Post it again.
- With `STORAGE_BACKEND=s3` there is no trash, and a deleted file is gone at once.

#### Dates and places

After a photo or video is posted, the server reads its file once: the date, the position and the phone or camera (`server/src/details/`). Those that were in the album before are read the same way at the next start. A date that someone corrected by hand always stays.

- **Nobody outside is asked.** The place names and the two maps come with the album, because a map service would learn where the family has been. `server/places/build.py` makes them from [国土数値情報（行政区域データ）](https://nlftp.mlit.go.jp/ksj/) (国土交通省) by way of [japan-topography](https://github.com/smartnews-smri/japan-topography), and from [Natural Earth](https://www.naturalearthdata.com/).
- **How exact:** 市区町村 in Japan, the country and the nearest larger town abroad. The borders are simplified, so right beside one the name can be the neighbour's. Only the position to about a kilometre is stored.
- **Who sees it:** the family. Share links never show a place.
- **When it is missing:** the file says nothing. Chat apps such as LINE take the date and the position out of photos they send, and some phones leave out the position when a photo is picked for a website. The card then says 撮影日の記録なし, and the date can be set with 編集.

### 3. Run the Rust API server

```bash
cd server
cargo run
```

The API listens on `http://127.0.0.1:8080` with `/healthz` ready for probes.

### 4. Run the frontend

```bash
bun install
bun run dev
```

Vite proxies `/api/*` to `http://127.0.0.1:8080` automatically during local development.

### Verification

```bash
bun run lint && bun run build
cd server && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

---

## Switching Storage to AWS S3

No frontend changes are needed — update your server config:

```env
STORAGE_BACKEND=s3
S3_BUCKET=your-family-bucket
S3_REGION=ap-northeast-1
# Optional for R2 / MinIO / Backblaze B2:
S3_ENDPOINT_URL=
S3_FORCE_PATH_STYLE=false
```

In `s3` mode, the API issues short-lived presigned `PUT` and `GET` URLs so photo/video bytes travel directly between the browser and your bucket.

---

## Deployment on k3s

Standalone k3s manifests and a minimal container image are included:

- [`Dockerfile`](./Dockerfile) — multi-stage build of the SPA and the Rust release binary on `debian:bookworm-slim` (runs as non-root UID `10001`). `STATIC_DIR` points at the SPA; set it empty for an API-only container.
- [`deploy/k3s/`](./deploy/k3s/) — Kustomize manifests (`Deployment`, `Service`, `Ingress`, `PersistentVolumeClaim`, `ConfigMap`, `secret.example.yaml`).

For homelab GitOps deployments, the app is configured to run under the `omohide-poroporo` namespace with:
- Restricted Pod Security Admission (`enforce: restricted`, read-only root filesystem)
- Zero-trust `NetworkPolicy` (ingress from Traefik & `cloudflared`; egress to DNS and HTTPS `:443`)
- LAN access at `http://omohide-poroporo.home.arpa`
- Public access via Cloudflare Tunnel at `https://omohide-poroporo.packetwraith.site`

Every push to `main` runs [`deploy.yml`](./.github/workflows/deploy.yml): checks, image build to `ghcr.io/alexandre-k/omohide-poroporo`, then a commit in `homelab-gitops` that pins the new `tag@digest`, which Flux rolls out. It needs one Actions secret in this repository:

| Secret | What it is |
|---|---|
| `GITOPS_REPO_TOKEN` | Fine-grained GitHub token for `homelab-gitops` only, **Contents: read and write** |

App credentials (LINE, Google Drive) and the family's names live in `homelab-gitops`, in `apps/omohide-poroporo/omohide-poroporo-secrets.sops.yaml`.

**On the phones.** Whoever opens the album or comes back to it gets the newest version, without doing anything:

- The browser does not keep the start page, so every visit asks the server. The files it names carry a hash of their content and are kept for a year.
- A page that is still open looks for a new version when somebody comes back to it, and every ten minutes. It loads it by itself and opens where it was.
- An open dialog or photo, typed text, chosen photos, an upload or a video that plays is not interrupted. The page loads the new version when that is over or on the way to another screen, and until then shows 「アルバムが新しくなりました」 with a button.
- It loads each version by itself once in ten minutes at most, so it cannot go in circles.
- A running photo frame stays as it is until it is closed.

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

2. Put it in as `GDRIVE_REFRESH_TOKEN`, in `apps/omohide-poroporo/omohide-poroporo-secrets.sops.yaml` in `homelab-gitops`, and push.
3. The server reads it when it starts. If the pod does not restart by itself: `kubectl -n omohide-poroporo rollout restart deploy/omohide-poroporo`.

If this happens every week, the OAuth consent screen is still in *Testing*. Switch it to *In production* first.

---

## On This Day

When there are photos or videos from the same date in past years, the family gets one LINE message, and the timeline shows them at the top all day.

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
| **LINE's monthly limit** | LINE counts every recipient. The server asks LINE for the limit and what is used. Memories take at most a quarter of the month's messages, spread over the month, and pause when new photos have used more than their even pace. If LINE does not answer, nothing is sent. |
| **Turning it off** | Each person has a switch under 通知. |
| **The pictures** | Not in the message: LINE could only show them from an address that is open to everyone. The message links to the album, which asks for the login. |

The log has a line per day: `kubectl -n omohide-poroporo logs deploy/omohide-poroporo | grep "on this day"`.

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

---

## Share Links

A link opens a page of its own (`/?share=<token>`), in Japanese, and only for family: whoever opens it logs in with LINE and must have joined the album. Someone who has not joined yet can enter the invite code right there, and then sees the photos. Everyone else sees none of them.

- **Shown:** the shared photos and videos, and the last day the link works.
- **Not shown:** names, comments, dates, who posted, and everything else in the album. The server sends the page only the kind and the address of each photo.
- **An album link follows the album:** photos tagged with that person later on are in it, too, also when others are in the picture.
- **How long:** until the end of the 30th day (Japan time). Passed on to someone outside the family, it opens nothing.
- **Position and device are taken out:** an original file says where, when and with what it was taken. The page gets JPEG, PNG and WebP photos with only the picture (and how the phone was held), and MP4 and MOV videos with those parts overwritten. Of any other photo, like HEIC, it gets the preview; any other video does not play.
- **Kept to those who have it:** every page asks search engines to stay away, and other sites are not told the address.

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

3. Give the server the line that starts with `AGE-SECRET-KEY-1` as `DRIVE_ENCRYPTION_KEY`. In `homelab-gitops` that is a new key in `apps/omohide-poroporo/omohide-poroporo-secrets.sops.yaml`:

   ```bash
   sops apps/omohide-poroporo/omohide-poroporo-secrets.sops.yaml
   ```

   Its checks want every secret in `scripts/rotation.yaml`. This one must never be rotated by a script:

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

- **Did it work?** Today's file is in that folder, and the log has a line for it: `kubectl -n omohide-poroporo logs deploy/omohide-poroporo | grep "database backup"`. A failure is logged as `database backup FAILED` with the reason and tried again every hour. The album keeps running either way.
- **Who can see it:** the copy holds names, LINE user ids and share links, but no logins (sessions) and none of the server's keys. The app has no way to show it. The folder is set to *limited access*, so sharing the album folder in Drive does not share the copies. Don't share the backup folder itself.
- To keep a copy for good, move it out of that folder or rename it.

### Restoring

The keys are not in the copy. They come from the encrypted secrets in `homelab-gitops`, so keep the age key that opens those somewhere other than the server as well.

1. Download the copy from Drive, for example `omohide-2026-12-29.db`, to the server. One that ends in `.age` is [opened with your key](#without-the-album) first. After a disk failure take the newest one from **before** it: a server that starts with an empty disk begins a new, empty album and backs that up too.
2. Stop the app:

   ```bash
   flux suspend kustomization omohide-poroporo
   kubectl -n omohide-poroporo scale deploy/omohide-poroporo --replicas=0
   kubectl -n omohide-poroporo wait --for=delete pod -l app.kubernetes.io/name=omohide-poroporo --timeout=90s
   ```

3. On the server, set the current database aside. All three files (`.db`, `.db-wal`, `.db-shm`) have to go, because a leftover `-wal` would damage the restored one:

   ```bash
   sudo sh -c 'cd /external/app-data/omohide-poroporo/data && mkdir before-restore && mv omohide.db* before-restore/'
   ```

4. Put the copy in its place, from the folder you downloaded it to:

   ```bash
   sudo install -o 10001 -g 10001 -m 600 omohide-2026-12-29.db /external/app-data/omohide-poroporo/data/omohide.db
   ```

5. Start the app:

   ```bash
   flux resume kustomization omohide-poroporo
   kubectl -n omohide-poroporo scale deploy/omohide-poroporo --replicas=1
   ```

Everyone logs in with LINE again, without the invite code. Photos open as before, because the database points to them by Drive id, which stays the same. Photos posted after the copy was made are still in Drive but not in the album, so post them again. Photos deleted after it are listed again, without a picture once Drive has emptied its trash. Once all is well, delete the `before-restore` folder.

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

## Project Layout

```text
.
├── src/                  # React 19 + Vite + Tailwind v4 SPA
│   ├── api/client.ts     # Typed API client + XHR upload progress
│   ├── components/       # Timeline, Albums, Upload, Login, Notifications, Modals
│   ├── slideshow/        # Digital photo frame for a tablet or TV
│   └── utils/media.ts    # Client-side WebP thumbnailing & video duration extraction
├── server/               # Rust (axum) backend
│   ├── migrations/       # Single-family SQLite schema
│   └── src/
│       ├── backup.rs     # Daily copy of the database
│       ├── problems/     # Tells owners when something stays broken
│       ├── on_this_day.rs # Daily LINE message with photos from past years
│       ├── auth/         # LINE Login v2.1 PKCE + HttpOnly session cookies
│       ├── encryption/   # Files that only the album's key opens (age format)
│       ├── family.rs     # Roles, and the parser for the old FAMILY_MEMBERS
│       ├── notify/       # LINE Messaging API + ntfy async dispatcher
│       ├── push/         # The album's own notifications (Web Push)
│       ├── routes/       # REST API endpoints + Range media streaming
│       └── storage/      # StorageProvider trait (Google Drive + AWS S3), folders in Drive
├── deploy/k3s/           # Standalone Kustomize manifests
├── docs/encryption.md    # How the encryption works
├── docs/assets/          # README screenshots & animated demo GIF
└── Dockerfile            # Minimal non-root container (API + SPA)
```

---

## License

Private family project. Customize and self-host freely.
