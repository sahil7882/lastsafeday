//! The user's API keys for online services. They spend money, so they are only ever
//! in the system's own password store or in an environment variable, and never in a
//! message, a page or a file.

use super::{Service, stand_in};
use anyhow::{Result, anyhow, ensure};
use std::collections::BTreeMap;
use std::sync::{Mutex, PoisonError};

const NAME: &str = "lastsafeday";

/// What the store has, so that it is asked only once for each service. Some systems
/// ask the user each time.
static KNOWN: Mutex<BTreeMap<&str, Option<String>>> = Mutex::new(BTreeMap::new());

/// The key from the environment comes first.
pub fn get(service: Service) -> Option<String> {
    if let Some(key) = from_environment(service) {
        return Some(key);
    }
    let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    known
        .entry(service.id())
        .or_insert_with(|| {
            if stand_in().is_some() {
                return None;
            }
            store(service, |entry| entry.get_password()).ok()
        })
        .clone()
}

pub fn from_environment(service: Service) -> Option<String> {
    let key = std::env::var(service.variable()).ok()?;
    Some(key.trim().to_string()).filter(|k| !k.is_empty())
}

/// Finds mistakes, such as a password that was pasted instead. A key of another
/// service must not be sent to this one.
pub fn check(service: Service, typed: &str) -> Result<&str> {
    let key = typed.trim();
    let start = service.key_start();
    let other = Service::ALL
        .into_iter()
        .find(|s| s.key_start().len() > start.len() && key.starts_with(s.key_start()));
    if let Some(other) = other {
        anyhow::bail!(
            "This is an API key from {}, not from {}",
            other.company(),
            service.company()
        );
    }
    let whole = key.len() > 20 && key.chars().all(|c| c.is_ascii_graphic());
    ensure!(
        key.starts_with(start) && whole,
        "This isn't an API key from {}{}",
        service.company(),
        if start.is_empty() {
            String::new()
        } else {
            format!(". It starts with {start}")
        }
    );
    Ok(key)
}

pub fn save(service: Service, key: &str) -> Result<()> {
    if stand_in().is_none() {
        let key = key.to_string();
        store(service, move |entry| entry.set_password(&key)).map_err(|_| {
            anyhow!(
                "The system's password store can't be used. Set {} instead",
                service.variable()
            )
        })?;
    }
    remember(service, Some(key.to_string()));
    Ok(())
}

pub fn remove(service: Service) -> Result<()> {
    if stand_in().is_none() {
        match store(service, |entry| entry.delete_credential()) {
            Ok(()) | Err(keyring::Error::NoEntry) => {}
            Err(_) => return Err(anyhow!("The key can't be removed from the password store")),
        }
    }
    remember(service, None);
    Ok(())
}

fn remember(service: Service, key: Option<String>) {
    let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    known.insert(service.id(), key);
}

/// On its own thread, because on Linux the store can't be used from one that
/// serves pages.
fn store<T: Send + 'static>(
    service: Service,
    work: impl FnOnce(&keyring::Entry) -> keyring::Result<T> + Send + 'static,
) -> keyring::Result<T> {
    let user = format!("{} API key", service.company());
    let thread = std::thread::spawn(move || work(&keyring::Entry::new(NAME, &user)?));
    thread
        .join()
        .unwrap_or_else(|_| Err(keyring::Error::NoEntry))
}

#[cfg(test)]
mod tests {
    use super::*;

    const MADE_UP: &str = concat!("sk-", "ant-api03-abcdefghijklmnop");

    #[test]
    fn only_something_like_a_key_is_accepted() {
        use Service::{Claude, Gemini, OpenAi};
        assert_eq!(check(Claude, &format!("  {MADE_UP}\n")).unwrap(), MADE_UP);
        for bad in [
            "",
            "sk-ant-",
            "my password",
            "sk-proj-abcdefghijklmnopqrst",
            "sk-ant-abc defghijklmnopqrstu",
        ] {
            let e = check(Claude, bad).unwrap_err().to_string();
            assert!(
                bad.is_empty() || bad == "sk-ant-" || !e.contains(bad),
                "{e}"
            );
        }
        assert!(check(OpenAi, "sk-proj-abcdefghijklmnopqrst").is_ok());
        assert!(check(OpenAi, "sk-short").is_err());
        // It would give the key to another company.
        let e = check(OpenAi, MADE_UP).unwrap_err().to_string();
        assert!(e.contains("from Anthropic, not from OpenAI"), "{e}");
        assert!(check(Gemini, "abc.defghijklmnopqrstuvwxyz").is_ok());
        assert!(check(Gemini, MADE_UP).is_err() && check(Gemini, "my password").is_err());
        assert!(check(Gemini, "sk-proj-abcdefghijklmnopqrst").is_err());
    }

    /// Run it by hand: cargo test --lib password_store -- --ignored
    #[test]
    #[ignore = "changes the password store of this computer"]
    fn the_password_store_keeps_a_key() {
        for service in Service::ALL {
            let stored = move || store(service, |e| e.get_password());
            assert!(stored().is_err(), "there is a real key");
        }
        for service in Service::ALL {
            save(service, service.id()).unwrap();
        }
        for service in Service::ALL {
            let stored = move || store(service, |e| e.get_password());
            assert_eq!(stored().unwrap(), service.id());
            remove(service).unwrap();
            assert!(stored().is_err());
            // Removing nothing is fine.
            remove(service).unwrap();
        }
    }
}
