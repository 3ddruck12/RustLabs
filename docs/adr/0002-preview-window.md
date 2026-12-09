# ADR 0002 — Where the OBS preview is drawn

**Status:** accepted
**Date:** 2026-12-09

## Context

libobs draws its preview with `obs_display_create` into a native window handle. The RustLabs UI is a Tauri v2 window, and on Windows that window's document is a WebView2 view. WebView2 owns the window's client airspace. A `WS_CHILD` created as a sibling of the webview is covered by it, so the preview never appears.

The frontend can measure a placeholder element and send its CSS rectangle. Rust has to turn that rectangle into a window that OBS can draw into, and it has to follow resize, move, DPI, and minimize.

## Decision

- The preview is an owned `WS_POPUP` with `WS_EX_NOACTIVATE` and `WS_EX_TOOLWINDOW`. Its owner is the Tauri window, so it stays above that window and closes with it.
- The Angular shell renders an empty placeholder. On move, resize, and layout change it sends the placeholder's CSS bounds. Rust multiplies by `window.scale_factor()` and positions the popup with `ClientToScreen`.
- The popup is hidden when the main window is minimized or the placeholder has zero size.
- `ObsWindowHandle::new_from_handle` binds the OBS display to that HWND. All of those calls stay on the obs-runtime thread.
- If the owned popup cannot be kept aligned (airspace, DPI, or focus bugs we cannot fix), the fallback is to copy preview frames into a shared texture and draw them in a WebGL canvas. That path uses more CPU and is not the default.

## Consequences

- The preview is not a DOM element. Hit testing for move, resize, and crop has to be forwarded from the popup back to the editor, or the popup must be click-through while the webview handles transforms. Phase 2 decides which.
- DPI comes from the Tauri window scale factor, not from assuming 96 DPI.
- This spike is still open. The decision is recorded so the implementation does not start by embedding a child window under the webview.
