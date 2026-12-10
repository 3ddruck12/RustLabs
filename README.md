# RustLabs

A Windows streaming studio. The OBS engine runs in Rust, and the desktop UI is a small Tauri and Angular shell, so the app stays out of the way of the game.

The product name is RustLabs. The bundled engine is OBS 32.1.0, fetched when you build. It is not committed.

![Editor](docs/screenshots/editor.png)

![Layouts](docs/screenshots/layouts.png)

![Overlays](docs/screenshots/overlays.png)

## What this build does

- Scenes, and sources for a display, a window, a game, text, a color bar, a browser page, an image, a webcam, and a media file
- A live program view, with move and resize on the selected source
- Desktop and microphone mixer
- Filters on a source, including a frame delay for sources that draw their own picture
- Editor, layout, and overlay pages. The overlay page saves a browser-source URL for an alert box
- Local recording, and a stream to a custom RTMP server
- Studio mode, which cuts the program scene over to the one you are editing

The layout page can leave a column for chat. That column is a place in the layout. It is not a connected chat client. Dual output is on the toolbar and stays off, because this build has one canvas.

## Installer

GitHub Actions builds an unsigned Windows installer when a version tag is pushed. The setup installs for the current user and includes the OBS 32.1.0 runtime, including the browser plugin used by alert boxes. It is not code-signed, so Windows SmartScreen warns the first time it runs. A local build of this version produced a 119 MB setup. The installed folder is larger, because that file is compressed.

The tag has to match `version` in `apps/desktop/src-tauri/tauri.conf.json`. For this build that version is `0.1.0`.

```bash
git tag v0.1.0
git push origin v0.1.0
```

The release is published on that tag. Running the Release workflow by hand, without a tag, builds the same installer and stores it as an Actions artifact.

To build the installer locally, fetch the runtime first, then:

```powershell
$env:RUSTLABS_BUNDLE = "1"
cd apps/desktop
npm run build:installer
```

The setup program is written to `target/release/bundle/nsis/`.

## Not in this build

Account login, sending one stream to several services, importing a scene collection, and macOS or Linux. [PLAN.md](PLAN.md) is the roadmap. A checkbox there is only ticked when that item is actually done.

## License

[GPL-3.0-or-later](LICENSE). libobs is GPL-2.0-or-later, so this app is GPL too.

## Setup (Windows)

Install Rust 1.92 or newer, Node.js, and 7-Zip. Tauri 2.13 does not build on older compilers. Then fetch the OBS 32.1.0 runtime.

```bash
scripts/fetch-obs.sh --with-browser
```

```powershell
./scripts/fetch-obs.ps1 -WithBrowser
```

`--with-browser` adds `obs-browser` and CEF from the official OBS 32.1.0 archive. Alert boxes need them. The headless runtime alone does not include them.

## Desktop

```bash
cd apps/desktop
npm install
npm run tauri dev
```

`npm install` is only needed the first time. The window opens on the editor. Scenes are stored in `%LOCALAPPDATA%\RustLabs\studio.json`. Logs for the current day are in `%LOCALAPPDATA%\RustLabs\logs`.

## Phase 0 spike

From the repo root, with ffmpeg on `PATH`:

```bash
cargo run -p obs-spike -- record --seconds 10
cargo run -p obs-spike -- encoders
cargo run -p obs-spike -- browser --url https://example.com
cargo run -p obs-spike -- windows
cargo run -p obs-spike -- game "Game Window Title"
```

`record` writes a 1080p60 x264 MP4. `encoders` checks that NVENC is available and records two seconds with it. `browser` needs the `--with-browser` runtime. `game` captures the first visible game window whose title, product, or executable contains the query. Launch the game first.

A local stream needs [MediaMTX](https://github.com/bluenviron/mediamtx) listening on port 1935:

```bash
cargo run -p obs-spike -- stream --sample target/spike-output/stream-sample.mp4
```
