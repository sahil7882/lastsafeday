//! The user's API key for Claude. It spends money, so it is only ever in the
//! system's own password store or in an environment variable, and never in a
//! message, a page or a file.

use super::stand_in;
use anyhow::{Result, anyhow, ensure};
use std::sync::{Mutex, PoisonError};

/// Its own name: Claude Code would use ANTHROPIC_API_KEY, and then bill the API and
/// not the user's plan.
pub const VARIABLE: &str = "LASTSAFEDAY_ANTHROPIC_KEY";
const NAME: &str = "lastsafeday";
const USER: &str = "Anthropic API key";

/// What the store has, so that it is asked only once. Some systems ask the user
/// each time. None if it wasn't asked yet.
static KNOWN: Mutex<Option<Option<String>>> = Mutex::new(None);

/// The key from the environment comes first.
pub fn get() -> Option<String> {
    if let Some(key) = from_environment() {
        return Some(key);
    }
    let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    known
        .get_or_insert_with(|| {
            if stand_in().is_some() {
                return None;
            }
            store(|entry| entry.get_password()).ok()
        })
        .clone()
}

pub fn from_environment() -> Option<String> {
    let key = std::env::var(VARIABLE).ok()?;
    Some(key.trim().to_string()).filter(|k| !k.is_empty())
}

/// Finds typing mistakes, such as a password that was pasted instead.
pub fn check(typed: &str) -> Result<&str> {
    let key = typed.trim();
    let whole = key.len() > 20 && key.chars().all(|c| c.is_ascii_graphic());
    ensure!(
        key.starts_with("sk-ant-") && whole,
        "This isn't an API key from Anthropic. It starts with sk-ant-"
    );
    Ok(key)
}

pub fn save(key: &str) -> Result<()> {
    if stand_in().is_none() {
        let key = key.to_string();
        store(move |entry| entry.set_password(&key)).map_err(|_| {
            anyhow!("The system's password store can't be used. Set {VARIABLE} instead")
        })?;
    }
    *KNOWN.lock().unwrap_or_else(PoisonError::into_inner) = Some(Some(key.to_string()));
    Ok(())
}

pub fn remove() -> Result<()> {
    if stand_in().is_none() {
        match store(|entry| entry.delete_credential()) {
            Ok(()) | Err(keyring::Error::NoEntry) => {}
            Err(_) => return Err(anyhow!("The key can't be removed from the password store")),
        }
    }
    *KNOWN.lock().unwrap_or_else(PoisonError::into_inner) = Some(None);
    Ok(())
}

/// On its own thread, because on Linux the store can't be used from one that
/// serves pages.
fn store<T: Send + 'static>(
    work: impl FnOnce(&keyring::Entry) -> keyring::Result<T> + Send + 'static,
) -> keyring::Result<T> {
    let thread = std::thread::spawn(move || work(&keyring::Entry::new(NAME, USER)?));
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
        assert_eq!(check(&format!("  {MADE_UP}\n")).unwrap(), MADE_UP);
        for bad in [
            "",
            "sk-ant-",
            "my password",
            "sk-proj-abcdefghijklmnopqrst",
            "sk-ant-abc defghijklmnopqrstu",
        ] {
            let e = check(bad).unwrap_err().to_string();
            assert!(
                bad.is_empty() || bad == "sk-ant-" || !e.contains(bad),
                "{e}"
            );
        }
    }

    /// Run it by hand: cargo test --lib password_store -- --ignored
    #[test]
    #[ignore = "changes the password store of this computer"]
    fn the_password_store_keeps_a_key() {
        assert!(store(|e| e.get_password()).is_err(), "there is a real key");
        save("sk-ant-made-up").unwrap();
        assert_eq!(store(|e| e.get_password()).unwrap(), "sk-ant-made-up");
        remove().unwrap();
        assert!(store(|e| e.get_password()).is_err());
        // Removing nothing is fine.
        remove().unwrap();
    }
}
