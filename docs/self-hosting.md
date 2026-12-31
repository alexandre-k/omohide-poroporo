**English** · [日本語](self-hosting.ja.md)

# Running the album on your own server

This guide takes you from nothing to an album that your family can open on their phones. Docker or Podman on one computer is the simplest way. Kubernetes and some hosting platforms work too.

1. [What it needs](#what-it-needs)
2. [Prepare the settings](#prepare-the-settings)
3. Run it with [Docker](#docker), [Podman](#podman), [Kubernetes](#kubernetes) or on [a hosting platform](#hosting-platforms)
4. [Become the owner](#become-the-owner)
5. Keep it running: [updates](#updates), [backup and restore](#backup-and-restore), [when it does not start](#when-it-does-not-start), [metrics](#metrics-for-prometheus)

The Docker and Podman steps were tried on 30 December 2026, with invented keys. [What was tried, and what was not](#what-was-tried) has the details.

## What it needs

| | |
|---|---|
| **One container** | It holds the server and the web app, listens on port 8080 and needs little: 256 MB of memory is the limit in the Kubernetes files. |
| **A disk that lasts** | The database is one SQLite file in `/data`. It has to be a real disk of that computer. SQLite [does not work on a network drive](https://www.sqlite.org/wal.html) (NFS, SMB, Amazon EFS, Azure Files) the way the album uses it. |
| **Exactly one copy running** | Never two at once on the same data. It also has to stay on: the nightly backup and the messages to the family come from the running server. |
| **An address with HTTPS** | Phones have to reach it, and logins and notifications need HTTPS. |
| **Outgoing HTTPS** | To LINE, Google or S3, and the [push services](../README.md#the-albums-own-notifications). |

The photos are not on this disk. They go to Google Drive or S3, and [Where to keep the photos](storage.md) helps you choose. With Google Drive, each photo and video that somebody looks at passes through your server, so on a host that charges for outgoing traffic, videos count. With encryption, you can let the family's devices [load videos and full-size photos straight from Google Drive](direct-viewing.md) instead. With S3 they go straight to the phone.

**Computers with an ARM processor** (Raspberry Pi, Oracle's and Amazon's ARM servers): the published image is for x86-64 only, so [build it yourself](#building-the-image-yourself).

## Prepare the settings

All ways below use the same settings. Docker and Podman read them from a file, which starts as a copy of [`deploy/compose/.env.example`](../deploy/compose/.env.example). Get the files first:

```bash
git clone https://github.com/alexandre-k/omohide-poroporo.git
cd omohide-poroporo/deploy/compose
cp .env.example .env && chmod 600 .env
```

Write the values without quotation marks. Never commit the filled-in file, and keep a copy in a password manager: no backup contains it.

### The address

`FRONTEND_ORIGIN` is exactly what people open, for example `https://album.example.com`, without a slash at the end. It is the only address to set. LINE sends people back to it, and Google Drive takes photos only from a page with exactly this address.

### The family

- `SESSION_SECRET` is any long random text. `openssl rand -hex 32` makes one.
- `FAMILY_INVITE_CODE` is what relatives type once to join. Pick your own.
- `FAMILY_NAME` is the album's name.
- `SHARE_LINK_MAX_DAYS` is how many days a [share link](../README.md#share-links) works at most, before the server deletes it. Leave it at 1, or allow up to 365. The album reads it when it starts.

### LINE

1. In the [LINE Developers Console](https://developers.line.biz/console/), make a provider and in it a **LINE Login** channel of the type **Web app**.
2. On its **LINE Login** tab, enter the callback URL: your address, then `/api/auth/line/callback`. For example:

   ```text
   https://album.example.com/api/auth/line/callback
   ```

3. Set the channel to **Published**. Until then only its admins and testers can log in. This cannot be undone.
4. Put the channel ID and the channel secret in as `LINE_CHANNEL_ID` and `LINE_CHANNEL_SECRET`.

For LINE messages about new photos (optional), make a Messaging API channel **under the same provider** and put its channel access token in as `LINE_MESSAGING_CHANNEL_ACCESS_TOKEN`. LINE never has to reach your server by itself, so there is no webhook to set.

### Google Drive

1. In the [Google Cloud console](https://console.cloud.google.com/), make a project and turn on the **Google Drive API**.
2. Set up the consent screen and publish the app, so that it is **In production**. While it is in *Testing*, Google [ends the access after seven days](https://support.google.com/cloud/answer/15549945).
3. Make an OAuth client of the type **Desktop app**. Put its ID and secret in as `GDRIVE_CLIENT_ID` and `GDRIVE_CLIENT_SECRET`.
4. Let the album make the token. In `deploy/compose`:

   ```bash
   docker compose run --rm album omohide-server gdrive-auth
   ```

   With Podman:

   ```bash
   podman run --rm -it --env-file .env ghcr.io/alexandre-k/omohide-poroporo:latest omohide-server gdrive-auth
   ```

5. Open the address that it prints, with the Google account that is to hold the photos, and allow it. The browser then lands on a page that does not work, which is fine. Copy the part of its address between `code=` and `&`, and paste it into the terminal.
6. Put what comes back in as `GDRIVE_REFRESH_TOKEN`.

If you want Google to be unable to look into the photos, [make a key](../README.md#making-the-key) now and put it in as `DRIVE_ENCRYPTION_KEY`.

### S3 instead of Google Drive

Set `STORAGE_BACKEND=s3` and the `S3_…` and `AWS_…` values. Leave the bucket private. Phones talk to it directly, so its CORS setting has to allow your address:

```json
[
  {
    "AllowedOrigins": ["https://album.example.com"],
    "AllowedMethods": ["GET", "HEAD", "PUT"],
    "AllowedHeaders": ["*"],
    "MaxAgeSeconds": 3600
  }
]
```

With S3 the album does not back up its database. [Do that yourself](#backup-and-restore).

## HTTPS

Choose one way. `COMPOSE_PROFILES` in `.env` switches it on for Docker.

| | When it fits | Setting |
|---|---|---|
| **Caddy** | A rented server, or a home connection where you can open ports 80 and 443. It gets a certificate by itself. Point your domain at the server first. | `COMPOSE_PROFILES=https` |
| **Cloudflare Tunnel** | A computer at home. No port has to be opened. Your domain has to be at Cloudflare. | `COMPOSE_PROFILES=tunnel` |
| **Your own** | A reverse proxy such as nginx or Traefik is there already. Send your domain to `http://127.0.0.1:8080`. | `COMPOSE_PROFILES=` |

**At home in Japan,** ports 80 and 443 often cannot be opened: with v6プラス and other MAP-E or DS-Lite connections, several homes share one IPv4 address. Use the tunnel there.

**For the tunnel,** open [Networking → Tunnels](https://developers.cloudflare.com/tunnel/get-started/) in Cloudflare's dashboard and create one. Copy only the token out of the install command that it shows, and put it in as `TUNNEL_TOKEN`. Then add a route of the type **Published application** with your address and the service URL `http://album:8080`.

**With your own nginx,** set `client_max_body_size 0;` and `proxy_request_buffering off;`. Otherwise nginx refuses files over 1 MB when a phone cannot reach Google directly and sends them through your server.

## Docker

You need Docker with Compose (`docker compose version` shows it). In `deploy/compose`, with `.env` filled in:

```bash
docker compose up -d
docker compose ps
```

After about half a minute the album is `healthy`. Then open your address: the login page appears. It starts again by itself after a reboot, as long as Docker does.

```bash
docker compose logs -f album      # what it does
docker compose down               # stop it; the database stays
```

`docker compose down -v` deletes the database as well.

## Podman

It runs without root. There are two ways, and the first is made for a server that stays on.

### As a service (systemd)

This needs Podman 4.4 or newer. The settings are the same file, in another place:

```bash
mkdir -p ~/.config/omohide ~/.config/containers/systemd
cp .env ~/.config/omohide/album.env && chmod 600 ~/.config/omohide/album.env
cp ../podman/*.container ~/.config/containers/systemd/
```

For HTTPS, put your address into `~/.config/containers/systemd/omohide-https.container`, and let your user open ports 80 and 443:

```bash
echo 'net.ipv4.ip_unprivileged_port_start=80' | sudo tee /etc/sysctl.d/90-omohide.conf
sudo sysctl --system
```

If something else brings HTTPS, delete `omohide-https.container` and skip that. Then start it:

```bash
systemctl --user daemon-reload
systemctl --user start omohide omohide-https
loginctl enable-linger            # keeps it running when you log out, and after a reboot
```

`systemctl --user status omohide` shows how it is, `podman logs -f omohide` what it does.

### With Compose

The Compose file works as it is, with [podman-compose](https://github.com/containers/podman-compose). For ports 80 and 443 it needs the `sysctl` lines above as well.

```bash
podman-compose up -d
```

Version 1.0.6, which comes with Ubuntu 24.04, does not know `COMPOSE_PROFILES` and starts everything. Name what you want instead:

```bash
podman-compose up -d album https  # or: album tunnel, or: album
```

## Kubernetes

[`deploy/kubernetes`](../deploy/kubernetes) is for any cluster. [`deploy/k3s`](../deploy/k3s) is the same plus what fits a k3s with its own Traefik and with cert-manager.

1. In `deploy/kubernetes`, put your address into `configmap.yaml` and `ingress.yaml`.
2. Copy `secret.example.yaml` to `secret.yaml` and fill it in. Git ignores that copy.
3. In `ingress.yaml`, set what your cluster uses for `ingressClassName` and for the certificate. With `deploy/k3s` you can skip this.
4. Apply it:

   ```bash
   kubectl apply -f deploy/kubernetes/namespace.yaml -f deploy/kubernetes/secret.yaml
   kubectl apply -k deploy/kubernetes      # or: deploy/k3s
   kubectl -n omohide get pods
   ```

- **The disk** has to be block storage, which is the default on most clusters (Amazon EBS, Google Persistent Disk, Azure Disk, k3s's local path). Do not choose EFS, Azure Files or NFS as the `storageClassName`.
- **`replicas: 1` and `Recreate`** have to stay. An update therefore takes the album away for a few seconds.
- **Without an ingress,** a Cloudflare Tunnel or a Gateway can point at the service `omohide-api`, port 80. Take `ingress.yaml` out of `kustomization.yaml` then.

## Hosting platforms

What decides is the disk. Many platforms start a fresh container for every update and throw the old files away. The album would forget everything each time.

Read on 30 December 2026. None of these were tried, because that takes an account.

| | Fits? | Why |
|---|---|---|
| **A rented Linux server** (さくらのVPS, ConoHa VPS, XServer VPS, Amazon Lightsail or EC2, Google Compute Engine, Azure VM, Oracle Cloud, Hetzner) | **Yes, best** | An ordinary computer with a disk. Follow [Docker](#docker) or [Podman](#podman). |
| **Fly.io** | **Yes** | Has volumes, and a region in Tokyo. [Steps](#flyio) |
| **Railway** | **Yes** | Has volumes: 5 GB on the Hobby plan, which is plenty. [Steps](#railway) |
| **Render** | **Yes, on a paid service** | [Disks](https://render.com/docs/disks) are only for paid services. [Steps](#render) |
| **A managed Kubernetes** (EKS, GKE, AKS) | **Yes** | Works like any [cluster](#kubernetes), but it is a lot of machinery for one family. |
| **Google Cloud Run** | No | Only [network storage](https://docs.cloud.google.com/run/docs/configuring/services/cloud-storage-volume-mounts) lasts, and Cloud Storage there has no file locks. |
| **Azure Container Apps** | No | [Only Azure Files lasts](https://learn.microsoft.com/azure/container-apps/storage-mounts), and that is a network drive. |
| **Amazon ECS and Fargate** | No | The disk of a service's task is [deleted with the task](https://docs.aws.amazon.com/AmazonECS/latest/developerguide/ebs-volumes.html). What stays is EFS, a network drive. |
| **AWS App Runner** | No | [Takes no new customers](https://aws.amazon.com/apprunner/) since 30 April 2026. |
| **さくらのAppRun 共用型** | No | [No lasting storage](https://manual.sakura.ad.jp/cloud/apprun/faq.html). |
| **DigitalOcean App Platform** | No | [No volumes](https://docs.digitalocean.com/products/app-platform/how-to/store-data/). DigitalOcean's Droplets are rented servers and fit. |
| **Heroku** | No | [The files are cleared](https://devcenter.heroku.com/articles/sqlite3) at least once a day. |
| **Vercel, Netlify, Cloudflare Workers and Containers** | No | They have no disk that lasts. |

On all three platforms below, run `gdrive-auth` on your own computer [as above](#google-drive), and enter the platform's address as `FRONTEND_ORIGIN` and in LINE's callback URL. HTTPS comes with them.

### Fly.io

Change the name in [`deploy/fly/fly.toml`](../deploy/fly/fly.toml), in both places. From `deploy/fly`, with your settings in `../compose/.env`:

```bash
fly apps create your-album-name
grep -E '^[A-Z0-9_]+=.' ../compose/.env | grep -vE '^(FRONTEND_ORIGIN|COMPOSE_PROFILES|TUNNEL_TOKEN)=' | fly secrets import --stage
fly deploy --ha=false
```

`--ha=false` matters: without it Fly.io starts a second machine. Fly.io keeps a volume on one physical machine and copies it once a day, so take its warning about single volumes seriously and check that the album's own [backup](#backup-and-restore) works.

### Railway

1. Make a new project from the Docker image `ghcr.io/alexandre-k/omohide-poroporo:latest`.
2. Attach a volume to the service, with the mount path `/data`.
3. Add your settings as variables, and one more: `RAILWAY_RUN_UID=0`. Railway [gives the volume to root](https://docs.railway.com/volumes/reference), and the album's own user could not write to it.
4. Under Networking, generate a domain with the port 8080.
5. Leave it at one replica, and leave app sleeping off.

### Render

1. Make a new web service from the public repository `https://github.com/alexandre-k/omohide-poroporo`, with **Docker** as the language.
2. Set the Dockerfile path to `deploy/root-disk/Dockerfile`. It starts from the published image, hands the disk to the album's user and then runs as that user. By all accounts Render gives its disks to root, though its documentation does not say so.
3. Choose a paid instance and add a disk of 1 GB with the mount path `/data`.
4. Add your settings as environment variables, and `PORT=8080`. The health check path is `/healthz`.

The same Dockerfile helps on any other host where the log says `unable to open database file`.

## Become the owner

Open your address, log in with LINE and type the invite code. **Whoever does this first becomes the owner**, so do it before you give the code to anyone. Then add the family under アルバム → 家族を編集. [Your family](../README.md#your-family) explains the rest.

Upload one photo, open it on a phone, and look in Google Drive for the folder おもひでぽろぽろ. The first copy of the database appears there about a minute after the start.

## Updates

Make a [copy](#a-copy-of-everything) first. A new version changes the database when it starts, and an older version then refuses to open it.

| | |
|---|---|
| **Docker** | `git pull`, then `docker compose pull && docker compose up -d` |
| **Podman as a service** | `podman auto-update` |
| **podman-compose** | `git pull` and `podman pull ghcr.io/alexandre-k/omohide-poroporo:latest`, then `podman-compose down` and `up` as before. The database stays. |
| **Kubernetes** | `kubectl -n omohide rollout restart deploy/omohide-api` |
| **Fly.io, Railway, Render** | Deploy again |

`latest` is always the newest version. To stay on one, use its tag instead, which is the first twelve characters of the commit, for example `ghcr.io/alexandre-k/omohide-poroporo:b012aeea8228`. In `.env` that is `ALBUM_IMAGE`.

Open phones load the new version by themselves.

## Backup and restore

The photos are in Drive or S3. Who is in them, captions, comments and albums are only in the database.

- **With Google Drive,** the album stores a checked copy there every night. You have to do nothing, but [look now and then](../README.md#database-backup) that it is there.
- **With S3,** there is no such copy. Make one yourself, for example every night with cron.
- **The settings** are in neither. Keep `.env` in your password manager, above all `DRIVE_ENCRYPTION_KEY`.

### A copy of everything

The album is away for a few seconds. The file holds names and logins, so keep it private.

```bash
# Docker, in deploy/compose
docker compose stop album
docker compose run --rm --no-deps -T album tar -C /data -czf - . > album-data.tar.gz
docker compose start album
```

```bash
# Podman as a service
systemctl --user stop omohide
podman run --rm -v omohide-data:/data ghcr.io/alexandre-k/omohide-poroporo:latest tar -C /data -czf - . > album-data.tar.gz
systemctl --user start omohide
```

With podman-compose the volume is called `omohide_data`.

### Putting a copy back

This takes a nightly copy from Google Drive, here `omohide-2026-12-29.db`. One that ends in `.age` has to be [opened with your key](../README.md#without-the-album) first.

```bash
# Docker, in deploy/compose
docker compose stop album
# Sets the current database aside. All three files have to go
docker compose run --rm --no-deps -T album sh -c 'mkdir /data/before-restore && mv /data/omohide.db* /data/before-restore/'
docker compose run --rm --no-deps -T album sh -c 'cat > /data/omohide.db' < omohide-2026-12-29.db
docker compose start album
```

For a [copy of everything](#a-copy-of-everything), the third command is this one:

```bash
docker compose run --rm --no-deps -T album tar -C /data -xzf - < album-data.tar.gz
```

With Podman, the two commands in the middle begin with `podman run --rm -i -v omohide-data:/data ghcr.io/alexandre-k/omohide-poroporo:latest` in place of `docker compose run --rm --no-deps -T album`. On Kubernetes, scale the deployment to 0, mount the claim `omohide-sqlite-pvc` in a temporary pod and do the same there.

After a nightly copy everybody logs in with LINE once more. [Restoring](../README.md#restoring) says what happens to photos from after the copy.

**Moving to another server** is the same: copy the settings, put the database in, start. If the address changes, change `FRONTEND_ORIGIN` and LINE's callback URL too, and have relatives save the album to their home screens again. Turn the old server off first, so that there are never two.

## When it does not start

Look at the log first: `docker compose logs album`, `podman logs omohide` or `kubectl -n omohide logs deploy/omohide-api`.

| What you see | What it is |
|---|---|
| `… is required` | That setting is missing or empty. |
| `FAMILY_INVITE_CODE is the example from the public repository` | Pick your own code. |
| `unable to open database file` | User 10001 may not write to `/data`. With a folder of your own instead of a volume: `sudo chown 10001:10001 folder`. With Podman without root: `podman unshare chown 10001:10001 folder`. On a platform: [`deploy/root-disk`](../deploy/root-disk/Dockerfile). |
| `exec format error` | The computer has an ARM processor. [Build the image](#building-the-image-yourself). |
| `DRIVE_ENCRYPTION_KEY cannot be used` | The key is incomplete. It begins with `AGE-SECRET-KEY-1`. |
| `GDRIVE_VIEWER_KEY cannot be used` | It is not the whole key file of the [view-only account](direct-viewing.md#setting-it-up). |
| `address already in use` | Something else uses the port. For 8080, set `ALBUM_PORT` in `.env`. For 80 and 443, another web server is running: use that one for HTTPS. |

It runs, but something is wrong:

| What you see | What it is |
|---|---|
| The address does not open | Test on the server: `curl http://127.0.0.1:8080/healthz` prints `{"ok":true}` when the album is fine. Then it is the domain, the ports or the tunnel: look at `docker compose logs https` or `tunnel`. |
| LINE says that the callback URL is wrong | The one in LINE's console has to be your address plus `/api/auth/line/callback`, letter for letter. |
| Only you can log in | The LINE channel is still in *Developing*. |
| After the login, the login page comes back | The album was opened under another address than `FRONTEND_ORIGIN`, or without HTTPS. |
| `Google token` in the log | Google does not accept the token. [Make a new one](#google-drive). If it happens every week, the app is still in *Testing*. |
| Photos do not go up | With S3, the bucket's CORS setting. With Google Drive, `FRONTEND_ORIGIN` is not exactly the address that people open. |

Later on, the album [tells its owners itself](../README.md#when-something-breaks) when Google Drive, the backup or the disk is in trouble. It cannot tell anyone when the server is off, so let an uptime monitor open `/healthz`.

## Metrics for Prometheus

If you run [Prometheus](https://prometheus.io/), the album can tell it how it is doing. This is off until you set it:

```env
METRICS_ADDR=0.0.0.0:9090
```

The metrics are then at `/metrics` on that port, and only there. The album's own address never shows them. **They need no login, so never make this port reachable from outside:** publish it nowhere, or only on `127.0.0.1`, and send neither your reverse proxy nor your tunnel to it. No names, captions, places or ids are in them, but they show how much the album is used.

| Where Prometheus runs | What it reads |
|---|---|
| In the same Compose network | `album:9090`. There is no port to publish. |
| On the same computer | Add `- "127.0.0.1:9091:9090"` under `ports:` in `compose.yaml`, or `PublishPort=127.0.0.1:9091:9090` in `omohide.container`. Then `127.0.0.1:9091`. |
| In your Kubernetes cluster | Port 9090 of the pod. Give it a port in the service, leave it out of the ingress, and let only Prometheus reach it with a network policy. |

```yaml
# prometheus.yml
scrape_configs:
  - job_name: omohide-poroporo
    static_configs:
      - targets: ["album:9090"]
```

What to look at, all beginning with `omohide_`:

| | |
|---|---|
| **Does it work?** | `http_requests_total`, `http_request_duration_seconds`, `calls_total` and `call_duration_seconds` (Google, LINE, notifications), `uploads_total`, `logins_total`, `wrong_codes_total` |
| **Does it need you?** | `problem` is 1 for what the album also [tells its owners](../README.md#when-something-breaks). `backup_newest_timestamp_seconds`, `encryption_files`, `encryption_check_faults` |
| **Is it filling up?** | `drive_bytes`, `disk_bytes`, `database_bytes`, `posts`, `posts_bytes`, `line_messages`, `media_bytes_total` |

A figure that is not known yet is left out rather than zero. The author's Grafana dashboard is `omohide-poroporo.json` among [the dashboards of their own server](https://github.com/alexandre-k/homelab-gitops/tree/main/apps/monitoring/dashboards). It expects the job name above, and its last row needs a Kubernetes cluster.

## Building the image yourself

The published image can be downloaded without an account. Build your own for an ARM processor or when you changed the code:

```bash
docker build -t omohide-poroporo https://github.com/alexandre-k/omohide-poroporo.git
```

With Podman, write `podman build` instead. It compiles the server, which takes a few minutes on a fast computer and much longer on a small one. Then set `ALBUM_IMAGE=omohide-poroporo` in `.env`, or `localhost/omohide-poroporo` with Podman. Without Compose, change `Image=` in `omohide.container`. For an update, build again instead of pulling.

In a fork, the workflow [`deploy.yml`](../.github/workflows/deploy.yml) builds the image too. Its last step updates the author's own server and fails without its token, which does no harm.

## What was tried

On 30 December 2026, on Ubuntu 24.04 (x86-64), with invented keys and an image built from this repository:

- **Tried:** the Compose file with Docker 29 and Compose 5, and without root with Podman 4.9 and podman-compose 1.0.6 and 1.6.0. That covers the start, HTTPS through Caddy with a certificate of its own making, the way to LINE's login page, stopping, the copy and putting a nightly copy back. `deploy/root-disk` on a disk that belongs to root.
- **Partly:** the systemd files for Podman. Their commands ran, but not under systemd. A k3s cluster accepted both Kubernetes folders, also under its strictest rules for pods, but the pod could not start on the test machine.
- **Not tried:** a real login with LINE, a real Google account or bucket, a certificate from Let's Encrypt, Cloudflare Tunnel, an ARM processor, and all the hosting platforms.
