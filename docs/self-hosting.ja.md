[English](self-hosting.md) · **日本語**

# 自分のサーバーでアルバムを動かす

何もないところから、家族がスマホで開けるアルバムができるまでの手引きです。いちばん簡単なのは、1台のコンピューターでDockerかPodmanを使う方法です。Kubernetesや、一部のホスティングサービスでも動きます。

1. [必要なもの](#必要なもの)
2. [設定を用意する](#設定を用意する)
3. 動かす：[Docker](#docker)、[Podman](#podman)、[Kubernetes](#kubernetes)、[ホスティングサービス](#ホスティングサービス)のどれか
4. [最初にオーナーになる](#最初にオーナーになる)
5. 動かし続ける：[更新](#更新)、[バックアップと復元](#バックアップと復元)、[動かないとき](#動かないとき)、[Prometheusで様子を見る](#prometheusで様子を見る)

DockerとPodmanの手順は、2026年12月30日に、架空の鍵を使って実際に試しました。詳しくは「[試したこと、試していないこと](#試したこと試していないこと)」をご覧ください。

## 必要なもの

| | |
|---|---|
| **コンテナ1つ** | サーバーと画面の両方が入っています。ポートは8080です。軽いので、Kubernetes用のファイルではメモリの上限を256MBにしています。 |
| **消えないディスク** | データベースは、`/data`にあるSQLiteのファイルです。そのコンピューター自身のディスクに置いてください。このアルバムでの使い方では、SQLiteは[ネットワークドライブでは動きません](https://www.sqlite.org/wal.html)（NFS、SMB、Amazon EFS、Azure Filesなど）。 |
| **動かすのは1つだけ** | 同じデータで2つ同時に動かさないでください。また、止めずに動かしておきます。毎晩のバックアップも家族へのお知らせも、動いているサーバーが行うからです。 |
| **HTTPSのアドレス** | スマホから開ける必要があります。ログインとお知らせにはHTTPSが必要です。 |
| **外向きのHTTPS通信** | LINE、GoogleまたはS3、[お知らせの配信サービス](../README.ja.md#notifications)へつながる必要があります。 |

写真と動画は、このディスクには入りません。GoogleドライブかS3に保存します。どこがよいかは「[写真と動画を長く残すための保存先](storage.ja.md)」で比べています。Googleドライブの場合、誰かが見る写真や動画は、毎回サーバーを通ります。外向きの通信量に料金がかかるサービスでは、動画の分も数えられます。暗号化を使っていれば、動画と元の画質の写真を[家族の端末がGoogleドライブから直接読み込む](direct-viewing.md)ようにもできます。S3の場合は、スマホへ直接届きます。

**ARMのコンピューター**（Raspberry Pi、OracleやAmazonのARMサーバーなど）：公開しているイメージはx86-64用だけなので、[自分でビルド](#イメージを自分でビルドする)してください。

## 設定を用意する

どの方法でも、設定の項目は同じです。DockerとPodmanは設定をファイルから読みます。[`deploy/compose/.env.example`](../deploy/compose/.env.example)をコピーして使います。まずファイルを取ってきます。

```bash
git clone https://github.com/alexandre-k/omohide-poroporo.git
cd omohide-poroporo/deploy/compose
cp .env.example .env && chmod 600 .env
```

値は引用符で囲まずに書きます。書き込んだファイルは、けっしてコミットしないでください。どのバックアップにも入らないので、控えをパスワード管理アプリに保存しておきます。

### アドレス

`FRONTEND_ORIGIN`には、みんなが開くアドレスをそのまま書きます。たとえば`https://album.example.com`です。最後に`/`は付けません。アドレスの設定はこれだけです。LINEはログインのあとにこのアドレスへ戻り、Googleドライブはこのアドレスのページからの写真だけを受け取ります。

### 家族

- `SESSION_SECRET`：長くてでたらめな文字列です。`openssl rand -hex 32`で作れます。
- `FAMILY_INVITE_CODE`：家族が参加するときに一度だけ入力する招待コードです。自分で決めてください。
- `FAMILY_NAME`：アルバムの名前です。
- `SHARE_LINK_MAX_DAYS`：[共有リンク](../README.ja.md#share-links)が使える日数の上限です。過ぎると、サーバーがリンクを削除します。初めは1日で、365日まで延ばせます。アルバムを起動するときに読み込みます。

### LINE

1. [LINE Developersコンソール](https://developers.line.biz/console/)でプロバイダーを作り、その中に**LINEログイン**のチャネルを作ります。アプリタイプは**ウェブアプリ**です。
2. **LINEログイン設定**タブで、コールバックURLを入力します。アルバムのアドレスのあとに`/api/auth/line/callback`を付けたものです。

   ```text
   https://album.example.com/api/auth/line/callback
   ```

3. チャネルを**公開済み**にします。それまでは、管理者とテスターしかログインできません。一度公開すると、開発中には戻せません。
4. チャネルIDとチャネルシークレットを、`LINE_CHANNEL_ID`と`LINE_CHANNEL_SECRET`に書きます。

新しい写真のお知らせをLINEでも送りたいとき（任意）は、**同じプロバイダーの中に**Messaging APIのチャネルを作り、チャネルアクセストークンを`LINE_MESSAGING_CHANNEL_ACCESS_TOKEN`に書きます。LINEのほうからサーバーへ接続することはないので、Webhookの設定はいりません。

### Googleドライブ

1. [Google Cloudコンソール](https://console.cloud.google.com/)でプロジェクトを作り、**Google Drive API**を有効にします。
2. 同意画面を設定し、アプリを公開して**本番環境**にします。「テスト」のままだと、[7日で使えなくなります](https://support.google.com/cloud/answer/15549945)。
3. OAuthクライアントを、種類を**デスクトップアプリ**にして作ります。IDとシークレットを`GDRIVE_CLIENT_ID`と`GDRIVE_CLIENT_SECRET`に書きます。
4. アルバムにトークンを作らせます。`deploy/compose`で実行します。

   ```bash
   docker compose run --rm album omohide-server gdrive-auth
   ```

   Podmanの場合：

   ```bash
   podman run --rm -it --env-file .env ghcr.io/alexandre-k/omohide-poroporo:latest omohide-server gdrive-auth
   ```

5. 表示されたアドレスを開き、写真を保存するGoogleアカウントで許可します。そのあと、ブラウザーには開けないページが出ますが、それで正常です。そのページのアドレスから`code=`と`&`の間をコピーして、ターミナルに貼り付けます。
6. 表示された値を`GDRIVE_REFRESH_TOKEN`に書きます。

Googleから写真の中身が見えないようにしたいときは、ここで[鍵を作り](../README.ja.md#making-the-key)、`DRIVE_ENCRYPTION_KEY`に書きます。

### GoogleドライブのかわりにS3を使う

`STORAGE_BACKEND=s3`にして、`S3_…`と`AWS_…`の値を書きます。バケットは非公開のままにします。スマホがバケットと直接やり取りするので、CORSの設定でアルバムのアドレスを許可してください。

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

S3の場合、アルバムはデータベースをバックアップしません。[自分でバックアップ](#バックアップと復元)してください。

## HTTPS

次のどれかを選びます。Dockerでは、`.env`の`COMPOSE_PROFILES`で切り替えます。

| | 向いている場合 | 設定 |
|---|---|---|
| **Caddy** | レンタルサーバー（VPS）や、80番と443番のポートを開けられる自宅の回線。証明書は自動で取得します。先に、ドメインをサーバーに向けておきます。 | `COMPOSE_PROFILES=https` |
| **Cloudflare Tunnel** | 自宅のコンピューター。ポートを開ける必要がありません。ドメインはCloudflareで管理している必要があります。 | `COMPOSE_PROFILES=tunnel` |
| **すでにあるもの** | nginxやTraefikなどのリバースプロキシがすでに動いている場合。ドメインへのアクセスを`http://127.0.0.1:8080`へ送ります。 | `COMPOSE_PROFILES=` |

**日本の家庭の回線**では、80番と443番のポートを開けられないことがよくあります。v6プラスなどのMAP-EやDS-Liteでは、1つのIPv4アドレスを何軒かで分け合っているからです。その場合はCloudflare Tunnelを使ってください。

**Cloudflare Tunnelの準備**：Cloudflareの管理画面で[Networking → Tunnels](https://developers.cloudflare.com/tunnel/get-started/)を開き、トンネルを作ります。表示されるインストール用のコマンドから、トークンの部分だけをコピーして`TUNNEL_TOKEN`に書きます。次に、**Published application**のルートを追加し、アルバムのアドレスと、サービスのURL`http://album:8080`を入力します。

**自分のnginxを使う場合**は、`client_max_body_size 0;`と`proxy_request_buffering off;`を設定します。スマホがGoogleに直接つながらないときは、ファイルがサーバーを通ります。設定しないと、1MBを超えるものをnginxが断ってしまいます。

## Docker

Composeの入ったDockerが必要です（`docker compose version`で確認できます）。`.env`を書き終えたら、`deploy/compose`で実行します。

```bash
docker compose up -d
docker compose ps
```

30秒ほどで`healthy`になります。アドレスを開くと、ログインのページが出ます。コンピューターを再起動しても、Dockerが起動すればアルバムも自動で動き出します。

```bash
docker compose logs -f album      # ログを見る
docker compose down               # 止める（データベースは残ります）
```

`docker compose down -v`は、データベースも消してしまいます。

## Podman

root権限なしで動きます。方法は2つあり、動かし続けるサーバーには1つめが向いています。

### サービスとして動かす（systemd）

Podman 4.4以降が必要です。設定ファイルの中身は同じで、置き場所だけが違います。

```bash
mkdir -p ~/.config/omohide ~/.config/containers/systemd
cp .env ~/.config/omohide/album.env && chmod 600 ~/.config/omohide/album.env
cp ../podman/*.container ~/.config/containers/systemd/
```

HTTPSも任せる場合は、`~/.config/containers/systemd/omohide-https.container`に自分のアドレスを書き、一般ユーザーが80番と443番のポートを使えるようにします。

```bash
echo 'net.ipv4.ip_unprivileged_port_start=80' | sudo tee /etc/sysctl.d/90-omohide.conf
sudo sysctl --system
```

HTTPSをほかのもので用意する場合は、`omohide-https.container`を消し、上の手順を飛ばしてください。最後に起動します。

```bash
systemctl --user daemon-reload
systemctl --user start omohide omohide-https
loginctl enable-linger            # ログアウトしても、再起動しても動き続けるように
```

状態は`systemctl --user status omohide`、ログは`podman logs -f omohide`で見られます。

### Composeで動かす

[podman-compose](https://github.com/containers/podman-compose)があれば、同じComposeファイルがそのまま使えます。80番と443番のポートを使うには、上の`sysctl`の2行がここでも必要です。

```bash
podman-compose up -d
```

Ubuntu 24.04に入っている1.0.6は`COMPOSE_PROFILES`を知らず、すべてを起動してしまいます。その場合は、使うものを名前で指定します。

```bash
podman-compose up -d album https  # または album tunnel、または album
```

## Kubernetes

[`deploy/kubernetes`](../deploy/kubernetes)は、どのクラスターでも使えます。[`deploy/k3s`](../deploy/k3s)は、それにk3s付属のTraefikとcert-manager用の設定を足したものです。

1. `deploy/kubernetes`の`configmap.yaml`と`ingress.yaml`に、アルバムのアドレスを書きます。
2. `secret.example.yaml`を`secret.yaml`にコピーして、値を書きます。このコピーはGitの対象外です。
3. `ingress.yaml`の`ingressClassName`と証明書の設定を、クラスターに合わせます。`deploy/k3s`を使う場合は不要です。
4. 適用します。

   ```bash
   kubectl apply -f deploy/kubernetes/namespace.yaml -f deploy/kubernetes/secret.yaml
   kubectl apply -k deploy/kubernetes      # または deploy/k3s
   kubectl -n omohide get pods
   ```

- **ディスク**はブロックストレージにします。多くのクラスターでは、それが標準です（Amazon EBS、Google Persistent Disk、Azure Disk、k3sのlocal-pathなど）。`storageClassName`にEFS、Azure Files、NFSは選ばないでください。
- **`replicas: 1`と`Recreate`は**変えないでください。そのため、更新のときは数秒だけアルバムが止まります。
- **Ingressを使わない場合**は、Cloudflare TunnelやGatewayを、サービス`omohide-api`の80番に向けます。そのときは`kustomization.yaml`から`ingress.yaml`を外します。

## ホスティングサービス

決め手はディスクです。更新のたびにコンテナを新しく作り、古いファイルを捨てるサービスがたくさんあります。そこでは、アルバムが毎回すべてを忘れてしまいます。

2026年12月30日に、各社の説明を読んでまとめました。アカウントが必要なので、実際には試していません。

| | 使えるか | 理由 |
|---|---|---|
| **レンタルサーバー（VPSやクラウドの仮想サーバー）**：さくらのVPS、ConoHa VPS、XServer VPS、Amazon LightsailやEC2、Google Compute Engine、Azure VM、Oracle Cloud、Hetznerなど | **使える（いちばんおすすめ）** | ディスクの付いた、ふつうのコンピューターです。[Docker](#docker)か[Podman](#podman)の手順で動きます。 |
| **Fly.io** | **使える** | ボリュームがあり、東京リージョンもあります。[手順](#flyio) |
| **Railway** | **使える** | ボリュームがあります。Hobbyプランでは5GBまでで、十分な大きさです。[手順](#railway) |
| **Render** | **有料のサービスなら使える** | [ディスク](https://render.com/docs/disks)を付けられるのは有料のサービスだけです。[手順](#render) |
| **マネージドKubernetes**（EKS、GKE、AKS） | **使える** | ほかの[クラスター](#kubernetes)と同じです。ただ、家族のアルバム1つには大がかりです。 |
| **Google Cloud Run** | 使えない | 消えずに残るのは[ネットワーク上のストレージ](https://docs.cloud.google.com/run/docs/configuring/services/cloud-storage-volume-mounts)だけで、Cloud Storageにはファイルのロックがありません。 |
| **Azure Container Apps** | 使えない | [残るのはAzure Filesだけ](https://learn.microsoft.com/azure/container-apps/storage-mounts)で、これはネットワークドライブです。 |
| **Amazon ECSとFargate** | 使えない | サービスのタスクに付けたディスクは、[タスクと一緒に消えます](https://docs.aws.amazon.com/AmazonECS/latest/developerguide/ebs-volumes.html)。残るのはEFSで、これはネットワークドライブです。 |
| **AWS App Runner** | 使えない | 2026年4月30日から、[新規の受け付けを終了](https://aws.amazon.com/apprunner/)しています。 |
| **さくらのAppRun 共用型** | 使えない | [永続ストレージがありません](https://manual.sakura.ad.jp/cloud/apprun/faq.html)。 |
| **DigitalOcean App Platform** | 使えない | [ボリュームがありません](https://docs.digitalocean.com/products/app-platform/how-to/store-data/)。同じ会社のDropletは仮想サーバーなので使えます。 |
| **Heroku** | 使えない | 少なくとも1日に1回、[ファイルが消えます](https://devcenter.heroku.com/articles/sqlite3)。 |
| **Vercel、Netlify、Cloudflare WorkersとContainers** | 使えない | 消えずに残るディスクがありません。 |

次の3つでは、`gdrive-auth`は[上の手順](#googleドライブ)のとおり自分のコンピューターで実行します。`FRONTEND_ORIGIN`とLINEのコールバックURLには、そのサービスでのアドレスを書きます。HTTPSはサービス側で用意されます。

### Fly.io

[`deploy/fly/fly.toml`](../deploy/fly/fly.toml)の名前を、2か所とも変えます。設定は`../compose/.env`に書いておき、`deploy/fly`で実行します。

```bash
fly apps create your-album-name
grep -E '^[A-Z0-9_]+=.' ../compose/.env | grep -vE '^(FRONTEND_ORIGIN|COMPOSE_PROFILES|TUNNEL_TOKEN)=' | fly secrets import --stage
fly deploy --ha=false
```

`--ha=false`は必ず付けてください。付けないと、Fly.ioが2台めを起動します。Fly.ioのボリュームは1台の物理サーバーにあり、コピーは1日1回です。ボリュームが1つだけだと警告が出るのはそのためなので、アルバムの[バックアップ](#バックアップと復元)が動いていることを必ず確認してください。

### Railway

1. Dockerイメージ`ghcr.io/alexandre-k/omohide-poroporo:latest`から、新しいプロジェクトを作ります。
2. サービスにボリュームを付け、マウント先を`/data`にします。
3. 設定を変数（Variables）として入力し、`RAILWAY_RUN_UID=0`も加えます。Railwayでは[ボリュームの持ち主がroot](https://docs.railway.com/volumes/reference)なので、これがないとアルバムが書き込めません。
4. Networkingで、ポート8080のドメインを作ります。
5. レプリカは1つのままにし、使われていないときに休止する機能はオフのままにします。

### Render

1. 公開リポジトリ`https://github.com/alexandre-k/omohide-poroporo`から新しいWeb Serviceを作り、言語は**Docker**にします。
2. Dockerfileのパスを`deploy/root-disk/Dockerfile`にします。公開しているイメージをもとに、ディスクをアルバム用のユーザーに渡してから、そのユーザーで動かすものです。Renderのディスクの持ち主はrootだと言われていますが、公式の説明には書かれていません。
3. 有料のインスタンスを選び、1GBのディスクを付けて、マウント先を`/data`にします。
4. 設定を環境変数として入力し、`PORT=8080`も加えます。ヘルスチェックのパスは`/healthz`です。

このDockerfileは、ログに`unable to open database file`と出るほかのサービスでも役に立ちます。

## 最初にオーナーになる

アドレスを開き、LINEでログインして、招待コードを入力します。**最初に入力した人がオーナーになります。** 家族にコードを教える前に、自分で済ませてください。そのあと、「アルバム」→「家族を編集」で家族を追加します。詳しくは「[家族の登録](../README.ja.md#your-family)」をご覧ください。

写真を1枚追加して、スマホで開いてみます。Googleドライブに「おもひでぽろぽろ」というフォルダーができていることも確かめてください。データベースの最初のバックアップは、起動の約1分後にそこに入ります。

## 更新

先に[コピー](#まるごとのコピー)を取ってください。新しいバージョンは起動するときにデータベースを変えるので、そのあと古いバージョンでは開けなくなります。

| | |
|---|---|
| **Docker** | `git pull`のあとに`docker compose pull && docker compose up -d` |
| **Podman（サービス）** | `podman auto-update` |
| **podman-compose** | `git pull`と`podman pull ghcr.io/alexandre-k/omohide-poroporo:latest`のあと、`podman-compose down`、続けて前と同じ`up`。データベースは残ります。 |
| **Kubernetes** | `kubectl -n omohide rollout restart deploy/omohide-api` |
| **Fly.io、Railway、Render** | もう一度デプロイします |

`latest`は、いつも最新のバージョンです。同じバージョンを使い続けたいときは、コミットの先頭12文字のタグを使います。たとえば`ghcr.io/alexandre-k/omohide-poroporo:b012aeea8228`です。`.env`では`ALBUM_IMAGE`に書きます。

開いたままのスマホの画面は、自動で新しくなります。

## バックアップと復元

写真と動画は、GoogleドライブかS3にあります。写っている人、ひとこと、コメント、アルバムの情報は、データベースにしかありません。

- **Googleドライブの場合**は、毎晩、正しく保存できたかを確かめたコピーをアルバムがGoogleドライブに入れます。何もする必要はありませんが、[ときどき見て](../README.ja.md#database-backup)、入っていることを確かめてください。
- **S3の場合**は、このコピーがありません。cronで毎晩行うなど、自分で用意してください。
- **設定**は、どちらにも入っていません。`.env`の控えをパスワード管理アプリに保存してください。`DRIVE_ENCRYPTION_KEY`はとくに大切です。

### まるごとのコピー

アルバムが数秒だけ止まります。できたファイルには名前やログインの情報が入っているので、人に見せないでください。

```bash
# Docker（deploy/composeで）
docker compose stop album
docker compose run --rm --no-deps -T album tar -C /data -czf - . > album-data.tar.gz
docker compose start album
```

```bash
# Podman（サービス）
systemctl --user stop omohide
podman run --rm -v omohide-data:/data ghcr.io/alexandre-k/omohide-poroporo:latest tar -C /data -czf - . > album-data.tar.gz
systemctl --user start omohide
```

podman-composeの場合、ボリュームの名前は`omohide_data`です。

### コピーから元に戻す

Googleドライブにある毎晩のコピーを使う例です。ここでは`omohide-2026-12-29.db`とします。名前が`.age`で終わるものは、先に[自分の鍵で開いて](../README.ja.md#without-the-album)ください。

```bash
# Docker（deploy/composeで）
docker compose stop album
# 今のデータベースをよけておきます。3つのファイルをすべて動かします
docker compose run --rm --no-deps -T album sh -c 'mkdir /data/before-restore && mv /data/omohide.db* /data/before-restore/'
docker compose run --rm --no-deps -T album sh -c 'cat > /data/omohide.db' < omohide-2026-12-29.db
docker compose start album
```

[まるごとのコピー](#まるごとのコピー)から戻すときは、3つめのコマンドを次のものに替えます。

```bash
docker compose run --rm --no-deps -T album tar -C /data -xzf - < album-data.tar.gz
```

Podmanの場合は、間の2つのコマンドの`docker compose run --rm --no-deps -T album`を、`podman run --rm -i -v omohide-data:/data ghcr.io/alexandre-k/omohide-poroporo:latest`に置き換えます。Kubernetesの場合は、Deploymentを0にしてから、一時的なPodに`omohide-sqlite-pvc`をマウントし、同じことをします。

毎晩のコピーから戻したあとは、全員がもう一度LINEでログインします。コピーのあとに追加した写真がどうなるかは、「[復元](../README.ja.md#restoring)」に書いてあります。

**別のサーバーへ引っ越す**ときも同じです。設定を写し、データベースを入れて、起動します。アドレスが変わるなら、`FRONTEND_ORIGIN`とLINEのコールバックURLも変え、家族にはホーム画面への追加をやり直してもらいます。2つ同時に動かないように、先に古いサーバーを止めてください。

## 動かないとき

まずログを見ます。`docker compose logs album`、`podman logs omohide`、`kubectl -n omohide logs deploy/omohide-api`のどれかです。

| 表示 | 原因と直し方 |
|---|---|
| `… is required` | その設定がないか、空です。 |
| `FAMILY_INVITE_CODE is the example from the public repository` | 招待コードを自分で決めたものにします。 |
| `unable to open database file` | ユーザー10001が`/data`に書き込めません。ボリュームではなく自分のフォルダーを使っている場合は`sudo chown 10001:10001 フォルダー`、root権限なしのPodmanでは`podman unshare chown 10001:10001 フォルダー`を実行します。ホスティングサービスでは[`deploy/root-disk`](../deploy/root-disk/Dockerfile)を使います。 |
| `exec format error` | ARMのコンピューターです。[イメージを自分でビルド](#イメージを自分でビルドする)します。 |
| `DRIVE_ENCRYPTION_KEY cannot be used` | 鍵が途中で切れています。`AGE-SECRET-KEY-1`で始まる1行です。 |
| `GDRIVE_VIEWER_KEY cannot be used` | [閲覧専用アカウント](direct-viewing.md#setting-it-up)の鍵のファイルが、途中で切れています。 |
| `address already in use` | ほかのものがそのポートを使っています。8080番なら、`.env`の`ALBUM_PORT`を変えます。80番や443番なら、別のWebサーバーが動いているので、HTTPSはそちらに任せます。 |

動いてはいるのに、うまくいかないとき：

| 症状 | 原因と直し方 |
|---|---|
| アドレスが開けない | サーバーで`curl http://127.0.0.1:8080/healthz`を実行します。`{"ok":true}`と出れば、アルバムは正常です。ドメイン、ポート、トンネルのどれかに原因があるので、`docker compose logs https`か`tunnel`を見ます。 |
| LINEに、コールバックURLが正しくないと言われる | LINE Developersコンソールに登録したURLが、アルバムのアドレスに`/api/auth/line/callback`を付けたものと、1文字も違わないようにします。 |
| 自分しかログインできない | LINEのチャネルが「開発中」のままです。 |
| ログインしても、ログインのページに戻る | `FRONTEND_ORIGIN`と違うアドレスで開いているか、HTTPSではありません。 |
| ログに`Google token`と出る | Googleがトークンを受け付けていません。[作り直します](#googleドライブ)。毎週起きるなら、アプリが「テスト」のままです。 |
| 写真を追加できない | S3なら、バケットのCORSの設定です。Googleドライブなら、`FRONTEND_ORIGIN`が、みんなの開くアドレスと完全には同じでありません。 |

動き出したあとは、Googleドライブ、バックアップ、ディスクに問題があると、[アルバムがオーナーに知らせます](../README.ja.md#when-something-breaks)。ただし、サーバーが止まっているときは知らせられません。外から`/healthz`を見る監視サービスを使うと安心です。

## Prometheusで様子を見る

[Prometheus](https://prometheus.io/)を使っているなら、アルバムの様子を数字で見られます。次の設定をするまでは、オフです。

```env
METRICS_ADDR=0.0.0.0:9090
```

数字は、このポートの`/metrics`だけに出ます。アルバムのアドレスには出ません。**ログインなしで見られるので、このポートには外から届かないようにしてください。** ポートは公開しないか、`127.0.0.1`だけに公開し、リバースプロキシやトンネルの行き先にもしません。名前、コメント、場所、IDは入っていませんが、アルバムがどのくらい使われているかは分かります。

| Prometheusの場所 | 読む先 |
|---|---|
| 同じComposeのネットワーク | `album:9090`。ポートの公開はいりません。 |
| 同じコンピューター | `compose.yaml`の`ports:`に`- "127.0.0.1:9091:9090"`を足すか、`omohide.container`に`PublishPort=127.0.0.1:9091:9090`と書きます。読む先は`127.0.0.1:9091`です。 |
| Kubernetesのクラスター | Podの9090番です。Serviceにポートを足し、Ingressには入れず、NetworkPolicyでPrometheusだけが届くようにします。 |

```yaml
# prometheus.yml
scrape_configs:
  - job_name: omohide-poroporo
    static_configs:
      - targets: ["album:9090"]
```

おもな数字です。名前はどれも`omohide_`で始まります。

| | |
|---|---|
| **動いているか** | `http_requests_total`、`http_request_duration_seconds`、`calls_total`と`call_duration_seconds`（Google、LINE、お知らせ）、`uploads_total`、`logins_total`、`wrong_codes_total` |
| **手当てがいるか** | `problem`は、[オーナーにも知らせる問題](../README.ja.md#when-something-breaks)があるときに1になります。ほかに`backup_newest_timestamp_seconds`、`encryption_files`、`encryption_check_faults` |
| **いっぱいになりそうか** | `drive_bytes`、`disk_bytes`、`database_bytes`、`posts`、`posts_bytes`、`line_messages`、`media_bytes_total` |

まだ分からない数字は、0ではなく、何も出ません。作者のGrafanaのダッシュボードは、[作者のサーバーのダッシュボード](https://github.com/alexandre-k/homelab-gitops/tree/main/apps/monitoring/dashboards)の中の`omohide-poroporo.json`です。上のジョブ名で動き、最後の段だけはKubernetesのクラスターが必要です。

## イメージを自分でビルドする

公開しているイメージは、アカウントなしでダウンロードできます。ARMのコンピューターで使うときや、コードを変えたときは、自分でビルドします。

```bash
docker build -t omohide-poroporo https://github.com/alexandre-k/omohide-poroporo.git
```

Podmanでは`podman build`にします。サーバーをコンパイルするので、速いコンピューターで数分、小さなものではずっと長くかかります。そのあと、`.env`に`ALBUM_IMAGE=omohide-poroporo`と書きます。Podmanでは`localhost/omohide-poroporo`です。Composeを使わない場合は、`omohide.container`の`Image=`を変えます。更新するときは、ダウンロードのかわりにもう一度ビルドします。

フォークしたリポジトリでも、[`deploy.yml`](../.github/workflows/deploy.yml)がイメージを作ります。最後のステップは作者のサーバーを更新するためのもので、トークンがないと失敗しますが、害はありません。

## 試したこと、試していないこと

2026年12月30日に、Ubuntu 24.04（x86-64）で、架空の鍵と、このリポジトリから作ったイメージを使いました。

- **試したこと**：Composeファイルを、Docker 29とCompose 5、root権限なしのPodman 4.9とpodman-compose 1.0.6・1.6.0で動かしました。起動、Caddyが自分で作った証明書でのHTTPS、LINEのログインページへ進むところ、停止、コピー、毎晩のコピーからの復元です。`deploy/root-disk`は、持ち主がrootのディスクで試しました。
- **一部だけ試したこと**：Podman用のsystemdのファイルは、中のコマンドは動きましたが、systemdからは動かしていません。Kubernetes用の2つのフォルダーは、k3sのクラスターが、Podへのいちばん厳しい制限でも受け付けました。ただ、試したコンピューターの都合で、Podの起動までは確かめられませんでした。
- **試していないこと**：本物のLINEログイン、本物のGoogleアカウントやバケット、Let's Encryptの証明書、Cloudflare Tunnel、ARMのコンピューター、すべてのホスティングサービスです。
