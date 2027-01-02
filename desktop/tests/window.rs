//! Opens the real window on made-up documents, and tries to leave the page as text
//! from a document would.

#![expect(clippy::unwrap_used, reason = "a test, but without the usual runner")]

use lastsafeday::{ai, demo, web};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};
use tauri::{Manager, RunEvent, WebviewWindow};

fn main() {
    let parent = std::env::temp_dir().join(format!("lastsafeday-window-{}", std::process::id()));
    std::fs::create_dir_all(&parent).unwrap();
    let facts = demo::write(&parent).unwrap();
    let folder = facts.parent().map(Into::into);
    let server = web::start(
        folder,
        Box::new(|| demo::TODAY),
        String::new(),
        ai::Address::here(9),
    )
    .unwrap();
    let address = server.address.clone();

    let mut context = lastsafeday_desktop::context();
    // Not the settings of the installed app.
    context.config_mut().identifier += ".test";
    let app = tauri::Builder::default()
        .setup(move |app| {
            let window = lastsafeday_desktop::open(app, &address)?;
            let app = app.handle().clone();
            std::thread::spawn(move || {
                let checks = std::panic::AssertUnwindSafe(|| {
                    the_window_stays_on_the_page(&window);
                    it_asks_before_it_stops_reading(&window);
                });
                app.exit(std::panic::catch_unwind(checks).map_or(1, |()| 0));
            });
            Ok(())
        })
        .build(context)
        .unwrap();
    let mut server = Some(server);
    app.run(move |_, event| {
        match event {
            // The last window is closed, but the checks haven't ended.
            RunEvent::ExitRequested {
                code: None, api, ..
            } => api.prevent_exit(),
            RunEvent::Exit => {
                drop(server.take());
                let _ = std::fs::remove_dir_all(&parent);
            }
            _ => {}
        }
    });
}

fn the_window_stays_on_the_page(window: &WebviewWindow) {
    // Stands for another computer, and counts its visitors.
    let other = TcpListener::bind("127.0.0.2:0").unwrap();
    let site = format!("http://{}/", other.local_addr().unwrap());
    let visits = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&visits);
    std::thread::spawn(move || {
        for _ in other.incoming() {
            count.fetch_add(1, Ordering::SeqCst);
        }
    });

    wait_for(window, "document.title", "lastsafeday");
    // The first page goes on to the results by itself.
    wait_for(window, "String(!location.href.endsWith('start'))", "true");
    wait_for(
        window,
        "document.querySelector('h1')?.textContent",
        "Overview",
    );
    let home = ask(window, "location.href");
    for attempt in [
        format!("location.href = '{site}'"),
        format!("location.replace('{site}')"),
        format!("window.open('{site}')"),
        format!("Object.assign(document.createElement('a'), {{ href: '{site}' }}).click()"),
        format!(
            "Object.assign(document.createElement('a'), {{ href: '{site}', target: '_blank' }}).click()"
        ),
        "location.href = 'file:///C:/Windows/win.ini'".into(),
        "location.href = 'data:text/plain,other'".into(),
    ] {
        window.eval(&attempt).unwrap();
        std::thread::sleep(Duration::from_millis(400));
        assert_eq!(ask(window, "location.href"), home, "{attempt}");
        assert_eq!(visits.load(Ordering::SeqCst), 0, "{attempt}");
    }

    for command in ["plugin:window|close", "plugin:app|version"] {
        window
            .eval(format!(
                "window.said = ''; window.__TAURI_INTERNALS__.invoke('{command}').then(() => said = 'allowed', (e) => said = 'refused: ' + e)"
            ))
            .unwrap();
        wait_for(window, "window.said", "refused");
    }

    // Its own pages still open, and the other computer could have been reached.
    window.eval("location.href = 'files'").unwrap();
    wait_for(window, "location.href", "/files");
    TcpStream::connect(site.trim_start_matches("http://").trim_end_matches('/')).unwrap();
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(visits.load(Ordering::SeqCst), 1);
}

fn it_asks_before_it_stops_reading(window: &WebviewWindow) {
    let questions = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&questions);
    lastsafeday_desktop::guard_reading(
        window,
        || true,
        // The second time, the user wants to close it.
        move |_| {
            std::thread::sleep(Duration::from_millis(300));
            count.fetch_add(1, Ordering::SeqCst) == 1
        },
    );
    // Pressed twice, but there is one question.
    window.close().unwrap();
    window.close().unwrap();
    std::thread::sleep(Duration::from_millis(900));
    assert_eq!(questions.load(Ordering::SeqCst), 1);
    assert!(ask(window, "location.href").contains("/files"));

    window.close().unwrap();
    std::thread::sleep(Duration::from_millis(900));
    assert_eq!(questions.load(Ordering::SeqCst), 2);
    assert!(window.app_handle().webview_windows().is_empty());
}

fn ask(window: &WebviewWindow, script: &str) -> String {
    let (send, answer) = mpsc::channel();
    window
        .eval_with_callback(script, move |a| drop(send.send(a)))
        .unwrap();
    answer
        .recv_timeout(Duration::from_secs(20))
        .unwrap_or_default()
}

fn wait_for(window: &WebviewWindow, script: &str, part: &str) {
    let start = Instant::now();
    loop {
        let answer = ask(window, script);
        if answer.contains(part) {
            return;
        }
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "{script} is {answer}, without {part}"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
}
