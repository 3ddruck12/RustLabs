# Streamlabs Desktop baseline

Machine: Intel i9-14900K, 64 GB RAM, NVIDIA GeForce RTX 5090 (driver 32.0.16.2140), Windows 11 25H2 build 26200. Streamlabs Desktop 1.18.3 at `C:\Program Files\Streamlabs OBS`.

This file is incomplete. The Phase 0 checkbox stays open until idle RAM is measured. Streaming CPU waits until there is a real stream to compare against.

| Measurement | Result | Notes |
| --- | --- | --- |
| Install size | 1,150,710,776 bytes (1.07 GiB) | Sum of files under the install directory. The plan's "~500 MB" figure is lower than this install. |
| Cold start to a main window | 5.3 s | `Start-Process` until `MainWindowHandle` was non-zero. |
| Idle RAM | not measured | The process tree was gone before the working set could be sampled. A second launch was not repeated. |
| Streaming CPU | deferred | Measure while the user is actually streaming. Do not start a stream to Twitch or YouTube for this. |

Our own numbers go in `docs/perf-results.md` after the app can preview and stream.
