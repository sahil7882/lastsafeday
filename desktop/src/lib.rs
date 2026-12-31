//! The page of lastsafeday in its own window.
//!
//! The page shows text from documents, which can't be trusted. So the window never
//! goes to another address and reaches no other computer, and the page can't use any
//! of Tauri's commands: there is no capability file that allows one.

use std::path::{Path, PathBuf};
use tauri::webview::{DownloadEvent, NewWindowResponse, WebviewWindow, WebviewWindowBuilder};
use tauri::{App, Context, Url, WebviewUrl};

/// Edge sends a request while it still asks `on_navigation` if it may, so refusing
/// there is too late. The page needs no other computer: the server reads online.
///
/// The first line is what Tauri uses if nothing is given. These have to be the same
/// at every start, or a second window can't open while the first is there.
const ONLY_THIS_COMPUTER: &str = concat!(
    "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection ",
    "--no-proxy-server --host-resolver-rules=\"MAP * ~NOTFOUND , EXCLUDE 127.0.0.1\"",
);

/// The settings in `tauri.conf.json`, and the icon.
pub fn context() -> Context {
    tauri::generate_context!()
}

/// Shows the page at this address.
pub fn open(app: &App, address: &str) -> anyhow::Result<WebviewWindow> {
    let address: Url = address.parse()?;
    let own = address.origin();
    let window = WebviewWindowBuilder::new(app, "main", WebviewUrl::External(address))
        .title("lastsafeday")
        .inner_size(1200.0, 800.0)
        .min_inner_size(360.0, 480.0)
        .center()
        // Otherwise the window takes dropped files, and the page never gets them.
        .disable_drag_drop_handler()
        // It would keep what the user types, such as names of contracts.
        .general_autofill_enabled(false)
        .additional_browser_args(ONLY_THIS_COMPUTER)
        .on_navigation(move |to| to.origin() == own)
        .on_new_window(|_, _| NewWindowResponse::Deny)
        .on_download(|page, event| {
            let DownloadEvent::Requested { destination, .. } = event else {
                return true;
            };
            let wanted = plain(destination, Path::exists);
            let mut dialog = rfd::FileDialog::new().set_parent(&page.window());
            if let Some(folder) = wanted.parent() {
                dialog = dialog.set_directory(folder);
            }
            if let Some(name) = wanted.file_name() {
                dialog = dialog.set_file_name(name.to_string_lossy());
            }
            // Without a choice, nothing is saved.
            dialog.save_file().is_some_and(|chosen| {
                *destination = chosen;
                true
            })
        })
        .build()?;
    Ok(window)
}

/// The browser part adds " (1)" to a name that is taken. The user is asked anyway,
/// and may want to replace the old file.
fn plain(wanted: &Path, exists: impl Fn(&Path) -> bool) -> PathBuf {
    let shorter = || {
        let (name, number) = wanted.file_stem()?.to_str()?.rsplit_once(" (")?;
        let number = number.strip_suffix(')')?;
        if number.is_empty() || !number.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let end = wanted.extension()?.to_str()?;
        Some(wanted.with_file_name(format!("{name}.{end}"))).filter(|p| exists(p))
    };
    shorter().unwrap_or_else(|| wanted.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_number_that_was_added_is_removed() {
        let taken = |p: &Path| p == Path::new("d/deadlines.ics");
        for (name, expected) in [
            ("d/deadlines (1).ics", "d/deadlines.ics"),
            ("d/deadlines (12).ics", "d/deadlines.ics"),
            ("d/deadlines.ics", "d/deadlines.ics"),
            ("d/deadlines (old).ics", "d/deadlines (old).ics"),
            ("d/deadlines ().ics", "d/deadlines ().ics"),
            // No file has the shorter name, so the number belongs to this one.
            ("d/letter (1).txt", "d/letter (1).txt"),
        ] {
            assert_eq!(plain(Path::new(name), taken), Path::new(expected), "{name}");
        }
    }
}
