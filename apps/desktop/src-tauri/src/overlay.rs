//! Local, loopback-only HTTP endpoint for OBS browser-source widgets.
//!
//! The timer page and its JSON endpoints use only the standard library plus
//! tiny_http, so the same code runs on Windows and Linux. Nothing binds to a
//! public interface.

use std::io::Cursor;

use tiny_http::{Header, Response, Server, StatusCode};

use crate::timer::TimerHub;

const TIMER_HTML: &str = r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>RustLabs Timer</title>
<style>
  :root {
    --rustlabs-color-text: #e6edf3;
    --rustlabs-color-accent: #84dc3d;
    --rustlabs-color-background: rgba(8, 12, 18, 0.78);
    --rustlabs-timer-radius: 999px;
    --rustlabs-timer-padding: 0 10px;
    --rustlabs-timer-background: rgba(132, 220, 61, 0.08);
  }
  * { box-sizing: border-box; }
  html, body { width: 100%; height: 100%; margin: 0; overflow: hidden; background: transparent; }
  body {
    display: grid;
    place-items: center;
    font-family: var(--rustlabs-font-family, Inter, "Segoe UI", sans-serif);
  }
  #pill {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    height: 34px;
    padding: var(--rustlabs-timer-padding);
    border: 1px solid var(--rustlabs-color-accent);
    border-radius: var(--rustlabs-timer-radius);
    background: var(--rustlabs-timer-background);
    color: var(--rustlabs-color-text);
    font-size: 13px;
    font-weight: 700;
    letter-spacing: 0.08em;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  #pill[hidden] { display: none; }
  #dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--rustlabs-color-accent);
    box-shadow: 0 0 10px var(--rustlabs-color-accent);
  }
  #pill.done #dot { background: #f2b84b; box-shadow: 0 0 10px #f2b84b; }
</style>
</head>
<body>
  <div id="pill" hidden>
    <span id="dot"></span>
    <span id="label">Starting soon</span>
    <strong id="time">00:00</strong>
  </div>
<script>
  const pill = document.getElementById('pill');
  const label = document.getElementById('label');
  const time = document.getElementById('time');

  function format(total) {
    const seconds = Math.max(0, Math.floor(total));
    const hours = Math.floor(seconds / 3600);
    const minutes = Math.floor((seconds % 3600) / 60);
    const rest = seconds % 60;
    const mm = String(minutes).padStart(2, '0');
    const ss = String(rest).padStart(2, '0');
    return hours > 0 ? `${hours}:${mm}:${ss}` : `${mm}:${ss}`;
  }

  async function tick() {
    try {
      const timer = await fetch('/api/timer', { cache: 'no-store' }).then((r) => r.json());
      if (timer.mode === 'countdown') {
        pill.hidden = false;
        pill.classList.toggle('done', !timer.running);
        label.textContent = timer.label || 'Starting soon';
        time.textContent = format(timer.remainingSeconds);
      } else {
        pill.hidden = true;
      }
    } catch {}
  }

  async function loadTheme() {
    try {
      const variables = await fetch('/api/theme', { cache: 'no-store' }).then((r) => r.json());
      for (const [name, value] of variables) {
        document.documentElement.style.setProperty(name, value);
      }
    } catch {}
  }

  loadTheme();
  tick();
  setInterval(tick, 500);
  setInterval(loadTheme, 5000);
</script>
</body>
</html>
"#;

pub struct OverlayServer {
    pub url: String,
}

pub fn start(timer: TimerHub) -> std::io::Result<OverlayServer> {
    let server =
        Server::http(("127.0.0.1", 0)).map_err(|err| std::io::Error::other(err.to_string()))?;
    let port = server
        .server_addr()
        .to_ip()
        .ok_or_else(|| std::io::Error::other("overlay server did not get an IP address"))?
        .port();

    std::thread::Builder::new()
        .name("timer-overlay".into())
        .spawn(move || {
            for request in server.incoming_requests() {
                let path = request.url().split('?').next().unwrap_or("/");
                let response = match path {
                    "/" | "/timer" | "/timer.html" => html_response(TIMER_HTML),
                    "/api/timer" => json_response(
                        serde_json::to_string(&timer.snapshot())
                            .unwrap_or_else(|_| "{}".to_string()),
                    ),
                    "/api/theme" => json_response(
                        serde_json::to_string(&current_theme_variables())
                            .unwrap_or_else(|_| "[]".to_string()),
                    ),
                    _ => Response::from_string("not found")
                        .with_status_code(StatusCode(404))
                        .with_header(content_type("text/plain; charset=utf-8")),
                };
                let _ = request.respond(response);
            }
        })?;

    Ok(OverlayServer {
        url: format!("http://127.0.0.1:{port}/timer"),
    })
}

fn html_response(body: &str) -> Response<Cursor<Vec<u8>>> {
    Response::from_string(body.to_string()).with_header(content_type("text/html; charset=utf-8"))
}

fn json_response(body: String) -> Response<Cursor<Vec<u8>>> {
    Response::from_string(body).with_header(content_type("application/json; charset=utf-8"))
}

fn content_type(value: &str) -> Header {
    Header::from_bytes(&b"Content-Type"[..], value.as_bytes()).expect("valid header")
}

fn current_theme_variables() -> Vec<(String, String)> {
    let store = rustlabs_design::ThemeStore::new(obs_runtime::data_dir().join("themes"));
    let active = std::fs::read_to_string(obs_runtime::data_dir().join("active-theme.txt"))
        .ok()
        .map(|name| name.trim().to_string())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "Neon Mint".to_string());
    store
        .resolve(&active)
        .or_else(|_| store.resolve("Neon Mint"))
        .map(|theme| theme.css_variables_for(&["timer", "alert", "dock"]))
        .unwrap_or_default()
}
