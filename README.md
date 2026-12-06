# pawse

현재 버전은 **0.8.3**입니다. 실행 중에 모니터를 꽂거나 뽑아도, 배치나 배율을 바꿔도 펫과 바닥이 따라갑니다. macOS에서 화면이 바뀐 뒤 펫과 발판이 아래로 밀려 그려지던 0.8.2의 문제와, 창 윗변으로 걸어 들어오던 펫이 허공을 걷던 문제를 고쳤습니다. 0.8.2는 내렸습니다. [릴리스 노트](docs/release-notes/v0.8.3.md)에 달라진 점과 다운로드 안내가 있습니다.

![A puppy walking along the top edge of a window](docs/Running.png)

A desktop pet for macOS and Windows. Small animals live on your screen: they walk along the
top edges of windows and the Dock, hop down to whatever is below, and can be
picked up with the mouse.

## What it does

- **Platforms** — the top edge of every window, the top of the Dock, and the
  bottom of each screen. Parts of an edge hidden behind another window do not
  count. Pets walk behind the Dock to get from one side to the other.
- **Moving** — pets mostly walk, and now and then dash off at a hop for a
  couple of seconds. Walking up to the Dock or a lower window beside it, a
  pet often crouches and jumps up onto it instead of passing behind, and every
  landing ends with a little crouch. When its front reaches the end of a
  platform, a pet turns around or hops down, so it never stands half off the
  edge; a pet that lands hanging over an edge steps back on before it rests.
- **Resting** — between walks a pet stands still, or does something on the
  spot: looks around, sniffs the air or cleans an ear. Now and then it settles
  in for a while instead: it sits down and dozes off, lies down to sleep, or
  rolls onto its back, and gets up again before it moves on. Each of these plays
  to the end.
- **Moving windows** — a pet keeps its place on the screen and only follows the
  window's height. If the window slides out from under it, it falls.
- **Plugging monitors in and out** — pawse notices within a
  couple of seconds when a monitor is added or removed, or when the
  arrangement, resolution, scaling or the Dock/taskbar area changes. A new
  screen gets its own ground, pets on a screen that is still there stay where
  they are on it, and pets on a screen that is gone drop in from the top of one
  that is left.
- **Coming and going** — when pawse starts, the first pets come in one at a
  time, each in one of several ways picked at random: walking in from the
  outer edge of the screens along the bottom or along a window that reaches
  that edge, leaping in onto a window or the Dock near the edge, popping up
  from behind the Dock, or dropping from the top of a screen. A pet adopted
  from the tray appears a little above the bottom of a screen (or above the
  Dock) and drops down. Right-click a pet and choose *돌려보내기*, or pick
  *한 마리 돌려보내기* ▸ a pet in the tray menu to send that pet home: it
  finishes getting up or landing, then runs off the nearer edge of the
  screens and is gone. The last pet always stays. While pawse runs, now and
  then a pet comes in the same ways or heads home on its own, so the count
  wanders between the minimum and maximum set in the settings (1 to 3 by
  default, every 3 to 10 minutes). Setting both to the same number keeps the
  count fixed. A pet that comes on its own (or at launch) is one of the named
  family members who are away, with the chance set in the settings (50% by
  default); otherwise it is a new rabbit or Maltese, picked at random.
- **Species** — rabbits and a Maltese. The Maltese does everything a rabbit
  does except rolling onto its back: it looks around, sniffs, scratches an
  ear (sometimes with a front paw, sometimes sitting down and using a hind
  leg), sits down to doze (little blue z's float up), lies down to sleep,
  enjoys being stroked (pink hearts), rears up when clicked and paddles its
  legs when picked up. It also sniffs the cursor, greets other pets with its
  nose and naps beside them. Both walk and run at the same speed; the Maltese
  is drawn 1.5 times as wide as a rabbit (120pt against 80pt), so side by
  side its face is about as high as the rabbit's.
- **토끼끼리 상호작용** — 같은 발판의 이어진 구간에서 가까워지면 서로 마주 보고
  킁킁거리거나, 걸어서 따라가고 달리며 술래를 바꿉니다. 자거나 조는 토끼 옆에
  빈자리가 있으면 다가가 함께 쉽니다. 이동 중에는 몸이 겹치기 전에 돌아서며,
  경로와 착지 공간이 확보되면 상대를 뛰어넘기도 합니다. 잡기·클릭·쓰다듬기 등
  마우스 반응이 우선입니다. 거리와 빈도는 `SimConfig::social`에서 조절합니다.
- **Mouse** — stroke a pet's head by moving the cursor back and forth over
  it: the pet stops, closes its eyes happily, and opens them again shortly
  after you stop. A pet that is dozing or lying down gets up first. Resting
  the cursor on a pet or bringing it close makes a pet that is just standing
  or walking turn and sniff it (at most every 20 seconds); a cursor that has
  not moved for a few seconds is ignored. Click a pet and it jumps in
  surprise; drag it to pick it up, and let go to drop it straight down.
  Right-click a pet for its menu. A pet that is heading home ignores the
  mouse.
- **Tray menu** — adopt a new rabbit or Maltese (*데려오기* ▸ *토끼* / *말티즈*) or call a family member who is away by
  name (listed below them in the same submenu), choose a pet to send home, show the
  platforms as debug lines, open the settings, open the log viewer, quit. The app has no window and no Dock
  icon, only the menu bar icon.
- **이름과 식구 기억** — 펫을 오른쪽 클릭해 *이름 짓기…*를 고르면 이름을 붙일 수 있습니다. 자동 이름은 없고,
  이름 지어 준 펫만 식구로 기억합니다. 이름은 우클릭 메뉴 첫 줄, 커서를 올리거나 쓰다듬을 때의 머리 위 이름표,
  트레이 *데려오기*와 *한 마리 돌려보내기* 하위 목록, 설정 *식구 목록* 탭에 보입니다. 이름은 공백을 정리해 32자까지 저장하고 같은 이름도 쓸 수 있습니다.
  이름·종·털옷·식별자를 앱 설정 폴더의 `family.json`에 저장합니다. 이름 없는 손님은 저장하지 않습니다.
  앱 시작과 자동 방문 때는 외출한 식구가 있으면 *식구가 찾아올 확률*(기본 50%)로 그중 하나가 오고, 나머지는 새 손님이 옵니다.
  그래서 식구가 늘어도 새 펫을 계속 만날 수 있습니다. 트레이 *데려오기* ▸ *토끼* / *말티즈*는 늘 새 손님을 데려오고,
  그 아래 식구 이름을 고르면 그 식구를 부릅니다(이미 화면에 있는 식구는 꺼져 있습니다). 기존 펫 수 설정을 따릅니다. 식구 목록에서는 외출 중인 친구도 이름을 바꾸거나 기억에서 지울 수 있습니다.
  *지우기*는 화면의 펫을 그대로 두고 이름과 기억을 지웁니다. *돌려보내기*는 기억을 유지합니다.
  저장에 실패하면 이전 이름을 유지하고 이유를 보여 줍니다. 읽지 못한 식구 파일은 덮어쓰지 않습니다.
- **Talking to a pet** — double-click a pet, or right-click
  it and pick *말 걸기…*, and a small translucent box opens beside it. Type a
  line and press Enter: the pet waits with a "…" bubble, then answers in a
  speech bubble over its head, sometimes with a gesture it picked (a sniff, a
  nap, a startled hop). The *▴* button in the box unfolds the recent
  conversation. All pets share one conversation, and it is remembered across
  restarts. This needs an API key from an AI provider (Claude for now), set in
  the *AI* tab of the settings window together with a model picked from the
  list the provider returns; without a key and a model the feature stays off
  and a click startles the pet at once, as before. With it on, a single click
  waits for the system's double-click time before the pet startles.
  - The key is stored only in the OS keychain (macOS Keychain, Windows
    Credential Manager), never in a file, and only the Rust side reads it. Make
    a key just for pawse in the provider's console and put a spending limit on
    it.
  - What is sent to the provider: the built-in instructions, your extra prompt,
    the names, species and current activity of the pets on screen, your local
    time, and the conversation so far (the last 40 turns). Nothing about your
    screen, your windows or your other apps is sent, and what you say is not
    written to the log.
  - Requests go out through the system proxy and trust the system certificate
    store. Proxy auto-config (PAC) scripts are not read. If a request fails,
    the bubble says so briefly and the box shows the reason.
  - Each line you send is one request, billed by the provider to your key.
    Models differ a lot in price, so check the provider's price list when you
    pick one.
- **Letting the AI direct the pets** — off by default. Turn
  on *행동 지휘* in the *AI* tab and every two minutes (the interval can be set
  from one to fifteen minutes) pawse asks the provider for a short plan for
  every pet on screen: a list of steps such as "walk left for four seconds,
  look around, doze for half a minute, walk over to the Maltese". Each pet does
  its steps one after another in place of its random choices. Falling, landing,
  being petted or picked up, and two pets greeting nose to nose stay with the
  simulation. When a plan runs out or cannot be fetched (no network, the daily
  limit, a refused key), pets go back to choosing at random, so they never
  stand still waiting for an answer.
  - Petting, clicking or picking up a pet drops the rest of its plan, and a new
    plan is requested a few seconds later, at most one request every 30
    seconds. A pet arriving does the same.
  - *펫이 먼저 말을 건넨다* lets a plan carry a line or two, which a pet says
    in a speech bubble without being asked. The setting next to it spaces these
    out (10 minutes by default). What a pet said is added to the shared
    conversation, so you can double-click it and answer.
  - No plan is requested while the cursor has not moved for five minutes, while
    you are talking to a pet, or after the daily limit (300 requests by
    default) is reached. The tab shows how many requests and tokens were used
    today and in total. It does not show money, because prices differ by model.
  - Sent in addition to what a conversation sends: which pets are standing
    together, what just happened (a pet was petted, clicked, picked up, came,
    left or woke up, or you came back), and the last few lines of the
    conversation. Still nothing about your screen, your windows or your other
    apps.
  - It needs a model that can answer in a fixed JSON shape (structured
    outputs); the tab says so when the chosen model cannot. When the interval
    is under five minutes, the instructions at the start of each request are
    marked for the provider's prompt cache, so later requests can read them
    back at the cheaper cached rate on models where they are long enough to be
    cached.
- **Settings** — the *기본* tab turns launching at login on or off, sets how
  many pets come along at launch, and sets how many pets come and go on their
  own and how often. The *고급* tab lists every simulation value
  (`SimConfig`) by group with a short description. Changes apply to the pets
  at once and are saved to `settings.json` in the app's config folder
  (`~/Library/Application Support/com.pawse.app` on macOS,
  `%APPDATA%\com.pawse.app` on Windows), which keeps only the values that
  differ from the defaults. Values matched to the length of a drawing (stride,
  crouch, landing, getting-up times) are shown but locked.

Pets are drawn from PNG sprite sheets, one folder per species:
`public/sprites/rabbit/` and `public/sprites/maltese/`, each with its own
`sprite.json`, as described in [docs/sprite-contract.md](docs/sprite-contract.md).
The rabbit's original sheets are kept in `assets/sprites/rabbit/`, outside the
build, and `python3 scripts/sprites/clean_sheets.py` turns them into the sheets
the app reads (it needs numpy, scipy and Pillow). The Maltese sheets are cut
from videos generated with ComfyUI in a separate project and copied in
unchanged by that project's export tool; `sheets.json` in the folder records
which clip and frames each sheet came from. Reference drawings for the dogs (a
nureongi and a Maltese) are in `assets/sprites/models/`, and how the sheets are
made is in [docs/puppy-sprite-plan.md](docs/puppy-sprite-plan.md).

## Running it

```sh
npm install
npm run tauri dev
```

- **Accessibility permission** — macOS asks for it on first launch. pawse uses
  it only to read where the Dock is; without it, pets cannot stand on the Dock
  but everything else works.
- **No Screen Recording permission** — window positions and sizes are read
  without it, and window titles are never read.
- **macOS and Windows** — on Windows the ground is the top of the taskbar
  (there is no Dock to stand on), and pets stay on the virtual desktop they
  started on. On Linux there is no window or mouse
  support yet, so pets only walk along the bottom of the screen.

## Development

- Start with [docs/development-notes.md](docs/development-notes.md): current
  state, decisions, code map and the next steps (in Korean).
- Tests: `npm test` (frontend) and `npm run test:rust` (simulation).
- App icon: `python3 scripts/icons/make_app_icon.py` turns the first frame of
  the idle pose into `src-tauri/icons/app-icon.png` (it needs Pillow), and
  `npm run tauri icon src-tauri/icons/app-icon.png` makes every platform's
  icon from it. The menu bar icon is the same picture.
- Recommended IDE: [VS Code](https://code.visualstudio.com/) + [Tauri](https://marketplace.visualstudio.com/items?itemName=tauri-apps.tauri-vscode) + [rust-analyzer](https://marketplace.visualstudio.com/items?itemName=rust-lang.rust-analyzer)

## Before shipping (not just `dev`)

- **CSP**: `src-tauri/tauri.conf.json`'s `app.security.csp` ships as `null` (disabled) for dev convenience. Set an explicit policy before release — `tauri.conf.json` is strict JSON, so this can't be left as an inline comment.
- **Rename**: use `npm run chprname -- <new-name>` (wraps `chnm.js`) rather than hand-editing `package.json`/`Cargo.toml`/`tauri.conf.json` — it keeps the Rust `[lib]` crate name, `main.rs`'s entry-point call, the logger's target filter, and the app bundle `identifier` all in sync in one pass. It also deletes the generated mobile projects under `src-tauri/gen/`, which carry the old name; the next build regenerates them.

## Building for every platform

`scripts/release.mjs` builds the installers, and uploads them to a Gitea release
when asked to. One macOS machine can produce all five targets.

| Target | How it is built | Speed on Apple Silicon |
|--------|-----------------|------------------------|
| macOS `.dmg` | natively | fast |
| Windows `-setup.exe` | `cargo-xwin` cross build in a Linux container | fast (no emulation) |
| Linux `.AppImage` | x86_64 Linux container | slow (emulated) |
| Android `.apk` (unsigned) | natively, through the Android SDK/NDK | moderate |
| iOS `.ipa` (unsigned) | natively, through Xcode | moderate |

Windows is a cross build, so its container runs on the host architecture. An
AppImage has to contain a real x86_64 binary, so that one cannot avoid emulation.

```sh
npm run release                          # the desktop bundle for this host
npm run release -- --targets desktop     # macos, windows, linux
npm run release -- --targets mobile      # android, ios
npm run release -- --targets windows,android
npm run release -- --all                 # everything this host can build
```

Nothing is published unless `--upload` says so, so the commands above only leave
artifacts in `release/`.

```sh
export GITEA_TOKEN=...                   # Gitea > Settings > Applications
npm run release -- --all --upload        # build everything and publish it
npm run release -- --all --upload --no-build   # publish what is already built
```

### Options

| Option | Meaning |
|--------|---------|
| `--targets <list>` | `macos`, `windows`, `linux`, `android`, `ios`, or the groups `desktop`, `mobile`, `all` |
| `--all` | everything this host can build |
| `--upload` | publish the artifacts to a Gitea release |
| `--no-build` | publish artifacts that are already built |
| `--tag <name>` | release tag (default: `v` + the `tauri.conf.json` version) |
| `--docker-context <name>` | docker context for the container builds |
| `--notary-profile <name>` | notarytool keychain profile for notarizing the macOS dmg (also `TAURI_RELEASE_NOTARY_PROFILE`) |
| `--rebuild-image` | rebuild the container image |
| `--notes-file <path>` | file to use as the release body |
| `--draft` / `--prerelease` | mark the release accordingly |
| `--allow-dirty` | continue with uncommitted changes |
| `--force` | continue when the tag points at another commit |

The options below `--no-build` only matter with `--upload`. Uploading stops on
two conditions: uncommitted changes, and a tag that points at a different
commit. Both would produce installers whose contents disagree. Neither check
runs on a plain build, so building needs no repository and no remote at all.

### macOS signing and notarization

The script picks the signing identity for the macOS build itself:

1. `APPLE_SIGNING_IDENTITY`, when set.
2. Otherwise the keychain's **Developer ID Application** certificate, if there is
   exactly one. An *Apple Development* certificate is not used: it is not valid
   for distribution.
3. Otherwise the ad-hoc signature (`bundle.macOS.signingIdentity: "-"` in
   `tauri.conf.json`). Downloaded copies then need **Open Anyway** in System
   Settings → Privacy & Security on first launch.

With a Developer ID the dmg is signed too, and with `--notary-profile` it is
notarized and stapled, so it opens without a warning. Store the credentials in
the keychain once; the script never reads them itself:

```sh
# App Store Connect > Users and Access > Integrations > Team Keys, access "Developer"
xcrun notarytool store-credentials developer-id-notary --key AuthKey_<key ID>.p8 --key-id <key ID> --issuer <issuer ID>
npm run release -- --targets macos --notary-profile developer-id-notary
```

The key is copied into the keychain, so the `.p8` file can be deleted after
this. One team key notarizes every app of the team. An Apple ID with an
app-specific password (`--apple-id <Apple ID> --team-id <team ID>`) also works,
but that password also opens the account's iCloud mail, contacts and calendars.

The first build with a new certificate makes macOS ask whether `codesign` may
use its private key. Enter the login password and choose **Always Allow**;
without it the build fails with `errSecInternalComponent`.

Every macOS dmg is checked before it is gathered, `--no-build` included: the
image is verified, mounted, and the app's signature checked with
`codesign --verify --deep --strict`. A broken signature stops the script,
because macOS would call the downloaded app damaged and offer only to move it to
the Trash. v0.1.0 and v0.2.0 shipped that way: the linker had signed only the
executable, not the bundle.

Tauri clears extended attributes with `xattr -crs` before signing, which only
the system `xattr` understands. The script puts the one from `getconf PATH` first
for the build, so a Python `xattr` package earlier on `PATH` (pyenv, Homebrew)
does not break it.

### Desktop: the container builds

Have docker usable — colima, Docker Desktop or podman all work. A token is only
needed for `--upload`, and then it has to carry the `write:repository` scope.

colima normally does not share anything outside the home directory with its VM,
so the source is streamed into the container as a tar on stdin and the artifacts
come back on stdout instead of using bind mounts. The cargo registry and build
output live in named docker volumes, so rebuilds stay fast. The
volume and image names are derived from the `package.json` name, which means
`npm run chprname` carries them over too (the old volumes stay behind; remove
them with `docker volume rm`).

On Apple Silicon, the emulated amd64 Linux build is far more reliable under
Rosetta than under QEMU:

```sh
colima start --profile rosetta --vm-type vz --vz-rosetta --cpu 8 --memory 16 --disk 100
npm run release -- --targets linux --docker-context colima-rosetta
```

`TAURI_RELEASE_DOCKER_CONTEXT` sets the same thing without the flag. If a build
still breaks up under emulation, `CARGO_BUILD_JOBS=1` is forwarded into the
container.

Rosetta costs one workaround. `linuxdeploy`'s AppImage plugin is a static-pie
binary, and Rosetta refuses to exec a static-pie ELF whose `EI_ABIVERSION` byte
is not zero — which is exactly what the AppImage type-2 magic writes there, so
the bundling step dies with `failed to run linuxdeploy` and no further detail.
The image ships that plugin with the three magic bytes cleared, and the build
clears them again on anything older left in the cache volume. The plugin behaves
the same without them and the AppImage it produces is unaffected. `linuxdeploy`
itself is dynamically linked and was never affected, which is what makes the
failure look so arbitrary.

Nothing is installed from npm inside the container. The image carries the Tauri
CLI, which is the only thing the container needs from npm, and the frontend
arrives already built, so no `package-lock.json` is read at any point. This is
deliberate: the lockfile is not committed, and one written on another platform
by an older npm is missing the Linux binaries the build would need. The CLI
version is baked into the image, so `--rebuild-image` is what moves it.

Cargo still reads `src-tauri/Cargo.lock` from the working tree when one is
there. If it reports a lock file version it does not understand, the image's
Rust is older than the host's, and `--rebuild-image` refreshes it.

The Windows installer uses the Tauri default (`downloadBootstrapper`), so it
needs internet on first install. Set `bundle.windows.webviewInstallMode` to
`offlineInstaller` in `tauri.conf.json` to embed the WebView2 runtime instead —
that makes the installer roughly 200MB larger.

### Mobile: Android and iOS

Both are built on the host, so the SDKs have to be there:

- **Android** — `ANDROID_HOME` (or `ANDROID_SDK_ROOT`) pointing at the SDK, an
  NDK, and a JDK 17+. The newest NDK under `$ANDROID_HOME/ndk` is picked up
  automatically; `NDK_HOME` overrides that.
- **iOS** — Xcode, plus `brew install cocoapods` and `xcodegen`.

`src-tauri/gen/android` and `src-tauri/gen/apple` are generated projects, not
committed. The script runs `tauri android init` / `tauri ios init` when they are
missing, so they can be deleted at any time to start over. Customising
`AndroidManifest.xml` or `Info.plist` means committing the relevant file and
removing it from `src-tauri/.gitignore`.

Both artifacts are unsigned: the APK is `app-universal-release-unsigned.apk`
(all four ABIs), and the IPA is built with `--no-sign`. They install by
sideloading, not from the stores. For signed builds, add a keystore through
`src-tauri/gen/android/keystore.properties` and set `APPLE_DEVELOPMENT_TEAM`
(or `bundle > iOS > developmentTeam`), then drop `--no-sign` from
`scripts/lib/targets.mjs`.

Android package names cannot contain hyphens, so Tauri turns the bundle
identifier into one that can: `com.my-app.app` becomes the `applicationId`
`com.my_app.app`. Nothing to fix, but the two strings do differ.

### Where the artifacts land

Every platform drops its output somewhere else, so the script copies them all
into `release/` and writes a `.sha256` next to each one.

```
release/
    my-app_0.1.0_aarch64.dmg
    my-app_0.1.0_x64-setup.exe
    my-app_0.1.0_amd64.AppImage
    my-app_0.1.0_android-universal.apk
    my-app_0.1.0_ios-unsigned.ipa
```

`dist/` is deliberately not used for this: `frontendDist` points at it, so
installers left there would end up inside the next build's binary.

### Mirroring to GitHub

The Gitea repository is the source; a GitHub repository can follow it as a
read-only copy.

- **The GitHub repository** has to be created empty and with the **SHA-1** hash
  algorithm. GitHub also offers SHA-256 when a repository is created, and a
  SHA-1 repository cannot be pushed into one of those ("the receiving end does
  not support this repository's hash algorithm").
- **Code and tags** go through Gitea's push mirror (repository *Settings →
  Repository → Mirror Settings*): enter the GitHub repository URL, open
  **Authorization** and put the GitHub user name and a personal access token
  (classic, with `repo` and `workflow`) in the user name and password fields,
  tick **Sync when commits are pushed**, and add the mirror. Check that the
  browser did not fill those two fields with your Gitea login. The mirror
  force-pushes, so anything changed directly on GitHub is overwritten.
- **Releases** are not carried by the push mirror. `.github/workflows/mirror-releases.yml`
  runs on the GitHub side and copies them with `scripts/mirror-releases.mjs`:
  it reads the Gitea releases without logging in and makes the GitHub releases
  match: title, notes and attached files. It runs whenever the mirror pushes
  and once an hour, and does nothing when the two already match.
  - A release missing on GitHub is created as a draft, filled with its files
    and then published, oldest first. The first run copies every past release.
  - A release edited on Gitea is updated, a file that differs is replaced, and
    a release deleted on Gitea is deleted on GitHub. Tags are left to the push
    mirror.
  - A release published less than five minutes ago is given time to finish
    uploading its files, and a release whose tag has not arrived yet is left
    for the next run.
  - The publication date shown on GitHub is the time of the copy, not the
    original one.
- To follow a different source, set the repository variable `MIRROR_SOURCE` on
  GitHub. `node scripts/mirror-releases.mjs --dry-run` (with `MIRROR_SOURCE`,
  `GITHUB_REPOSITORY` and `GITHUB_API_URL` set) lists what a run would do
  without changing anything.

### Building on each OS directly

The same command works without any container when run on the target OS.

```sh
npm run release
```

**Windows** — Visual Studio Build Tools with *Desktop development with C++*,
Rust (MSVC toolchain), Node 20+.
**Linux** — Ubuntu 22.04 / 24.04:

```sh
sudo apt install -y build-essential curl wget file patchelf \
    libwebkit2gtk-4.1-dev librsvg2-dev libxdo-dev libssl-dev \
    libayatana-appindicator3-dev
```
