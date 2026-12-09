# ADR 0001 — How RustLabs ships OBS

**Status:** accepted
**Date:** 2026-12-09

## Context

RustLabs calls libobs through `libobs-wrapper` 10.0.2 and `libobs-simple` 9.0.1. Both crates are ABI-pinned to OBS 32.1.0. This machine also has OBS Studio 33.0.1 installed. Those binaries are not interchangeable.

The headless archive from [libobs-builds](https://github.com/libobs-rs/libobs-builds) tag `obs-build-32.1.0` (`obs-build.7z`, sha256 `ddf0f46f5a62d42f23703859d6237789eb2b7e2131a019f408fb45d983eb4b75`) contains `obs.dll`, the core plugins, and `data/libobs`. It does not contain `obs-browser` or CEF. Alert boxes and widgets need that plugin.

`obs-browser.dll` from the official `OBS-Studio-32.1.0-Windows-x64.zip` (sha256 `7c742f250dc1355ca4a7ccfbcd07a1b63f53ea46f4e052bce2426d8d324ee90d`) imports `obs-frontend-api.dll`, Qt 6, and `libcef.dll`. The Windows loader does not search the plugin directory for those static imports.

## Decision

- Bundle OBS 32.1.0. Do not detect or load an installed OBS Studio.
- `scripts/fetch-obs.ps1` and `scripts/fetch-obs.sh` download the headless archive, check its hash, and extract it to `obs-dist/32.1.0`. That directory is gitignored.
- `--with-browser` also extracts `obs-browser`, CEF, locales, and `data/obs-plugins/obs-browser` from the official zip, then copies Qt 6 and `obs-frontend-api.dll` into the runtime root. `libcef.dll`, `chrome_elf.dll`, the pak/bin/dat files, and a `locales` junction sit next to the executable as well as in the plugin directory.
- `crates/obs-runtime/build.rs` hardlinks (or copies) those files beside the built executable and junctions the data directories. `RUSTLABS_OBS_ROOT` overrides the default path for tests.

## Consequences

- Every developer and CI job runs `scripts/fetch-obs --with-browser` before the first build. The OBS binaries are not in git.
- Upgrading libobs means upgrading the wrapper crates and the pinned runtime together.
- CEF makes the runtime hundreds of megabytes. The "installer under 150 MB" goal in PLAN.md section 2 cannot include the browser plugin. That target needs a new number once our own install size is measured.
- macOS is not covered. libobs-builds publishes a Windows archive for 32.1.0. The macOS job stays blocked until a matching framework exists.
