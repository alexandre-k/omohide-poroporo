# Loading straight from Google Drive

Phones and computers of the family can load videos and full-size photos from Google Drive themselves, so that they no longer pass through the album's server. This is off until you set it up. It needs [encryption](encryption.md), because Google Drive has no other safe way to give one private file to one phone.

日本語の要約：動画と元の画質の写真を、サーバーを通さずに家族の端末へ直接届ける機能です。暗号化がオンで、すべてのファイルの暗号化が終わっている場合だけ動きます。下の手順でGoogleの閲覧専用アカウントを作り、鍵を`GDRIVE_VIEWER_KEY`に入れてから、「通知」の「Googleドライブから直接読み込む」で選びます。

## In short

- The phone gets the **encrypted** file from Google and opens it itself, with the key of that one file from the album's server.
- When anything goes wrong, the server takes over, even in the middle of a video. Nobody has to do anything.
- Small previews, screen-size copies of photos, and everything behind a share link still come from the server.
- The first time anybody looks at a file, it still comes through the server. From then on it comes from Drive.

## Setting it up

Before you begin, 通知 has to say 「アルバムの写真・動画は、すべて暗号化されています。」. Until then nothing loads directly, even when all of this is done.

1. Open [Service accounts](https://console.cloud.google.com/iam-admin/serviceaccounts) in the Google Cloud console and pick the project that the album already uses for Drive.
2. Press **Create service account** and give it a name, such as `album-viewer`. Give it **no** role and no access for other people, and finish.
3. Open the new account, then **Keys** > **Add key** > **Create new key** > **JSON**. The browser saves a file. If Google says that an organization's policy forbids keys, its administrator has to allow them for this project.
4. Turn the file into one line:

   ```bash
   base64 < downloaded-file.json | tr -d '\n'
   ```

5. Give that line to the server as `GDRIVE_VIEWER_KEY`. On the author's server that is a new key in the encrypted secrets of `homelab-gitops`, with its entry in `scripts/rotation.yaml`, as for [`DRIVE_ENCRYPTION_KEY`](../README.md#making-the-key). Then delete the downloaded file. The line is a secret: it belongs in no chat, no mail and no repository.
6. After the restart, open 通知 as an owner. Under 「Googleドライブから直接読み込む」 choose **オーナーだけ** first.
7. Open the album again on your phone and play the same video twice, with some skipping the second time. 通知 then says how much this phone loaded directly.
8. When all is well, choose **家族みんな**. **使わない** ends it at any time.

Do not share any folder with the new account. The album shares single files with it, by itself.

## How it works

```mermaid
sequenceDiagram
    participant P as Phone or computer
    participant S as Album server
    participant G as Google Drive
    P->>S: May I load video 2 myself?
    S->>S: Checks the login, and that everything is encrypted
    S-->>P: A view-only pass for an hour, and the key of video 2
    P->>G: These pieces of video 2, with the pass
    G-->>P: Encrypted pieces
    P->>P: Checks and opens each piece
```

Google's pass opens everything that its account can see, so the account can see almost nothing: only photos and videos that are encrypted, each shared by itself when somebody first looks at it, after the server has checked its beginning and end. It never sees a folder, a preview, a database copy, `album-keys.age` or a file that is not encrypted, not even one in the trash. It can change and delete nothing.

The work on the phone is done by the album's service worker ([`src/direct`](../src/direct)). It keeps the pass, the keys and what it opened in memory only, and forgets them at a logout.

The server gives out no pass while a photo or video is not encrypted, and stops as soon as encryption is turned off.

## What it changes for privacy

- **Somebody you remove from the family** gets no new pass and no new key from that moment on. A pass that they already have works for up to an hour. Until then they could still load encrypted files that the account can see, and open those whose keys their device was given. They could have saved the same photos before.
- **Everyone whose devices load directly** can probably learn a little more with technical skill: the pass also lists the shared files with their names, which are the date and time taken, and the Google address of the account that owns the album's Drive. The album never shows either. Google's documentation names the owner among a file's details and gives no exception for people who can only view.
- **Google** still cannot see what is in the files. It can now see the internet address of the device that loads one, and when. Before, it only saw the server.

## Where it does not work

These load through the server, as before:

- LINE's own browser on an iPhone, and any other browser without service workers.
- Videos over 200 MB in Safari and other browsers on an iPhone, which would keep too much of them in memory.
- Saving a file over 100 MB, or over 50 MB on an iPhone. The browser fetches those by itself.
- For a while, files that Google did not give. It allows only so many shares in a day; the server then waits six hours and tries again.

It was tested with a stand-in for Google Drive, not with Google itself or on a real phone. So begin with オーナーだけ.
