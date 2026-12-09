mod preview;

use std::sync::Mutex;
use std::time::Duration;

use obs_runtime::{ObsRuntime, RuntimeConfig};
use preview::{CssRect, Placement, PreviewPopup};
use tauri::{AppHandle, Manager, State, WindowEvent};

struct AppState {
    runtime: ObsRuntime,
    owner: isize,
    preview: Mutex<PreviewPopup>,
}

#[tauri::command]
fn set_preview_bounds(
    app: AppHandle,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> Result<(), String> {
    let (tx, rx) = std::sync::mpsc::channel();
    let app_for_ui = app.clone();
    app.run_on_main_thread(move || {
        let _ = tx.send(place_bounds(&app_for_ui, x, y, width, height));
    })
    .map_err(|err| err.to_string())?;
    let placement = rx
        .recv_timeout(Duration::from_secs(2))
        .map_err(|_| "The preview window didn't respond.".to_string())??;
    push_preview(&app, placement)
}

pub fn run() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info,libobs=info".into()),
        )
        .init();

    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![set_preview_bounds])
        .setup(|app| {
            let runtime = ObsRuntime::start(RuntimeConfig::default())?;
            let window = app
                .get_webview_window("main")
                .ok_or("The main window is missing.")?;
            let owner = window.hwnd().map_err(|err| err.to_string())?;
            let owner = owner.0 as isize;
            let popup = PreviewPopup::create(owner)?;
            app.manage(AppState {
                runtime,
                owner,
                preview: Mutex::new(popup),
            });

            let handle = app.handle().clone();
            window.on_window_event(move |event| {
                if matches!(
                    event,
                    WindowEvent::Moved(_)
                        | WindowEvent::Resized(_)
                        | WindowEvent::ScaleFactorChanged { .. }
                        | WindowEvent::Focused(_)
                ) {
                    reapply(&handle);
                }
            });
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("RustLabs failed to start");
}

fn place_bounds(
    app: &AppHandle,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> Result<Placement, String> {
    let state = app.state::<AppState>();
    let window = app
        .get_webview_window("main")
        .ok_or("The main window is missing.")?;
    let scale = window.scale_factor().map_err(|err| err.to_string())?;
    let mut preview = state
        .preview
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    preview.set_css(CssRect {
        x,
        y,
        width,
        height,
    });
    Ok(preview.place(state.owner, scale))
}

fn reapply(app: &AppHandle) {
    let Ok(placement) = place_current(app) else {
        return;
    };
    if let Err(err) = push_preview(app, placement) {
        tracing::warn!(%err, "preview follow failed");
    }
}

fn place_current(app: &AppHandle) -> Result<Placement, String> {
    let state = app.state::<AppState>();
    let window = app
        .get_webview_window("main")
        .ok_or("The main window is missing.")?;
    let scale = window.scale_factor().map_err(|err| err.to_string())?;
    let mut preview = state
        .preview
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    Ok(preview.place(state.owner, scale))
}

fn push_preview(app: &AppHandle, placement: Placement) -> Result<(), String> {
    if !placement.changed {
        return Ok(());
    }
    let state: State<AppState> = app.state();
    state
        .runtime
        .update_preview(
            placement.hwnd,
            placement.width,
            placement.height,
            placement.visible,
        )
        .map_err(|err| err.to_string())
}
