//! Starts the page and shows it in a window. Closing the window ends both.

#![windows_subsystem = "windows"]

use lastsafeday::{ai, web};
use tauri::RunEvent;

fn main() -> anyhow::Result<()> {
    // Asked for each page, because the window can stay open past midnight.
    let today = Box::new(|| jiff::ZonedDateTime::now().date());
    let server = web::start(None, today, ai::DEFAULT_MODEL.into(), ai::PORT)?;
    let address = server.address.clone();
    let app = tauri::Builder::default()
        .setup(move |app| {
            lastsafeday_desktop::open(app, &address)?;
            Ok(())
        })
        .build(lastsafeday_desktop::context())?;
    let mut server = Some(server);
    app.run(move |_, event| {
        if let RunEvent::Exit = event {
            drop(server.take());
        }
    });
    Ok(())
}
