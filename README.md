# Face-Timelapse

***Generate timelapse videos of your loved ones' faces from your [Immich](https://immich.app/) photo library.***

Face-Timelapse is a fork of
[ArnaudCrl/immich-automated-selfie-timelapse](https://github.com/ArnaudCrl/immich-automated-selfie-timelapse)
by Arnaud Cayrol. The face pipeline (cropping, alignment, quality filters, video) comes from the original project;
this fork adds a guided, bilingual (English/German) interface, intro and outro, music, sharing and more.
See [What's different from the original](#whats-different-from-the-original).

It uses Immich's face recognition to find all photos of a person, then runs them through a configurable pipeline
that crops, aligns, filters and compiles them into a smooth timelapse video.

<p align="center">
  <img src="resources/result.gif" alt="Timelapse example" width="40%">
</p>

## Screenshots

The guided view leads step by step from the person to the finished video; every step opens its settings in a
panel on the right (a click anywhere on a box with **>** opens or closes its panel, not only on the **>**).
*(Photos and names are blurred.)*

**Steps and photo sources**: choose a person, then limit the photos to albums, people or shared albums.

![Steps on the left, photo sources on the right](resources/guided/overview.png)

**Quality filters with live preview**: every filter shows its verdict on a sample photo and follows the sliders
instantly.

![Quality filters with the blur filter and its preview](resources/guided/quality.png)

**Intro and outro**: an animated title with a photo from Immich, an uploaded image or a colour.

![Intro settings with a preview still](resources/guided/intro.png)

**Previous timelapses and photo picking**: every run is kept with its settings; look through the used photos,
remove bad ones and create the video again.

![Used photos of a finished timelapse](resources/guided/pick-photos.png)

**Result**: watch the video, edit the timelapse or take over its settings for a new one.

![Finished timelapse with its video](resources/guided/result.png)

## Features

**Face pipeline** (from the original project)

- **Face detection & cropping** using Immich's face recognition metadata
- **Face alignment** on the eye positions for a stable, smooth timelapse
- **Head pose filtering** with an ONNX model (DMHead) to skip photos that don't face the camera
- **Blink detection** (Eye Aspect Ratio), **blur detection** (Sobel), **brightness** and **face size** filters
- **Photo limiting** per day, week or month
- **Video compilation** to MP4 with FFmpeg

**Added in this fork**

- **Guided view**: step by step from person to finished video, with panels for every setting; light and dark mode;
  English and German
- **Photo sources**: limit the photos to albums, to photos together with other people, or (optional) to albums
  shared with someone via Immich Smart Albums
- **Live preview of the quality filters** on a sample photo, following the sliders instantly
- **Pick photos** before creating the video, and re-select photos of a finished timelapse later
- **Aspect ratios** 1:1, 4:5, 5:4, 16:9 and 9:16
- **Date overlay** with many formats, fonts, colours and shadow
- **Animated intro and outro** with a photo from Immich, an uploaded image or a colour, title texts and camera motion
- **Background music** from a folder or uploaded in the UI, fit the video to the music or to a fixed length
- **Versions and history**: every run gets its own folder; previous timelapses with details, "edit" and
  "take over settings"
- **Share videos** via private links on a separate port, with expiry and optional downloads
- **Multi-arch Docker image** (amd64, arm64) on GitHub Container Registry

The full list of changes is in the app under **About → Changelog**.

## Quick start

### 1. Immich API key

Create an API key in Immich under **Account Settings → API Keys**
([Immich docs](https://immich.app/docs/features/command-line-interface#obtain-the-api-key)).
The app only reads from Immich; it never changes or uploads anything. These permissions are enough:

| Permission | Used for |
|---|---|
| `server.about` | Connection check and Immich version |
| `person.read` | List of people and their portraits |
| `face.read` | Face positions in the photos |
| `asset.read` | Searching photos by person, period and album |
| `asset.view` | Thumbnails and previews |
| `asset.download` | Original photos for processing |
| `album.read` | List of albums |

Store the key in a `.env` file next to your `docker-compose.yml` rather than in the compose file itself:

```env
IMMICH_API_KEY=your-api-key
# Optional, but recommended: login for the web interface (see "Login")
LOGIN_USER=admin
LOGIN_PASSWORD=choose-a-long-password
LOGIN_NAME=Your Name
```

### 2. Docker Compose (recommended)

```yaml
services:
  immich-face-timelapse:
    image: ghcr.io/rheckly/immich-face-timelapse:latest
    container_name: immich-face-timelapse
    user: 1000:1000
    ports:
      - "5000:5000"   # web interface - keep it in your local network
      # - "5001:5001" # optional: public share links (see "Sharing videos")
    environment:
      - IMMICH_API_KEY=${IMMICH_API_KEY}
      - IMMICH_URL=http://your-immich-host:2283
      # optional login (see "Login"); without LOGIN_PASSWORD there is none
      - LOGIN_USER=${LOGIN_USER:-admin}
      - LOGIN_PASSWORD=${LOGIN_PASSWORD:-}
      - LOGIN_NAME=${LOGIN_NAME:-}
      # optional statistics with Umami; an empty id means that part is not counted
      - UMAMI_URL=${UMAMI_URL:-}
      - UMAMI_WEBSITE_ID=${UMAMI_WEBSITE_ID:-}   # web interface
      - UMAMI_LINKS_ID=${UMAMI_LINKS_ID:-}       # public share pages
      - UMAMI_DOMAINS=${UMAMI_DOMAINS:-}         # optional: real hosts, others are not counted
    volumes:
      - ./config:/app/config
      - ./output:/app/output
      - ./music:/app/music   # optional: background music
    restart: unless-stopped
```

Set the folder permissions before the first start:

```bash
mkdir -p config output music && chown -R 1000:1000 config output music
```

Then open **http://your-server:5000**. With `LOGIN_PASSWORD` set, you first see the login page; sign in with
`LOGIN_USER` and `LOGIN_PASSWORD`.

Processing is CPU-heavy. The app doesn't need to run all the time, so you can also run it on a faster PC
just for creating timelapses.

### Docker run

```bash
docker run -d \
  --name immich-face-timelapse \
  -p 5000:5000 \
  -e IMMICH_API_KEY=your-api-key \
  -e IMMICH_URL=http://your-immich-host:2283 \
  -v ./config:/app/config \
  -v ./output:/app/output \
  -v ./music:/app/music \
  ghcr.io/rheckly/immich-face-timelapse:latest
```

### Running next to the original

Image and container have their own names, so both apps can run on the same host. Map a different host port,
e.g. `"5002:5000"`, if the original already uses 5000.

## Configuration

### Environment variables

| Variable | Required | Description |
|---|---|---|
| `IMMICH_API_KEY` | yes | Immich API key (see above) |
| `IMMICH_URL` | yes | Address of Immich as reachable from the container, e.g. `http://immich-server:2283`. The older name `IMMICH_BASE_URL` still works when `IMMICH_URL` is not set |
| `MUSIC_DIR` | no | Music folder inside the container (default `/app/music`) |
| `SHARE_PORT` | no | Port of the public share listener (default `5001`) |
| `SMART_HUB_API_KEY` | no | Key of the internal API for the Smart hub: link list `GET /api/internal/shares` (see Sharing) jobs hub `/api/internal/jobs` and protocol `GET /api/internal/protocol?n=&since=` (the protocol as German sentences plus the end of each run, newest first, without link codes, typed names or addresses); without it these routes do not exist. At start the log says `SMART_HUB_API_KEY: neu` or `fehlt`, without values |
| `SHARE_PUBLIC_URL` | no | Default public address of shared links, with path, e.g. `https://links.example.com/face-timelapses` (a value saved under Settings wins) |
| `SMARTALBUMS_URL` | no | Immich Smart Albums address, enables the "Shared with" source |
| `CONNECT_KEY` | no | Connect key of Immich Smart Albums (sent as `X-Connect-Key`) |
| `UMAMI_URL` | no | Umami server (or its tracker script URL) for usage statistics |
| `UMAMI_WEBSITE_ID` | no | Umami website ID of the app (web interface); not counted without it |
| `UMAMI_LINKS_ID` | no | Umami website ID of the public share pages, tagged `face-timelapse`; not counted without it |
| `UMAMI_DOMAINS` | no | Comma-separated host names that count (Umami `data-domains`); visits from other hosts, e.g. test setups, are not counted. Without it every host counts |
| `LOGIN_USER` | no | User name of the login (default `admin`) |
| `LOGIN_PASSWORD` | no | Password of the login; turns the login on. Without it the web interface is open as before |
| `LOGIN_NAME` | no | Display name in the profile menu, e.g. `Jane Doe` (initials `JD`); default is the user name |
| `FAMILY_FILE` | no | Shared register of the Immich services (default `/family/family.json`), see [Family](#family) |
| `FAMILY_ID` | no | Own id in the register (default `timelapse`) |
| `FAMILY_SECRET` | no | Shared secret (at least 16 characters, the same in every service); turns the family login on |
| `FAMILY_COOKIE_DOMAIN` | no | Parent domain of all services, e.g. `.example.com` |
| `FAMILY_SSO` | no | `off` turns the family login off while the secret stays set |
| `FAMILY_STATE_DIR` | no | Shared folder for the login lock and the settings of the family (default `/family-state`), see [Family](#family) |
| `TRUSTED_PROXIES` | no | Comma list of reverse proxy addresses whose `X-Real-IP` / `X-Forwarded-For` count, e.g. `192.0.2.10`. No default: without it (or empty) no peer counts as proxy, and the lock uses the address of the connection |

All optional features are simply hidden or off when their variables are missing.

### Volumes

| Path | Description |
|---|---|
| `/app/config` | Settings (`config.toml`), shared links (`shares.json`), job runs (`job-runs/YYYY-MM-DD.jsonl`, 90 days), signing key of the login (`.session-key`), uploaded title images, extra fonts in `config/fonts` |
| `/app/output` | One folder per run (`<name>_<YYYY-MM-DD_HHMM>`) with video, frames and `run.json` |
| `/app/music` | *(optional)* Music files (mp3, m4a, aac, wav, flac, ogg, opus); read-only is fine if you don't upload music in the UI |

### Photo sources

In the guided view you can limit the photos of a person to sources:

- **Albums**: photos in one of the chosen albums
- **People**: photos that also show one of the chosen people
- **Shared with** *(optional)*: photos in an album shared with one of the chosen people in Immich Smart Albums

A photo counts if it matches at least one chosen source; nothing chosen means all photos.
The **Shared with** tab is only shown when `SMARTALBUMS_URL` and `CONNECT_KEY` are set.

### Music

Put audio files into the music folder or upload them in the UI. You can:

- select one or more tracks; they play in the numbered order,
- set the fade-out at the end of the video,
- **fit the video to the music**: frame rate = number of images ÷ music length, limited to a minimum and maximum
  frame rate, or choose a **fixed length** instead.

### Sharing videos

Finished videos can be shared with private links. Shared links are served on a **separate port** (`5001`), which
only delivers the share page, the video and, if allowed per link, a download of the video and photos.

**Link valid** offers, as in all apps of the family: Today · Until tomorrow · 7 days (preselected) · 30 · 60 · 90 days ·
1 year · Unlimited · Until date…. A link always ends at 23:59:59 local time of the container (`TZ`, e.g.
`Europe/Zurich`): "Today" at the end of today, "7 days" at the end of today + 7 days, "Until date…" at the end of the
chosen day. Changing the validity of a link counts from today the same way.

**Valid from** (preselected: today) lets a link start on a later day, at 00:00 local time of the container. Before
that day the link only shows "This link is valid from 24 Dec 2026." in the visitor's language (German or English,
from the browser), without the video and without counting a view. "Link valid" still counts from today, and a link
that would end before it starts is refused. The start day can be changed later; the lists show such a link as
"from 24.12.2026".

To share with people outside your network:

1. publish port 5001 (and only this port) through your reverse proxy, e.g. as
   `https://links.example.com/face-timelapses`,
2. enter this address as **public address** under **Settings** in the app, or set it as default with the variable
   `SHARE_PUBLIC_URL` in your stack.

Links read `<public address>/<code>/`, e.g. `https://links.example.com/face-timelapses/<code>/`. The path of the
address is the prefix of the links; an address without a path gets `/face-timelapses`. This way one links host can
serve several services. Pass the path through unchanged (e.g. nginx
`location ^~ /face-timelapses/ { proxy_pass http://host:5001; }`). `robots.txt` on the share port only allows this
path. Links of the older form `/s/<code>` (up to version 1.0.9) are no longer served and show "link not valid".

`SHARE_PUBLIC_URL` is only the default: the field under Settings shows it with the note "Default from the stack", a
value saved there replaces it, and emptying the field brings the default back.

**Link list for other apps.** With the variable `SMART_HUB_API_KEY` set, the web interface port (5000, never the share
port) answers `GET /api/internal/shares` with header `Authorization: Bearer <SMART_HUB_API_KEY>`: all links, newest
first, expired ones included, as JSON `{source, version, shares: [{id, title, url, item, person, created, validFrom,
expires, protected, views, viewDays, preview, open, revocable, actions, active, offSince, download}]}`. Immich Smart Albums uses it for its overview of shared links.
`source` is the id from the family register (`timelapse`), `open` opens the timelapse in the app (`/?open=<folder>`).
`preview` (the poster) is only set while the link is open: active, not expired, "valid from" reached and without
password; otherwise it is `null`, because Smart Albums loads it straight in the browser.
`validFrom` is the start of validity (ISO 8601, UTC), `null` = valid at once (all links before version 1.0.17).
`viewDays` lists the views per day, `[{"date": "2026-11-17", "views": 3}]`: the local day in the container's time
zone (`TZ`), only days with views, newest first, the last 365 days. Views from before version 1.0.16 have no day, so
the sum can be smaller than `views`, never larger. With the
same key, `DELETE /api/internal/shares/<id>` revokes a link like **Revoke** in the app: the link is gone, the
timelapse stays (`204`; `404` when there is no such link, so repeating it does no harm).
`actions` says what Smart Albums may change: `["expiry", "validFrom", "download", "metadata", "password", "off", "delete"]`; `metadata` says whether the link shows metadata;
`protected` is `true` for a link with a password; `active` is `false` for a link switched off, `offSince` says since when (`null` while active); `download`
tells whether the share page offers the video. With the same key, `PATCH /api/internal/shares/<id>` changes a link, e.g. `{"expires": "2027-01-31T23:00:00Z",
"download": true}`: `expires` and `validFrom` take an ISO 8601 time or `null` (unlimited, valid at once), `download`,
`metadata` and `active` take `true`/`false`, `password` a text of at least 4 characters (sets or changes it) or `null` (removes
it). All or nothing: an invalid or unsupported field (e.g. a password that is too short) or an empty body changes
nothing and gives `400` with `{"error", "field"}`; so does an end not after the start. `200` answers with the changed
link as in the list, `404` when there is no such link. The address of the link never changes. The key replaces the login
for these addresses; a wrong key gives 401, without the variable they give 404.

**Switching a link off.** Each link has a switch **Active** (in the share panel and under **Shared timelapses**).
Switched off, the address stays the same, but opening it gives `403` with the page "Link not active" (in German
"Link nicht aktiv", by the visitor's browser language): no video, no photos, no preview and no view counted. Switching
it on again makes the same address work again.

**Metadata.** Every link has a switch **Show metadata** (on for new links and for links from before 1.0.23). Off:
the page title and the download names leave out the person's name (an own title stays), the photos in the ZIP are
named `Foto-001.jpg` … instead of `<date>_<Immich ID>.jpg`, without EXIF/GPS and without file times. The preview
image (`poster.jpg`) never carries metadata. The video itself stays as it was made: a date burned in with
**Show the date** and the text of the title cards (including their dates) remain.

**Password.** A link can have a password (switch **Password protected** for a new link, in the share panel and under
**Shared timelapses**; at least 4 characters, change or remove it any time). Opening the link then shows the page
"Password" (German "Passwort", by the visitor's browser language) with one field; the right password sets a cookie
for this link only, valid 30 days for the page, the video, the poster and the photos. Without it there is no content,
no link preview and no view counted, and video, poster and photos answer `403`. A wrong password gives `401`; after 5
wrong tries from one address the entry is locked for 5 minutes (`429`). An expired link or one switched off shows its
own page first, without asking for the password. Only a PBKDF2 hash is stored in `shares.json`, never the password,
and the app never shows it again. The cookies are signed with a random key in `/app/config/.share-key`; deleting it
(and restarting) makes all visitors enter the password again, as does a new password.

**Hint page.** A link that may show nothing gets one hint page, the same in all services of the family: a card
with the word mark, "Face-Timelapse", a title, a sentence and a help sentence, below it a sentence about the service
and a link to the other language (`?lang=en` / `?lang=de`). The language is the first entry of the browser's
`Accept-Language` that is German or English, else German. The first case that applies wins:

| Case | Status | Title (English) |
|---|---|---|
| Unknown, deleted or not copied completely | `404` | This link is not valid (any more) |
| Expired | `410` | This link is not valid (any more) |
| Switched off | `403` | Link not active |
| Not valid yet | `403` | This link is not valid yet ("valid from 24 Dec 2026") |
| Password | `200`, wrong `401`, locked `429` | Password |
| Base address without a code (any other address of port 5001) | `404` | There is no timelapse here |

`video.mp4`, `poster.jpg` and `photos.zip` answer with the same status and no page. The pages contain nothing of the
link, not even its code, and are sent with `Cache-Control: no-store`, `X-Robots-Tag: noindex` and
`Referrer-Policy: no-referrer`. With `UMAMI_LINKS_ID` they report to Umami as `/link/` (hint pages as
`/link/hinweis` with an event `Hinweis` and `grund` = `ungueltig`, `abgelaufen`, `nicht-aktiv`, `noch-nicht`,
`passwort`, `gesperrt` or `basis`), without title and referrer; a like reports `Like`, a download `Gespeichert`.
Without it there is no script.

All statistics go through the shared building block `hp-umami.js` (served by the app at `/hp-umami.js` and at
`/<prefix>/hp-umami.js` on the share port, same origin as the page). It is loaded before the Umami tracker, which
gets `data-before-send="hpSend"`: the building block replaces the address with the fixed path, clears title and (on
share pages) referrer, sets the tag and drops every other event. The app reports its panels as `/app/<panel>`
(`/app/start` without a panel, `/app/klassisch` for the classic view) and the events `Erstellt` (a timelapse is
finished), `Geteilt` (`art` = `link` for a new link, `qr` for a QR code download) and `Gespeichert` (video
download), each with `quelle` = `app`. No code calls `umami.track` or uses `data-umami-event` directly.

Each link has a **title** (up to 120 characters), prefilled with the timelapse's name ("Timelapse – <name>") and
changeable later under **Shared timelapses**. It is the heading of the share page, the browser tab and the link
preview (`og:title`, `twitter:title`); a link without a title shows the timelapse's name.

Share links never need a login (only their own password, if set). Protect the web interface on port 5000 with the login (see below) and keep it
inside your network or behind your reverse proxy's access control; never publish it like port 5001.

The box **Shared timelapses** (below Settings) lists all links with their validity and views, and lets you copy
(copy symbol), open, extend or delete them; deleted and expired links only show a "link not valid" page. A view is counted when
someone opens the share page: video streaming, the poster image, HEAD requests, bots and link previews (WhatsApp,
Slack, Telegram, Facebook, Discord and the like) do not count, and the same address counts only once per 30 minutes.
Only the number, the views per day (one year) and the time of the last view are stored, no IP addresses or browser
details.

### Login

The web interface has an optional login with **one user**. It is off until you set a password: without
`LOGIN_PASSWORD` everyone who reaches port 5000 can use the app, as in earlier versions.

**Set up the user (new or existing installation)**

1. Add the login to the `.env` file next to your `docker-compose.yml` (keep it out of the compose file and out of
   any Git repository):

   ```env
   LOGIN_USER=admin
   LOGIN_PASSWORD=choose-a-long-password
   LOGIN_NAME=Your Name
   ```

   `LOGIN_USER` defaults to `admin`. `LOGIN_NAME` is only shown in the profile menu; its initials are on the round
   profile button at the top right. A long random password is best, e.g. from `openssl rand -base64 24`.
   Docker Compose treats `$` in `.env` values as a variable; write `$$` for a literal `$`, or avoid it.
2. Pass the variables to the container, as in the compose example above (`LOGIN_USER`, `LOGIN_PASSWORD`,
   `LOGIN_NAME` under `environment`). With `docker run`, add `-e LOGIN_USER=… -e LOGIN_PASSWORD=… -e LOGIN_NAME=…`.
   In Portainer, Dockhand and similar tools, set them as stack variables.
3. Recreate the container so it reads the new values: `docker compose up -d`. A plain restart does not pick up
   changed variables.
4. Open the app; it now shows the login page. The log says `Login on for user '…'`.

On the first start with a password, the app creates a random signing key in `/app/config/.session-key`
(readable only by the container user). Nothing else needs to be set up, and existing settings, runs and share links
stay as they are.

**Change the password or the user name:** change `LOGIN_PASSWORD` or `LOGIN_USER` in `.env` and recreate the
container. All browsers are signed out at once, because sessions are bound to user and password.

**Forgotten password:** there is no reset by e-mail. Whoever runs the container sets a new `LOGIN_PASSWORD` as
above.

**Sign out everywhere** without changing the password: delete `/app/config/.session-key` and restart the
container; a new key is created.

**Turn the login off:** remove `LOGIN_PASSWORD` (or leave it empty) and recreate the container.

How it works:

- **Stay signed in** keeps the session for 30 days; without it, the session ends when the browser is closed.
- After **5 wrong attempts** from the same address, the login is locked for that address until **5 minutes after
  the last one**. The server answers `429` with `Retry-After` (seconds, also `retry_after` in the JSON); the login
  page shows a countdown on the button. The answer is the same for every user name, so it does not tell whether a
  user exists. With the [family login](#family), all services count the attempts together.
- Sign out with the profile button at the top right → **Sign out**.
- The login page does not stay in the browser history: after signing in, **Back** never shows the form again, and
  `/login` with a valid session leads straight on.
- The session is a signed cookie (`HttpOnly`, `SameSite=Lax`). Behind an HTTPS reverse proxy that sends
  `X-Forwarded-Proto: https`, the cookie is also `Secure`. Use HTTPS whenever the interface is reachable from
  outside your home network, otherwise the password travels in plain text.
- Behind a reverse proxy, the address for the lock comes from `X-Real-IP`, else the last `X-Forwarded-For` entry.
  Only from the addresses in `TRUSTED_PROXIES`; without the variable, the headers are ignored and the address of the
  connection counts. Behind a reverse proxy, set it.
- Not behind the login: the health checks (`/api/health`, and `/health` with only `{"ok": true, "version": "x.y.z"}`
  for the other services), the login page, and the share links on port 5001.

### Family

Face-Timelapse can sit next to the other Immich services (Mosaik, Collage, Reels, Smart Albums). With a shared
register, the first box asks **What would you like to create today?** with **New timelapse** and **Something else**;
the latter opens the panel **Other services**. Each row shows a service like its brand at the top left (icon, name
and the English claim) and a click starts a new project there; the own service is framed and marked "You are here". Without a
register, or when it lists no other service, the box stays as before.

**Register.** Mount one `family.json` into every service, e.g. `./family:/family:ro`:

```json
{
  "services": [
    { "id": "mosaik", "name": "Mosaik", "claim": "Photo mosaics from your Immich library", "url": "https://mosaik.example.com", "new_path": "/new", "enabled": true },
    { "id": "timelapse", "name": "Face-Timelapse", "claim": "Face timelapses from your Immich library", "url": "https://timelapse.example.com", "new_path": "/", "enabled": true }
  ]
}
```

Entries with `"enabled": false`, without a lowercase `id`, an `http(s)` address or a `new_path` starting with `/`
(default `/`) are skipped. `claim` is optional; without it the known services get their usual claim; the file is read again on every request, so changes need no restart. For Face-Timelapse, `new_path` is `/`:
the start page, where **New timelapse** begins a new one. `GET /api/family` needs a login (when the login is on);
the service icons are served without login under `/brand/icon-<id>-light.svg` and `-dark.svg`.

**Family login.** With the [login](#login) on and the same `FAMILY_SECRET` in every service, signing in here also
sets a shared cookie `family_session` for `FAMILY_COOKIE_DOMAIN`; the other services accept it, so signing in once is
enough. Signing out removes it again. Without these variables everything works as before.

**Shared login lock.** Mount one writable folder into every service at `/family-state` (or set `FAMILY_STATE_DIR`):
then wrong attempts count for the whole family, so 5 wrong attempts spread over several services lock the address
everywhere. The file `login-fails.json` only holds a keyed hash (HMAC with `FAMILY_SECRET`) of each address and
the times of its last failures. The folder needs mode `0777` without sticky bit, so services with different users
can share it. Without the folder, without the family login, or when the file cannot be written, each service
counts on its own by the same rule.

```yaml
    environment:
      FAMILY_SECRET: ${FAMILY_SECRET}        # in .env, e.g. from: openssl rand -hex 32
      FAMILY_COOKIE_DOMAIN: .example.com
      TRUSTED_PROXIES: 192.0.2.10            # address of your reverse proxy
    volumes:
      - ./family:/family:ro
      - /path/to/family/state:/family-state
```

**Opening other services.** Smart Albums sets for the whole family how the panel "Other services" opens another
service: in the same window (`same`, default), in a new tab (`tab`) or in a new window (`window`; an iPhone opens a
tab). It stores the choice in `family-settings.json` in the same folder, `{"version":1,"openMode":"tab"}`.
Face-Timelapse only reads the file (again only when it has changed) and returns the value as `openMode` with
`GET /api/family`. A missing folder or file, another version or an unknown value means `same`. Ctrl, Cmd or Shift
clicks and middle clicks always do what the browser does.

### Quality settings

The default filter settings are permissive because every face is different. Adjust brightness, eye aspect ratio
etc. for the person you're processing; the live preview shows how each filter decides.

## Tips

- After preparing the photos, go through them in **Pick photos** and remove the bad ones before creating the
  video. A few outliers always pass the filters, and removing them makes a big difference.
- The original classic single-page view is still included for now; the guided view is the default.

## What's different from the original

This fork started from the original `master` and went its own way:

- new guided, bilingual interface (the classic view is kept)
- photo sources, filter preview, photo picking, aspect ratios, date overlay, intro/outro, music upload
- versioned output, history, shares, settings panel
- own version numbering from 1.0.0 and its own image `ghcr.io/rheckly/immich-face-timelapse`

Changes are not sent back upstream automatically. Issues about this fork belong here, not in the original project.

## How this was built

This fork is AI-assisted. The changes since the fork were written mostly by Claude (Anthropic), mostly Claude
Opus 5.5, using [Claude Code](https://claude.com/claude-code). I set the requirements and reviewed and tested every
release on my own Immich instance. The code has not been audited line by line, so please review it before you use
it on a library you care about.

## Thanks

- **Arnaud Cayrol** ([ArnaudCrl](https://github.com/ArnaudCrl)) for the original
  [immich-automated-selfie-timelapse](https://github.com/ArnaudCrl/immich-automated-selfie-timelapse) and its
  face pipeline. If you like this project, please also star the original.
- The [Immich](https://immich.app/) team and contributors.

## Disclaimer

This is a personal hobby project, provided as is, without warranty of any kind (see the [MIT License](LICENSE)).
You use it at your own risk. I accept no liability for any loss or damage, including lost or changed photos, exposed
share links or problems with your Immich server. The app only reads from Immich. Everyone who runs this project is
responsible for setting the permissions correctly, so that the API key can only read from Immich and nothing more.
Keep backups of your library, and do not expose the app to the internet without the login and a reverse proxy with
HTTPS.

## License

[MIT License](LICENSE). Original work © 2025 Arnaud Cayrol; the license and its copyright notice stay with all
copies and modifications.
