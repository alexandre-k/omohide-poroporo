# How the encryption works

With encryption on, Google Drive stores the family's photos, videos and database copies, but Google cannot look into them. This page explains how that works. For making a key, turning it on, changing the key and opening the files without the album, see [Encryption in the README](../README.md#encryption). To find out whether all of it works, see [Checking that it works](#checking-that-it-works).

## In short

- Every file is encrypted **before** it reaches Google: by the phone or computer that sends it, or by the album's server.
- Every file has a key of its own. The album's keys open those, and **your key** opens the album's keys.
- The album looks and feels the same. Photos open as before, and videos play from anywhere.
- It is off until an owner turns it on.
- If your key is lost, so are the photos. Nobody can bring them back, not even Google.

## The three layers of keys

```mermaid
flowchart TD
    owner["<b>Your key</b><br/>DRIVE_ENCRYPTION_KEY<br/>on the server and in your password manager"]
    album["<b>The album's keys</b><br/>album-keys.age<br/>in the database and in Drive"]
    f1["<b>Key of photo 1</b><br/>at the start of its file"]
    f2["<b>Key of video 2</b><br/>at the start of its file"]
    f3["<b>Key of a database copy</b><br/>at the start of its file"]
    p1[("Photo 1")]
    p2[("Video 2")]
    p3[("Database copy")]
    owner -->|opens| album
    album -->|open| f1
    album -->|open| f2
    album -->|open| f3
    f1 -->|opens| p1
    f2 -->|opens| p2
    f3 -->|opens| p3
```

| Key | Who makes it | Where it is | Why it exists |
|---|---|---|---|
| **Your key** | You, with `age-keygen` | In the server's settings and in your password manager. Never in Drive or the database. | The one thing to keep safe. |
| **The album's keys** | The server, when encryption is first turned on and at each change of your key | In one small file, locked with your key. One copy is in the database, one in Drive. | Your key can change without encrypting a photo again. |
| **A file's key** | The server, at random, for each file | At the start of the encrypted file, locked with an album key. | A phone can encrypt its own upload without ever seeing a key that opens anything else. |

## Sending a photo or video

```mermaid
sequenceDiagram
    participant P as Phone or computer
    participant S as Album server
    participant G as Google Drive
    P->>S: I have a video of this size
    S->>S: Makes a key for this one file
    S->>G: Opens an upload
    S-->>P: Address of the upload, start of the file, its key
    loop In parts of up to 32 MB
        P->>P: Encrypts the next part
        P->>G: Sends it directly
    end
    P->>S: Done, please post it
    S->>G: Reads the start and the first and last piece
    S->>S: Checks that they open
    S-->>P: Posted
```

The file goes straight from the phone to Google and does not pass through the server, so uploads stay about as fast as without encryption. Previews, and files from a browser that cannot reach Google directly, go through the server, which encrypts them on the way.

A file that does not have the right size, or whose start or end does not open, is not posted.

## Looking at a photo or video

```mermaid
sequenceDiagram
    participant P as Phone or computer
    participant S as Album server
    participant G as Google Drive
    P->>S: The video, from minute 3 on
    S->>S: Works out which pieces that is
    S->>G: Only those pieces, please
    G-->>S: Encrypted pieces
    S->>S: Opens each piece as it arrives
    S-->>P: The video from there on
```

Each file is a row of pieces of 64 KiB that open one by one. Skipping ahead in a long video therefore reads only what is needed. The server knows the start of every file from its database, so it asks Google no extra question before a photo opens.

Phones and browsers get the opened photo over HTTPS and need no key. That is so unless you turn on [loading straight from Google Drive](direct-viewing.md): then a phone gets videos and full-size photos still encrypted, from Google, and the key of each one it shows from the server.

## Older photos

Turning encryption on also covers what is in Drive already. The server goes through the files one by one, in the background:

```mermaid
flowchart LR
    a["Store an<br/>encrypted copy"] --> b["Download it<br/>and open it"] --> c{"Same as<br/>the original?"}
    c -->|yes| d["The album uses<br/>the copy"] --> e["Original goes to<br/>Drive's trash"]
    c -->|no| f["Delete the copy,<br/>try again later"]
```

- The original stays in use until its copy has been checked, so stopping halfway loses nothing.
- It uses at most 8 MB/s, and drops to 0.25 MB/s while someone looks at photos or sends new ones.
- It pauses when less than 5 GB would be left in Drive.
- Google can still read an original while it is in the trash, which is 30 days unless you empty it.

## Changing your key

```mermaid
flowchart LR
    old["Old key"] -.->|opened| k1["album-keys.age<br/><i>deleted</i>"]
    new["New key"] -->|opens| k2["album-keys.age<br/><i>new</i>"]
    k2 --> photos[("All photos and videos,<br/>unchanged")]
```

The server opens the album's keys with the old key, adds a fresh one for new files, and locks them all with the new key. It stores that file in Drive, reads it back and compares it. Only then it switches over and deletes the old file for good, without the trash. This takes seconds, however large the album is.

Someone who had the old key **and** a copy of the old `album-keys.age` can still open the files from before the change if they can get at them. They cannot open anything newer.

## What it protects from

| Someone who has | can see the photos? |
|---|---|
| Google's side of Drive, or your Google account | **No.** They see file names, folders, sizes and times, and can delete files. |
| A copy of the Drive folder | **No.** |
| Your key, but no access to Drive or the server | **No.** |
| Your key and access to Drive | **Yes.** |
| Control of the album's server | **Yes.** The server holds the key, because it opens the files for the family. |
| A login to the album | **Yes**, as before. |
| A login that was taken away | **No.** With [loading straight from Google Drive](direct-viewing.md#what-it-changes-for-privacy), their device can for up to an hour still load and open files whose keys it was already given. |

This holds for encrypted files. An older photo that is still waiting, or whose original is still in Drive's trash, can be read by Google and by whoever has the account.

What stays readable in Drive:

- **File names:** the date and time taken.
- **Folders:** the short names of the people, and the months.
- **Sizes, times and the number of files.**

Names stay readable on purpose. If the album is ever gone, the files are still sorted by person and month once they are opened.

A file that was changed, cut short or swapped for another one does not open in the album. It is never shown wrongly without a word.

## Checking that it works

There are two checks. The one in the album looks at everything the server has. The one on your computer shows that you could do without the server, with the key from your password manager. Do both once after turning encryption on, and again after changing your key.

Both only read. Neither changes, repairs or deletes a file, shows a key, or leaves an opened photo or database on a disk.

### In the album

An owner opens 通知 and presses a button under 「きちんと守られているか確かめる」:

- **「すぐに確かめる」** looks at the keys, the newest backup, and about ten photos and videos, at most 100 MB: the newest one and a few at random.
- **「すべて確かめる」** opens every photo and video from the first to the last byte. It downloads them all, at 8 MB/s at most, so 100 GB take about four hours. It nearly stops while someone uses the album, goes on after a restart, and can be stopped.

It answers four questions:

| Question | Yes means |
|---|---|
| 鍵は合っていますか<br/>Is the key right? | The key on the server opens the album's keys in the database **and** in Drive, and no key that a file needs is missing in either. |
| アルバムがなくなっても開けますか<br/>Would the files open without the album? | They opened with only the keys from `album-keys.age` in Drive and the plain age format. The album's own code for playing videos and what its database knows of a file's key were not used. |
| バックアップは使えますか<br/>Is the backup good? | The newest database copy is from today or yesterday, opens, and passes SQLite's integrity check. An owner, every post from before that day, and the keys of its files are in it. |
| 写真・動画は元のままですか<br/>Are the photos still the originals? | Each file that was looked at is the original, byte for byte. |

A no comes with the reason. For photos and videos it lists which ones:

| It says | What happened |
|---|---|
| 壊れているか、途中で切れています | The file was changed or cut short. |
| 別のファイルに入れ替わっているか、先頭が壊れています | Another encrypted file is in its place, or its first bytes changed. |
| アルバムにない鍵で暗号化されています | None of the album's keys opens it. |
| 開けますが、元のファイルと違います | It opens, and its fingerprint is not that of the original. |
| Googleドライブに見つかりません | Someone deleted it in Drive. |
| ゴミ箱に入っています | Someone moved it to the trash in Drive. It can be put back for 30 days. |

If Google does not answer, the check waits and tries again. That is never reported as damage.

While encryption is off or older photos are still waiting, files that are not encrypted are only looked for in Drive, and it says how many they are.

### On your computer

This check needs no server and none of the album's code. It is what you would do if both were gone.

1. Install the [`age` tool](https://age-encryption.org) and Python 3.11 or newer. On a Mac: `brew install age python`.
2. In Google Drive, download `アプリ用データ` from the folder おもひでぽろぽろ, and one month of somebody's photos or as much as you like. Unpack what you get into one folder.
3. Download [`check_recovery.py`](../scripts/check_recovery.py) and run it on that folder:

   ```bash
   python3 check_recovery.py ~/Downloads/album
   ```

4. When it asks for your key, paste it **from your password manager**. This is how you find out that the copy there is the right one. The key is not shown or stored.

When all is well, it looks like this:

```text
-   Your key is age1...
OK  Key: your key opens the album's keys (album-keys.age).
OK  Backup: omohide-2026-12-30.db.age is whole and has the family and 1,204 posts.
OK  Photos and videos: 86 files opened, each the same as the original.
-   1,118 of the 1,204 encrypted photos and videos in the database copy are not in these folders, so nothing is said about them.

All that was checked is good.
```

The first line is the public part of your key, which the album shows too when you turn encryption on. A line with `NO` says what is wrong. The exit status is 1 then, and 2 when it could not check at all.

**Only a database copy.** Give it the two files instead of a folder:

```bash
python3 check_recovery.py album-keys.age omohide-2026-12-30.db.age
```

By hand, the same takes two commands. The first opens the copy with the keys that your key opens, the second should print `ok`. Delete the opened copy afterwards, because the family's names are in it:

```bash
age -d -i <(age -d -i omohide-key.txt album-keys.age) -o opened.db omohide-2026-12-30.db.age
sqlite3 opened.db 'PRAGMA integrity_check'
```

### What it cannot prove

"The original" is what the album knows of the file from before it was encrypted, as an MD5 fingerprint:

| The file | Where the fingerprint comes from | So "the same" means |
|---|---|---|
| Encrypted by the phone or computer | The page works it out from the picked file while it is sent | The same as what the phone handed over |
| Sent through the server | The server works it out as the file arrives | The same as what reached the server |
| Encrypted later, by the background work | Google's own fingerprint of the ordinary file | The same as what was in Drive before |

- A phone may convert a photo or video when it is picked, for example from HEIC to JPEG. The album never sees the version in the phone's own library, so it cannot compare with that.
- A file without a fingerprint is reported as opened with nothing to compare. This is rare: the phone could not read the file a second time, or an earlier version of the album took it through the server.
- MD5 finds every accidental change. Against someone who changes files on purpose, the encryption itself protects: without the album's keys nobody can make a file that opens.
- Previews are not looked at in the album. A broken one loses nothing.
- The server cannot know whether the key in your password manager is right. Only the check on your computer shows that.
- The checks look at one moment. A quick check says nothing about the photos it did not open.

## If something goes wrong

| What happened | What the album does |
|---|---|
| The key on the server is missing or wrong | It does not start, says in its log which public key it needs, and changes nothing. |
| `album-keys.age` disappeared from Drive | It puts it back at the next start or before that night's database copy. |
| The server is lost | A database copy, your key and Drive are enough to [restore it](../README.md#restoring). |
| The album is gone for good | Your key, Drive and the free `age` tool [open everything](../README.md#without-the-album). |
| Your key is lost | While the server still runs, turn encryption off and press 「元の形に戻す」, or [change the key](../README.md#changing-the-key): the server still has the old one. Without the server, the photos are lost. |

## For developers

**Format.** Every encrypted file is a standard [age v1](https://age-encryption.org/v1) file, so nothing here is a format of our own.

| Part | Content |
|---|---|
| Header | The random 16-byte file key, wrapped for one album key (X25519, or a post-quantum hybrid when your key is of that kind), and a MAC |
| Nonce | 16 bytes. HKDF-SHA-256 of the file key with this nonce gives the 32-byte payload key |
| Pieces | 64 KiB each with ChaCha20-Poly1305, plus a 16-byte tag. The nonce of a piece is its number and a flag for the last one, so none can be moved, left out or cut off |

The `age` library makes and opens the headers. The pieces are done with `ring` on the server and `@noble/ciphers` in the page, because the library handles only whole files and a video is played from the middle.

A browser gets the header and the payload key of the file it is uploading. That key opens this one file, which the browser has anyway. If an upload breaks off, it goes on with the same file and key, and the key is never used for another file.

**Database** ([`0014`](../server/migrations/0014_drive_encryption.sql), [`0017`](../server/migrations/0017_album_keys.sql)). Whether a file is encrypted belongs to the file and not to the setting, so both kinds live side by side.

| Table | Content |
|---|---|
| `drive_encryption` | The setting |
| `drive_encrypted_files` | Header, album key, type, size and MD5 of each encrypted file. Without the album's keys, a header opens nothing |
| `drive_album_keys` | The album's keys, locked with yours |
| `encryption_check`, `encryption_checked_files` | The last check and what it found ([`0018`](../server/migrations/0018_encryption_check.sql)) |
| `drive_conversions` | Copies of older files that are not in use yet, cleaned up after a restart |

**Code.**

| File | Job |
|---|---|
| [`server/src/encryption/mod.rs`](../server/src/encryption/mod.rs) | Keys and headers |
| [`server/src/encryption/pieces.rs`](../server/src/encryption/pieces.rs) | Pieces, and which ones a part of a video needs |
| [`server/src/storage/gdrive_keys.rs`](../server/src/storage/gdrive_keys.rs) | The album's keys, the check at the start, changing your key |
| [`server/src/storage/gdrive_encryption.rs`](../server/src/storage/gdrive_encryption.rs) | Reading encrypted files and checking uploads |
| [`server/src/storage/gdrive_convert.rs`](../server/src/storage/gdrive_convert.rs) | Older files, and making way for the family |
| [`server/src/storage/gdrive_check.rs`](../server/src/storage/gdrive_check.rs) | The check in the album |
| [`scripts/check_recovery.py`](../scripts/check_recovery.py) | The check on a computer |
| [`src/upload/encrypt.ts`](../src/upload/encrypt.ts) | Encrypting in the page |
| [`encryption_tests.rs`](../server/src/routes/encryption_tests.rs), [`encryption_check_tests.rs`](../server/src/routes/encryption_check_tests.rs) in `server/src/routes` | Tests of all of the above against a stand-in for Google Drive. The check on a computer runs there with the real `age` tool |
