//! Starts the page and shows it in a window. Closing the window ends both.

#![windows_subsystem = "windows"]

use lastsafeday::{ai, web};
use lastsafeday_desktop::{close_anyway, context, explain, guard_reading, open};
use tauri::{App, Manager};

fn main() {
    let result = tauri::Builder::default()
        // First, so that a second start shows the open window and does nothing else.
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(window) = app.get_webview_window("main") {
                // Only the look of it, so a problem doesn't matter.
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }))
        .setup(|app| {
            // Tauri would end the program without a word.
            if let Err(problem) = show(app) {
                explain(&problem);
                std::process::exit(1);
            }
            Ok(())
        })
        .run(context());
    if let Err(problem) = result {
        explain(&problem.into());
        std::process::exit(1);
    }
}

fn show(app: &App) -> anyhow::Result<()> {
    // Asked for each page, because the window can stay open past midnight.
    let today = Box::new(|| jiff::ZonedDateTime::now().date());
    let server = web::start(
        None,
        today,
        ai::DEFAULT_MODEL.into(),
        ai::Address::here(ai::PORT),
    )?;
    let window = open(app, &server.address)?;
    // The window keeps the server, so both end together.
    guard_reading(&window, move || server.is_reading(), close_anyway);
    Ok(())
}
