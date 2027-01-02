//! Framyne — application entry point.
//!
//! `framyne` opens the desktop window. `framyne --selftest-connect=vnc://host:port` runs a
//! scripted connection through the same engine for the integration tests.

use framyne::app::{App, SessionInit, demo_scene};
use framyne::url;
use std::time::{Duration, Instant};

fn collect_args(args: &[String], prefix: &str) -> Vec<String> {
    args.iter()
        .filter_map(|a| a.strip_prefix(prefix).map(|s| s.to_string()))
        .collect()
}

fn fb_has_pixels(fb: &framyne::framebuffer::Framebuffer) -> bool {
    let n = fb.pixels.len();
    if n < 4 {
        return false;
    }
    let mut i = 0usize;
    while i + 2 < n {
        if fb.pixels[i] != 0 || fb.pixels[i + 1] != 0 || fb.pixels[i + 2] != 0 {
            return true;
        }
        i += 997;
    }
    false
}

/// Scripted connection check used by the integration tests: connects to one or more VNC servers
/// through the same engine the UI uses and prints one line per session.
fn selftest(args: &[String]) -> i32 {
    let urls = collect_args(args, "--selftest-connect=");
    let passwords = collect_args(args, "--password=");
    let names = collect_args(args, "--name=");
    let mut app = App::for_test();
    let started_at = Instant::now();
    for (i, raw) in urls.iter().enumerate() {
        let parsed = match url::parse(raw) {
            Ok(p) => p,
            Err(e) => {
                println!("invalid url={raw} error={}", e.message());
                return 2;
            }
        };
        let pw_arg = passwords.get(i).cloned();
        let name = names.get(i).cloned().unwrap_or_default();
        let remember = pw_arg.as_ref().map(|p| !p.is_empty()).unwrap_or(false);
        let initial = pw_arg.clone().filter(|p| !p.is_empty());
        let title = if name.is_empty() {
            parsed.display.clone()
        } else {
            name
        };
        app.start_session(SessionInit {
            host: parsed.host,
            port: parsed.port,
            url: parsed.canonical,
            display: parsed.display,
            title,
            password: pw_arg.unwrap_or_default(),
            remember,
            initial_password: initial,
        });
    }

    let deadline = started_at + Duration::from_secs(15);
    loop {
        app.drain_events();
        let mut done = true;
        for s in &app.sessions {
            match &s.status {
                framyne::app::Status::Connected { .. } => {
                    let fb = s.frame.lock().unwrap();
                    if !fb_has_pixels(&fb.fb) && started_at.elapsed() < Duration::from_secs(6) {
                        done = false;
                    }
                }
                framyne::app::Status::Connecting { .. } => done = false,
                _ => {}
            }
        }
        if done || Instant::now() > deadline {
            break;
        }
        std::thread::sleep(Duration::from_millis(4));
    }

    let elapsed_ms = started_at.elapsed().as_millis() as u64;
    let mut all_ok = true;
    for s in &app.sessions {
        match &s.status {
            framyne::app::Status::Connected { .. } => {
                let fb = s.frame.lock().unwrap();
                let px = if fb_has_pixels(&fb.fb) { "ok" } else { "empty" };
                println!(
                    "connected url={} size={}x{} pixels={} connect_ms={} server={}",
                    s.url, s.fb_w, s.fb_h, px, elapsed_ms, s.server_name
                );
                if px != "ok" {
                    all_ok = false;
                }
                if s.remember && !s.password.is_empty() {
                    match app.vault.lookup(&s.url) {
                        Ok(Some(saved)) if saved == s.password => {
                            println!("vault-ok url={}", s.url)
                        }
                        Ok(Some(_)) => {
                            all_ok = false;
                            println!("vault-mismatch url={}", s.url);
                        }
                        _ => {
                            all_ok = false;
                            println!("vault-missing url={}", s.url);
                        }
                    }
                }
            }
            framyne::app::Status::NeedPassword { error } => {
                all_ok = false;
                let detail = if s.prompt_error.is_empty() {
                    error.as_str()
                } else {
                    s.prompt_error.as_str()
                };
                println!("password-required url={} error={}", s.url, detail);
            }
            framyne::app::Status::Failed { message, .. } => {
                all_ok = false;
                println!("failed url={} error={}", s.url, message);
            }
            framyne::app::Status::Connecting { stage } => {
                all_ok = false;
                println!("timeout url={} stage={}", s.url, stage);
            }
        }
    }
    if all_ok { 0 } else { 1 }
}

fn scene_welcome(a: &mut App) {
    demo_scene("welcome", a);
}
fn scene_empty(a: &mut App) {
    demo_scene("empty", a);
}
fn scene_connecting(a: &mut App) {
    demo_scene("connecting", a);
}
fn scene_password(a: &mut App) {
    demo_scene("password", a);
}
fn scene_failed(a: &mut App) {
    demo_scene("failed", a);
}
fn scene_connected(a: &mut App) {
    demo_scene("connected", a);
}
fn scene_multi(a: &mut App) {
    demo_scene("multi", a);
}
fn scene_top_tabs(a: &mut App) {
    demo_scene("top-tabs", a);
}
fn scene_top_tabs_empty(a: &mut App) {
    demo_scene("top-tabs-empty", a);
}
fn scene_settings(a: &mut App) {
    demo_scene("settings", a);
}
fn scene_settings_appearance(a: &mut App) {
    demo_scene("settings-appearance", a);
}
fn scene_settings_layout(a: &mut App) {
    demo_scene("settings-layout", a);
}
fn scene_settings_shortcuts(a: &mut App) {
    demo_scene("settings-shortcuts", a);
}
fn scene_settings_about(a: &mut App) {
    demo_scene("settings-about", a);
}
fn scene_popped(a: &mut App) {
    demo_scene("popped", a);
}
fn scene_light(a: &mut App) {
    demo_scene("light", a);
}
fn scene_light_connected(a: &mut App) {
    demo_scene("light-connected", a);
}
fn scene_light_settings(a: &mut App) {
    demo_scene("light-settings", a);
}
fn scene_right(a: &mut App) {
    demo_scene("right", a);
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a.starts_with("--selftest-connect=")) {
        std::process::exit(selftest(&args));
    }
    if args.iter().any(|a| a == "-h" || a == "--help") {
        eprintln!(
            "Framyne — a fast, minimal VNC client\n\nUsage:\n  framyne [vnc://host[:port] ...]\n\nEach VNC URL opens a session on launch; without one the home screen opens."
        );
        return;
    }
    let mut urls = Vec::new();
    for arg in &args {
        if arg.starts_with('-') {
            continue;
        }
        if arg.to_ascii_lowercase().starts_with("vnc://") {
            if let Err(e) = url::parse(arg) {
                eprintln!("framyne: invalid VNC address {arg}: {}", e.message());
                std::process::exit(2);
            }
            urls.push(arg.clone());
        }
    }
    framyne::app::set_cli_urls(urls);
    let app = rune::App::new(rune::AppSpec::<App> {
        title: "Framyne".into(),
        size: (1180.0, 760.0),
        min_size: Some((900.0, 600.0)),
        init: App::boot,
        view: framyne::ui::view,
        scenes: &[
            ("welcome", scene_welcome),
            ("empty", scene_empty),
            ("connecting", scene_connecting),
            ("password", scene_password),
            ("failed", scene_failed),
            ("connected", scene_connected),
            ("multi", scene_multi),
            ("top-tabs", scene_top_tabs),
            ("top-tabs-empty", scene_top_tabs_empty),
            ("settings", scene_settings),
            ("settings-appearance", scene_settings_appearance),
            ("settings-layout", scene_settings_layout),
            ("settings-shortcuts", scene_settings_shortcuts),
            ("settings-about", scene_settings_about),
            ("popped", scene_popped),
            ("light", scene_light),
            ("light-connected", scene_light_connected),
            ("light-settings", scene_light_settings),
            ("right", scene_right),
        ],
        fonts: framyne::brand::FONTS,
        families: framyne::brand::FAMILIES,
        setup: Some(|s: &mut App, waker| s.set_waker(waker)),
        poll: Some(|s: &mut App, t: f64, tx: &mut rune::Tx| s.poll(t, tx)),
        on_key: Some(framyne::ui::global_key),
    })
    .on_frame_stage(framyne::app::after_frame_stage);
    app.run();
}
