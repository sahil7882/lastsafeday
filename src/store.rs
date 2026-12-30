//! Saves files, and small JSON files with what the user typed, kept next to the results.

use anyhow::{Context, Result};
use serde::{Serialize, de::DeserializeOwned};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

pub fn path(folder: &Path, name: &str) -> PathBuf {
    folder.join("lastsafeday").join(name)
}

/// An empty list if nothing was saved yet.
pub fn load<T: DeserializeOwned>(folder: &Path, name: &str) -> Result<Vec<T>> {
    let p = path(folder, name);
    if !p.exists() {
        return Ok(vec![]);
    }
    let text =
        std::fs::read_to_string(&p).with_context(|| format!("can't read {}", p.display()))?;
    serde_json::from_str(&text).with_context(|| format!("{} is damaged", p.display()))
}

pub fn save<T: Serialize>(folder: &Path, name: &str, all: &[T]) -> Result<()> {
    let p = path(folder, name);
    std::fs::create_dir_all(p.parent().context("no parent folder")?)?;
    replace(&p, &serde_json::to_string_pretty(all)?)
}

/// Tells apart files that are written at the same time.
static NEXT: AtomicUsize = AtomicUsize::new(0);

/// Writes a whole file, or changes nothing. The text goes into a new file first, which
/// then takes the place of the old one. So a program that is stopped, or a full disk,
/// never leaves half a file.
pub fn replace(path: &Path, text: &str) -> Result<()> {
    /// Another program can have the file open for a moment, such as a virus scanner.
    const TRIES: u32 = 10;
    // A link stays, and what it leads to is replaced.
    let real = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let old = std::fs::metadata(&real).ok();
    let name = real.file_name().context("no file name")?.to_string_lossy();
    let number = NEXT.fetch_add(1, Ordering::Relaxed);
    // Hidden, so that it's never taken for a document.
    let new = real.with_file_name(format!(".{name}.{}-{number}.new", std::process::id()));
    let write = || -> std::io::Result<()> {
        if old.as_ref().is_some_and(|m| m.permissions().readonly()) {
            return Err(std::io::ErrorKind::PermissionDenied.into());
        }
        let mut file = std::fs::File::create_new(&new)?;
        if let Some(old) = &old
            && old.is_file()
        {
            file.set_permissions(old.permissions())?;
        }
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        drop(file);
        let mut tries = 1;
        while let Err(e) = std::fs::rename(&new, &real) {
            if tries == TRIES {
                return Err(e);
            }
            tries += 1;
            std::thread::sleep(Duration::from_millis(30));
        }
        Ok(())
    };
    write().map_err(|e| {
        let _ = std::fs::remove_file(&new);
        anyhow::Error::new(e).context(format!("can't write {}", path.display()))
    })
}

/// Saves a new file in the folder, complete or not at all. Fails with `AlreadyExists` if
/// there is one with this name.
pub fn create(folder: &Path, name: &str, bytes: &[u8]) -> std::io::Result<()> {
    // Not next to the documents, so that half of one is never taken for a document.
    let own = folder.join("lastsafeday");
    std::fs::create_dir_all(&own)?;
    remove_interrupted(&own);
    let number = NEXT.fetch_add(1, Ordering::Relaxed);
    let new = own.join(format!("{UNFINISHED}{}-{number}", std::process::id()));
    let path = folder.join(name);
    let write = || {
        let mut file = std::fs::File::create_new(&new)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        // A second name for the same file. Unlike a new name, it never replaces a file.
        match std::fs::hard_link(&new, &path) {
            Err(e) if e.kind() != ErrorKind::AlreadyExists => {
                // Some drives, such as USB sticks, can't do that.
                if path.symlink_metadata().is_ok() {
                    return Err(ErrorKind::AlreadyExists.into());
                }
                std::fs::rename(&new, &path)
            }
            linked => linked,
        }
    };
    let result = write();
    let _ = std::fs::remove_file(&new);
    result
}

const UNFINISHED: &str = "adding-";

/// Documents that were being added when the program was stopped. Another program can
/// be adding one right now, so only old ones.
fn remove_interrupted(own: &Path) {
    const DAY: Duration = Duration::from_secs(24 * 60 * 60);
    for entry in std::fs::read_dir(own).into_iter().flatten().flatten() {
        let ours = entry.file_name().to_string_lossy().starts_with(UNFINISHED);
        let time = entry.metadata().and_then(|m| m.modified()).ok();
        if ours
            && time
                .and_then(|t| t.elapsed().ok())
                .is_some_and(|age| age > DAY)
        {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let p =
            std::env::temp_dir().join(format!("lastsafeday-store-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    /// Being stopped in the middle leaves what someone else would see at that moment.
    #[test]
    fn a_file_is_complete_at_every_moment() {
        let folder = folder("complete");
        let file = folder.join("answers.json");
        let texts = ["a".repeat(2_000_000), "b".repeat(1_000_000)];
        replace(&file, &texts[0]).unwrap();
        let writer = {
            let (file, texts) = (file.clone(), texts.clone());
            std::thread::spawn(move || {
                for i in 0..100 {
                    replace(&file, &texts[i % 2]).unwrap();
                }
            })
        };
        while !writer.is_finished() {
            // Windows can refuse to open it while it is replaced.
            if let Ok(seen) = std::fs::read_to_string(&file) {
                assert!(texts.contains(&seen), "{} bytes", seen.len());
            }
        }
        writer.join().unwrap();
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn if_it_cannot_be_saved_nothing_is_left_behind() {
        let folder = folder("failed");
        let file = folder.join("answers.json");
        std::fs::create_dir(&file).unwrap();
        let e = replace(&file, "new").unwrap_err().to_string();
        assert!(e.contains("can't write"), "{e}");
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_new_document_is_complete_as_soon_as_it_is_there() {
        let folder = folder("create");
        let bytes = vec![b'x'; 3_000_000];
        let writer = {
            let (folder, bytes) = (folder.clone(), bytes.clone());
            std::thread::spawn(move || {
                for i in 0..40 {
                    create(&folder, &format!("{i}.txt"), &bytes).unwrap();
                }
            })
        };
        let mut seen = 0;
        while seen < 40 {
            let done = writer.is_finished();
            match std::fs::metadata(folder.join(format!("{seen}.txt"))) {
                Ok(m) => {
                    assert_eq!(m.len(), 3_000_000, "{seen}.txt");
                    seen += 1;
                }
                Err(_) => assert!(!done, "{seen}.txt is missing"),
            }
        }
        writer.join().unwrap();
        // Never in place of another one, and nothing is left behind.
        let e = create(&folder, "1.txt", b"new").unwrap_err();
        assert_eq!(e.kind(), ErrorKind::AlreadyExists);
        assert_eq!(std::fs::read(folder.join("1.txt")).unwrap(), bytes);
        assert!(create(&folder, "no/such/folder.txt", b"new").is_err());
        let own = folder.join("lastsafeday");
        assert_eq!(std::fs::read_dir(&own).unwrap().count(), 0);

        // What an interrupted one left is removed the next day, and nothing else.
        let old = std::time::SystemTime::now() - Duration::from_secs(2 * 24 * 60 * 60);
        for (name, time) in [
            ("adding-1-1", Some(old)),
            ("adding-2-2", None),
            ("answers.json", Some(old)),
        ] {
            let file = std::fs::File::create(own.join(name)).unwrap();
            if let Some(time) = time {
                file.set_modified(time).unwrap();
            }
        }
        create(&folder, "last.txt", b"x").unwrap();
        let mut left: Vec<_> = std::fs::read_dir(&own)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        left.sort();
        assert_eq!(left, ["adding-2-2", "answers.json"]);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_link_and_who_may_read_the_file_stay() {
        use std::os::unix::fs::PermissionsExt;
        let folder = folder("unix");
        let (file, link) = (folder.join("real.json"), folder.join("link.json"));
        std::fs::write(&file, "old").unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
        std::os::unix::fs::symlink(&file, &link).unwrap();
        replace(&link, "new").unwrap();
        assert!(link.is_symlink());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "new");
        let mode = std::fs::metadata(&file).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
