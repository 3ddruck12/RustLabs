# RustLabs

A Windows and Linux streaming studio. The OBS engine runs in Rust, and the desktop UI is a small Tauri and Angular shell, so the app stays out of the way of the game.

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
- Local recording, and streaming to custom RTMP/RTMPS, SRT or RIST targets (SRT/RIST supports H.264/HEVC + AAC/Opus)
- Encoder, preset, bitrate, audio bitrate, keyframe, recording format and resolution/FPS settings
- Recording codec choice: H.264, HEVC or AV1 video and AAC or Opus audio
- Replay buffer with a configurable duration and `Ctrl+Alt+C` to save the last moments
- Upload bandwidth test and auto-configure; MKV recordings remux to MP4 on stop when ffmpeg is present
- Stats panel with FPS, CPU, bitrate, render lag and dropped frames
- Stream key stored in the OS keychain
- Studio mode, which cuts the program scene over to the one you are editing
- Scene rename and reorder, plus transform snapping to the canvas edges and center
- Native OBS scene groups: group the visual sources and ungroup them again
- Cut, fade and stinger scene transitions
- Global shortcuts for scenes 1–9, microphone mute, recording and streaming
- Starting Soon countdown, a themed timer browser source, and an optional music source
- A read-only chat dock for Twitch (anonymous IRC) and YouTube (Data API key)
- Profiles for stream/recording/output settings and custom dock panels for any http(s) URL
- OBS scene collection import with source mapping and a report of skipped items
- Theme tokens for the timer, alerts, and docks, stored as declarative JSON
- A stream summary with duration, dropped frames, output frames, and the recording path
- A Linux virtual camera through v4l2loopback, when the kernel module is loaded

The layout page can leave a column for chat. The dock connects to Twitch or YouTube chat. Dual output is on the toolbar and stays off, because this build has one canvas.

## Installer

GitHub Actions builds an unsigned Windows installer when a version tag is pushed, plus a Debian package and an AppImage for Linux. The Windows setup installs for the current user and includes the OBS 32.1.0 runtime, including the browser plugin used by alert boxes. It is not code-signed, so Windows SmartScreen warns the first time it runs. A local build of this version produced a 119 MB setup. The installed folder is larger, because that file is compressed.

The tag has to match `version` in `apps/desktop/src-tauri/tauri.conf.json`. For this build that version is `0.2.8`.

```bash
git tag v0.2.8
git push origin v0.2.8
```

The release is published on that tag. Running the Release workflow by hand, without a tag, builds the same packages and stores them as Actions artifacts.

To build the installer locally, fetch the runtime first, then:

```powershell
$env:RUSTLABS_BUNDLE = "1"
cd apps/desktop
npm run build:installer
```

The setup program is written to `target/release/bundle/nsis/`.

On Linux:

```bash
scripts/fetch-obs.sh --linux
cd apps/desktop
npm run build:linux
```

The packages are written to `target/release/bundle/deb/` and `target/release/bundle/appimage/`.

## Not in this build

Account login, sending one stream to several services, and macOS are not in this build. Linux uses X11/XWayland by default; native Wayland capture is experimental. [PLAN.md](PLAN.md) is the roadmap. A checkbox there is only ticked when that item is actually done.

## Related projects

- [OBS-Studio-Rust](https://github.com/obs-rust/obs-studio) — independent Rust/C++ hybrid fork of OBS Studio that keeps the `libobs` C ABI. RustLabs currently bundles OBS 32.1.0 and does not depend on it; it is tracked as a related project after upstream issue [#3](https://github.com/JaredScar/RustLabs/issues/3).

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

## Setup (Linux)

RustLabs bundles the official OBS 32.1.0 Ubuntu 24.04 package. Install the Tauri build dependencies and the libraries the OBS runtime loads, then fetch the engine:

```bash
sudo apt-get update
sudo apt-get install -y build-essential pkg-config libssl-dev \
  libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev \
  librsvg2-dev patchelf libxdo-dev libglib2.0-dev \
  libasound2t64 libatk-bridge2.0-0t64 libatk1.0-0t64 libatspi2.0-0t64 \
  libavcodec60 libavdevice60 libavformat60 libavutil58 libcups2t64 \
  libcurl4t64 libdbus-1-3 libdrm2 libegl1 libexpat1 libfontconfig1 \
  libfreetype6 libgbm1 libglib2.0-0t64 libglx0 libjansson4 \
  libluajit-5.1-2 libmbedcrypto7t64 libmbedtls14t64 libmbedx509-1t64 \
  libnspr4 libnss3 libopengl0 libpci3 libpipewire-0.3-0t64 libpulse0 \
  libpython3.12t64 libqrcodegencpp1 libqt6core6t64 libqt6dbus6t64 \
  libqt6gui6t64 libqt6network6t64 libqt6svg6 libqt6widgets6t64 \
  libqt6xml6t64 librist4 libspeexdsp1 libsrt1.5-openssl libswresample4 \
  libswscale7 libudev1 libuuid1 libv4l-0t64 libva-drm2 libva2 libvpl2 \
  libwayland-client0 libwayland-egl1 libx11-6 libx11-xcb1 libx264-164 \
  libxcb-composite0 libxcb-randr0 libxcb-shm0 libxcb-xfixes0 \
  libxcb-xinerama0 libxcb1 libxcomposite1 libxdamage1 libxext6 \
  libxfixes3 libxkbcommon0 libxrandr2 zlib1g

export LIBOBS_PATH="$PWD/obs-dist/32.1.0/lib/x86_64-linux-gnu"
scripts/fetch-obs.sh --linux
```

The runtime package already includes `obs-browser` and CEF.

The Linux desktop defaults to X11, including XWayland on a Wayland session. That keeps the native preview and XComposite window capture working. To use the PipeWire screen/window picker instead, start with `RUSTLABS_LINUX_BACKEND=wayland`; the native preview is unavailable in that mode. Game capture is mapped to window capture because OBS has no process-hook game capture on Linux.

The virtual camera needs the optional `v4l2loopback` kernel module:

```bash
sudo modprobe v4l2loopback exclusive_caps=1 card_label="RustLabs Camera"
```

Choose the device under Settings → Video and start the camera there. Other apps see it as a normal webcam.

## Desktop

```bash
cd apps/desktop
npm install
npm run tauri dev
```

`npm install` is only needed the first time. The window opens on the editor. Scenes are stored in `%LOCALAPPDATA%\RustLabs\studio.json` on Windows and `~/.local/share/RustLabs/studio.json` on Linux. Logs for the current day sit next to that file in `logs`.

The TypeScript command bindings live in `apps/desktop/src/app/bindings.ts` and are generated from the Rust commands. After changing a Tauri command signature, run `npm run bindings` in `apps/desktop`. CI regenerates the file and fails if it differs from the committed one.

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
