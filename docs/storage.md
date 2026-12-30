**English** · [日本語](storage.ja.md)

# Where to keep the photos for a long time

A family album only grows, and videos make it grow fast. This page compares places for the photos and videos over many years, as seen from Japan. What works with the album today and what is only an idea is marked.

Prices were read on 29 and 30 December 2026 and [change](#sources). Dollar prices are before tax, at ¥162.7 to the dollar.

## In short

**For a family, stay with Google Drive and keep a second copy on a disk at home.** From about 1 TB on, add a third copy in a cheap archive.

1. **Google Drive** holds the album. It works today, costs ¥1,450 a month for 2 TB, and getting everything back costs nothing.
2. **A disk at home** is what is left when the Google account is locked, closed or emptied by mistake. 4 TB cost about ¥25,000 once.
3. **Amazon's S3 Glacier Deep Archive** is for the day when both are gone. It costs about ¥330 a month per TB, but fetching 1 TB costs about ¥17,500 and takes up to two days.

One place is never enough, however good it is. The usual rule is 3-2-1: three copies, on two kinds of storage, one of them somewhere else.

## How full is it now?

Owners see it near the end of 通知: how much of the Google account's space is used, and how much of that the album's photos and videos are. Gmail, Google Photos and Drive's trash count toward the same space. The album also warns its owners when less than 5 GB is left.

When a Google account is full, nothing new can be stored, but what is there can still be opened. After two years over the limit, Google may delete it.

## The choices side by side

What it costs **per month** to keep this much:

| | 300 GB | 1 TB | 4 TB | 10 TB | With this album |
|---|---|---|---|---|---|
| **Google Drive** | ¥725 (400 GB) | ¥1,450 (2 TB) | ¥2,900 (5 TB) | ¥14,500 (20 TB) | **Works now** |
| **Cloudflare R2** | ¥870 | ¥2,980 | ¥12,000 | ¥30,100 | Works as the main storage, [with limits](#s3-compatible-storage) |
| **Backblaze B2** | ¥330 | ¥1,120 | ¥4,510 | ¥11,300 | The same |
| **Wasabi** | ¥1,300 | ¥1,300 | ¥5,200 | ¥13,000 | The same |
| **Amazon S3**, Tokyo | ¥1,220 | ¥4,070 | ¥16,300 | ¥40,700 | The same |
| **S3 Glacier Instant Retrieval**, Tokyo | ¥240 | ¥810 | ¥3,250 | ¥8,140 | The same, on S3 |
| **S3 Glacier Deep Archive**, Tokyo | ¥100 | ¥330 | ¥1,300 | ¥3,250 | Only as a second copy |
| **A disk at home** | ¥420 (4 TB) | ¥420 (4 TB) | ¥820 (8 TB) | two of 8 TB: ¥1,630 | Only as a second copy |

The disks are the price of one, ¥25,000 for 4 TB and ¥48,980 for 8 TB, spread over five years.

What it takes to **get everything back**:

| | 1 TB | 4 TB | Waiting time before the download |
|---|---|---|---|
| **Google Drive** | free | free | none |
| **Cloudflare R2** | free | free | none |
| **Backblaze B2** | free up to three times what is stored, per month | free | none |
| **Wasabi** | free up to what is stored, per month | free | none |
| **Amazon S3**, Tokyo | ¥16,700 | ¥72,300 | none |
| **S3 Glacier Instant Retrieval** | ¥21,600 | ¥91,900 | none |
| **S3 Glacier Deep Archive** | ¥17,500 | ¥75,600 | up to 48 hours, or 12 hours for about ¥2,800 more per TB |
| **A disk at home** | free | free | none |

The download itself takes about 4.5 hours per TB at 500 Mbit/s, and about 22 hours at 100 Mbit/s. Amazon gives away the first 100 GB of downloads each month.

## Google Drive

**Works now.** The album is made for it: folders per person that you can browse in Drive, a trash that keeps deleted photos for 30 days, a daily copy of the album's records, and [encryption](encryption.md) if you want it.

- **Getting bigger:** the album needs no change for a larger plan. Google says that an upgrade can take up to 24 hours to become active.
- **Where it stops being cheap:** 5 TB cost ¥2,900 a month, and the next plan, 20 TB, costs ¥14,500. At about 4 TB it is time to think again.
- **What can go wrong:** not the disks at Google, but the account. Everything depends on one login and one payment. An account that nobody uses for two years is deleted with everything in it, except when it is used for a running subscription.
- **What helps:** give the account a recovery phone number and address. Google's [Inactive Account Manager](https://support.google.com/accounts/answer/3036546) can let someone else in the family have the data if you no longer use the account.

## S3-compatible storage

**Works as the main storage, with limits.** With `STORAGE_BACKEND=s3` the album keeps its photos in Amazon S3 or in a service that speaks the same language, like Cloudflare R2, Backblaze B2, Wasabi or MinIO. See [Switching Storage](../README.md#switching-storage-to-aws-s3).

Before you choose it, know what is missing compared with Google Drive:

- **No move.** The album does not bring photos from Drive along, and cannot use both at once. It is a choice for a new album.
- **No copy of the album's records.** Who is in a photo, captions and dates are only in the database on your server. You have to back that up yourself.
- **No encryption with your own key**, no folders by person, and no trash: a deleted photo is gone at once.
- **The bucket has to allow your album's address** (CORS, for `PUT` and `GET`), and one file can have 5 GB at most.
- The album's tests do not cover these services. Try it with a few photos and a long video first.

Among them:

- **Cloudflare R2:** downloads are free, which suits an album that people look at every day. The first 10 GB cost nothing. Its cheaper class (Infrequent Access) costs $0.01 per GB and month, plus $0.01 per GB read.
- **Backblaze B2:** the lowest price here for storage that answers at once. Its data centres are in the US, Canada and the Netherlands, so videos start a little later in Japan.
- **Wasabi:** bills at least 1 TB, and at least 90 days for each file.
- **Amazon S3:** has a region in Tokyo, but every video that someone watches counts as a download, at $0.114 per GB after the first 100 GB of the month.
- **S3 Glacier Instant Retrieval:** a rule on the bucket can move older photos there. They still open at once, so the album needs no change. Each look costs $0.03 per GB on top of the download, and each file is billed for at least 90 days.
- **In Japan and in yen:** [Sakura's object storage](https://cloud.sakura.ad.jp/products/object-storage/) costs ¥495 a month for 100 GiB, then ¥49.5 for every 10 GiB more, which is close to Amazon's price.

All of the bigger ones are built to lose practically nothing: Amazon and Cloudflare both state 99.999999999% per year. As with Google, the weak point is the account. Amazon, for example, deletes the content 90 days after an account is closed.

## Archive storage

**Only as a second copy.** S3 Glacier Deep Archive is the cheapest place in this comparison, because the files are not at hand. A photo has to be ordered first and comes within 12 to 48 hours. The album could not show such a photo.

That is fine for a copy that you hope never to need:

- **Every file is billed for at least 180 days,** so do not put anything there that will soon change. Turn [encryption](encryption.md) on *before* the first copy, or you pay for both versions.
- **Getting it back is the expensive part.** Most of it is Amazon's fee for the download, not for the archive.
- Tiny files cost more than their size, because each one is billed for 40 KB extra. For photos and videos that hardly matters.

## Disks at home

**Only as a second copy.** The album cannot keep its photos on a disk of the server.

- **How long a disk lasts:** of the 369,682 disks that Backblaze runs in its data centres, about 1.3% a year fail (third quarter of 2026). A disk at home that is plugged in once a month is a different case, so count on it for about five years and check it every year.
- **Unplug it after copying.** Then neither a power surge nor malware reaches it.
- **Keep it apart.** A second disk at your parents' home or at work survives a fire or a burglary. Exchange the two when you visit.
- **Encrypt it,** because it can be stolen. With the album's encryption on, the photos on it are encrypted already. Otherwise use the disk encryption of macOS or of Windows Pro.
- **A NAS** with two disks keeps running when one fails. That is convenient, but it is still one copy in one place.

## Making the second copy today

This works now, next to the album, with [rclone](https://rclone.org/). It runs on macOS, Windows and Linux.

1. Run `rclone config` once and add Google Drive as `gdrive`. Choose the scope `drive.readonly`, so that rclone cannot change or delete anything, and log in with the Google account that holds the album.
2. Plug in the disk and copy. This is for a disk named `OMOHIDE` on a Mac:

   ```bash
   rclone copy "gdrive:おもひでぽろぽろ" "/Volumes/OMOHIDE/おもひでぽろぽろ" --drive-skip-shortcuts --progress
   ```

3. Check that everything arrived. This compares checksums:

   ```bash
   rclone check "gdrive:おもひでぽろぽろ" "/Volumes/OMOHIDE/おもひでぽろぽろ" --drive-skip-shortcuts --one-way
   ```

- **Use `copy`, never `sync`.** `sync` also deletes from the disk what was deleted in Drive, and then a mistake reaches your copy too.
- `--drive-skip-shortcuts` leaves out the shortcuts that the album makes for photos of several people. The photo itself is copied once.
- The folder also holds `アプリ用データ`, with the nightly copies of the album's records and, with encryption on, the file `album-keys.age`. Copy it too: without that file, your key opens nothing.
- If the album's folder is inside another folder in Drive, write the whole path.

**For the archive** the same command works with a bucket in S3 that is set up in rclone, here as `archive`:

```bash
rclone copy "gdrive:おもひでぽろぽろ" archive:your-bucket --drive-skip-shortcuts --s3-storage-class DEEP_ARCHIVE --progress
```

Amazon can read these files unless the album's [encryption](encryption.md) is on.

**Once a year:** copy, run the check, and open one photo and one video from each copy. A copy that nobody has ever opened is only a hope.

## The key

With encryption on, a copy without the key is worthless, and a lost key loses **all** copies at once.

- Keep `omohide-key.txt` in your password manager, and once more on paper in a sealed envelope.
- Do not keep the envelope with the disk. Whoever finds both can open everything.
- Tell one other adult in the family where it is.
- After [changing the key](../README.md#changing-the-key), copy again, so that the new `album-keys.age` is in every copy. An older copy opens only with the key of its time.
- [Opening the files without the album](../README.md#without-the-album) says how to use it when neither the server nor Google is there. Try it once with one photo.

## Ideas for later

None of this exists in the album yet.

- **A second copy made by the album itself:** every night, whatever is new goes to a bucket at another company, and 通知 says when the last copy was made.
- **Older originals in cheaper storage:** the previews stay at hand, and the original of a ten-year-old video comes from an archive when somebody asks for it. This is what would help beyond 5 TB.
- **Moving an album from Google Drive to S3,** with its dates, people and comments.
- **The daily copy of the records, and encryption, for S3 too.**
- **A regular check that every photo is still there,** in Drive and in the copy.

## Sources

| What | Read | Where |
|---|---|---|
| Google, 400 GB, 5 TB and 20 TB | 30 December 2026 | [Google AI plans, Japan](https://one.google.com/intl/ja_jp/about/google-ai-plans/) |
| Google, 2 TB (and 100 GB for ¥290) | page of 22 November 2026 | [Google One in the App Store, Japan](https://apps.apple.com/jp/app/google-one/id1451784328) |
| Google, what counts and what happens when it is full | 28 December 2026 | [How your Google storage works](https://support.google.com/drive/answer/9312312) |
| Google, unused accounts | 6 December 2026 | [Inactive Google Account Policy](https://support.google.com/accounts/answer/12418290) |
| Amazon S3 and its archives, Tokyo | lists of 10 to 16 December 2026 | [Amazon S3 pricing](https://aws.amazon.com/s3/pricing/), figures from Amazon's public price lists |
| Amazon, times to restore | 27 December 2026 | [Archive retrieval options](https://docs.aws.amazon.com/AmazonS3/latest/userguide/restoring-objects-retrieval-options.html) |
| Amazon, closed accounts | 29 December 2026 | [Close an AWS account](https://docs.aws.amazon.com/accounts/latest/reference/manage-acct-closing.html) |
| Cloudflare R2 | 29 December 2026 | [R2 pricing](https://developers.cloudflare.com/r2/pricing/), [durability](https://developers.cloudflare.com/r2/reference/durability/) |
| Backblaze B2 | 29 December 2026 | [B2 pricing](https://www.backblaze.com/cloud-storage/pricing), [data regions](https://www.backblaze.com/docs/cloud-storage-data-regions) |
| Wasabi | 30 December 2026 | [Wasabi pricing](https://wasabi.com/pricing), [questions about it](https://wasabi.com/pricing/faq) |
| Sakura's object storage | 29 December 2026 | [Prices, in Japanese](https://cloud.sakura.ad.jp/products/object-storage/) |
| Disks, lowest price for 4 TB and 8 TB | 29 December 2026 | [価格.com](https://kakaku.com/pc/external-hdd/ranking_0538/) |
| How often disks fail | third quarter of 2026 | [Backblaze Drive Stats](https://www.backblaze.com/blog/backblaze-drive-stats-for-q3-2026/) |
| Exchange rate | 29 December 2026, 17:00 | [Bank of Japan](https://www.boj.or.jp/statistics/market/forex/fxdaily/fxlist/index.htm) |

The month prices are what storing costs. Requests, which are fractions of a yen per photo, are left out. Existing Cloudflare customers pay a little less until 15 March 2027.
