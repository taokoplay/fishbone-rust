//! FishBone (Rust rewrite) — GPUI Kit desktop entry point.
//!
//! The old Electron app stays untouched at `desktop-client/`; this binary is
//! the starting point of the new native client. Both read the same SQLite
//! database (`~/Library/Application Support/FishBone/fishbone.sqlite`).

mod app;
mod call_detail;
mod calls_page;
mod discovery_editor;
#[cfg(target_os = "macos")]
mod glass;
mod old_icons;
mod theme;
mod widgets;

use gpui_kit::component::TitleBar;
use gpui_kit::*;

fn main() {
    // `fishbone --mcp-stdio`: headless MCP server (newline JSON-RPC).
    if std::env::args().skip(1).any(|arg| arg == "--mcp-stdio") {
        std::process::exit(fishbone_core::mcp::run_stdio());
    }
    // `fishbone --mcp-http [port]`: headless streamable-HTTP MCP server.
    let args: Vec<String> = std::env::args().collect();
    if let Some(index) = args.iter().position(|arg| arg == "--mcp-http") {
        let port = args
            .get(index + 1)
            .and_then(|value| value.parse::<u16>().ok())
            .unwrap_or(47821);
        std::process::exit(fishbone_core::mcp::run_http(port));
    }
    if let Some(value) = args.iter().find_map(|arg| arg.strip_prefix("--mcp-http=")) {
        let port = value.parse::<u16>().unwrap_or(47821);
        std::process::exit(fishbone_core::mcp::run_http(port));
    }

    let application = gpui_kit::application().with_assets(gpui_kit::assets::AllAssets);

    application.run(move |cx| {
        gpui_kit::init(cx);

        // ⌘K on macOS / Ctrl+K elsewhere opens the in-app global search.
        let search_key = if cx.platform_info().is_mac() {
            "cmd-k"
        } else {
            "ctrl-k"
        };
        cx.bind_keys([KeyBinding::new(
            search_key,
            app::OpenGlobalSearch,
            Some("Fishbone"),
        )]);

        let mut options = WindowOptions {
            window_bounds: Some(WindowBounds::centered(None, size(px(1440.), px(940.)), cx)),
            window_min_size: Some(size(px(1120.), px(720.))),
            app_id: Some("com.fishbone.rust".into()),
            ..TitleBar::window_options()
        };
        // macOS: native vibrancy behind the window, like the old Electron app's
        // `vibrancy: 'sidebar'` + transparent window. Other platforms keep the
        // opaque layered backgrounds.
        if cfg!(target_os = "macos") {
            options.window_background = WindowBackgroundAppearance::Blurred;
        }

        gpui_kit::open_window(options, cx, |window, cx| {
            cx.new(|cx| app::FishboneApp::new(window, cx))
        })
        .detach_and_log_err(cx);

        cx.activate(true);
    });
}
