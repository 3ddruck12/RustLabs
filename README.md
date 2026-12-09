# RustLabs

A lightweight streaming studio. Rust owns the OBS engine. The desktop UI is Tauri and Angular, so the app stays out of the way of the game.

This repository follows [PLAN.md](PLAN.md). The product name is RustLabs. OBS and Streamlabs stay out of the name; scene collections from both can still be imported later.

## License

[GPL-3.0-or-later](LICENSE). libobs is GPL-2.0-or-later, so this app is GPL too.

## Setup (Windows)

Install Rust 1.92 or newer, Node.js, and 7-Zip. Tauri 2.13 does not build on older compilers. Then fetch the OBS 32.1.0 runtime. It is not committed.

```bash
scripts/fetch-obs.sh --with-browser
```

```powershell
./scripts/fetch-obs.ps1 -WithBrowser
```

`--with-browser` merges `obs-browser` and CEF from the official OBS 32.1.0 zip. The headless runtime from libobs-builds does not include them, and alert boxes need them.

## Desktop

```bash
cd apps/desktop
npm install
npm run tauri dev
```

The window opens with a display-capture preview over the black placeholder. `npm install` is only needed the first time.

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

