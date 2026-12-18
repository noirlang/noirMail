//! noirMail: an Apple Mail–faithful mail client in GPUI over its Rust
//! mail library.

// A GUI app: no console window on Windows.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod backend;
mod cache;
mod compose;
mod html;
mod mail_window;
mod message_window;
mod model;
mod photos;
mod prefs;
mod outgoing;
mod remote;
mod sealed;
mod settings;
mod setup;
mod tr;

use gpui_kit::{
    App, AppContext, Bounds, Point, TitlebarOptions, WindowBackgroundAppearance, WindowBounds,
    WindowDecorations, WindowOptions, px, size,
};

fn main() -> anyhow::Result<()> {
    env_logger::init();
    // noirMail keeps its own accounts, cache and keyring entries, apart from
    // any other mail client on the same machine.
    noirmail_core::platform::dirs::set_identity(noirmail_core::platform::dirs::Identity {
        directory: "noirmail",
        credential_service: "noirmail",
        keychain_service: "tr.noirlang.noirmail.credentials.v1",
    });
    let (backend, _events) = backend::Backend::start()?;
    gpui_kit::application()
        .with_assets(gpui_kit::assets::AllAssets)
        .run(move |cx: &mut App| {
            gpui_kit::init(cx);
            noir_ui::init(cx);
            photos::init(cx);
            prefs::init(cx);
            outgoing::init(cx);
            mail_window::bind_keys(cx);
            compose::bind_keys(cx);
            settings::bind_keys(cx);
            cx.set_global(backend);
            open_viewer(cx);
            cx.on_app_quit(|cx| {
                let backend = backend::Backend::global(cx);
                backend.shutdown()
            })
            .detach();
            cx.activate(true);
        });
    Ok(())
}

fn open_viewer(cx: &mut App) {
    let bounds = Bounds::centered(None, size(px(1320.), px(820.)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some(tr::APP_NAME.into()),
            appears_transparent: true,
            traffic_light_position: Some(Point::new(px(22.), px(24.))),
        }),
        window_decorations: Some(WindowDecorations::Client),
        window_background: WindowBackgroundAppearance::Transparent,
        window_min_size: Some(size(px(860.), px(480.))),
        app_id: Some("tr.noirlang.noirmail".into()),
        ..Default::default()
    };
    cx.open_window(options, |window, cx| {
        cx.new(|cx| mail_window::MailWindow::new(window, cx))
    })
    .detach();
}
