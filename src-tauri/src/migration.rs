use crate::{local_test::LocalTest, model::Result};
use rusqlite::{Connection, OpenFlags, backup::Backup};
use std::{fs, path::Path, time::Duration};

pub fn import(root: &Path, test: Option<LocalTest>) -> Result<()> {
    if !root.ends_with("com.mahdi-pc.lanword") {
        return Ok(());
    }
    let mut old = root.with_file_name("com.mahdi-pc.lan-messenger");
    let mut new = root.to_owned();
    if let Some(test) = test {
        let suffix = Path::new("local-test").join(test.label());
        old.push(&suffix);
        new.push(suffix);
    }
    copy_profile(&old, &new)
}

fn copy_profile(old: &Path, new: &Path) -> Result<()> {
    let source = old.join("lanword.sqlite3");
    let target = new.join("lanword.sqlite3");
    if target.try_exists()? || !source.try_exists()? {
        return Ok(());
    }
    fs::create_dir_all(new)?;
    let source = Connection::open_with_flags(source, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    // Publish the database last so an interrupted copy can be retried.
    let staging = new.join("import.sqlite3");
    let mut db = Connection::open(&staging)?;
    Backup::new(&source, &mut db)?.run_to_completion(128, Duration::from_millis(10), None)?;
    db.execute_batch("PRAGMA journal_mode=DELETE;")?;
    for folder in ["files", "Downloads"] {
        if !old.join(folder).try_exists()? {
            continue;
        }
        let destination = new.join(folder);
        fs::create_dir_all(&destination)?;
        for entry in fs::read_dir(old.join(folder))? {
            let entry = entry?;
            if entry.file_type()?.is_file() {
                let path = destination.join(entry.file_name());
                if !path.try_exists()? {
                    let temporary = new.join("import-file.tmp");
                    fs::copy(entry.path(), &temporary)?;
                    fs::OpenOptions::new()
                        .write(true)
                        .open(&temporary)?
                        .sync_all()?;
                    fs::rename(temporary, path)?;
                }
            }
        }
    }
    let downloads = old.join("Downloads");
    if downloads.is_dir() {
        let previous = downloads.canonicalize()?;
        let current = new.join("Downloads").canonicalize()?;
        db.execute(
            "UPDATE received_files SET directory=?1 WHERE directory IN (?2,?3)",
            rusqlite::params![
                current.to_string_lossy(),
                previous.to_string_lossy(),
                downloads.to_string_lossy()
            ],
        )?;
    }
    drop(db);
    fs::rename(staging, target)?;
    Ok(())
}

#[test]
fn import_once_with_live_wal() {
    let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
    let old = dir.join("old");
    let new = dir.join("new");
    let source = crate::storage::Store::open(old.clone()).unwrap();
    source.put("identity", &[3; 64]).unwrap();
    fs::write(old.join("files/sent-test"), b"file").unwrap();
    let downloads = old.join("Downloads");
    fs::create_dir(&downloads).unwrap();
    fs::write(downloads.join("report.txt"), b"report").unwrap();
    let id = uuid::Uuid::new_v4();
    source
        .connection
        .execute(
            "INSERT INTO received_files VALUES('peer', ?1, ?2, 'report.txt')",
            rusqlite::params![id, downloads.canonicalize().unwrap().to_string_lossy()],
        )
        .unwrap();
    copy_profile(&old, &new).unwrap();
    let dest = crate::storage::Store::open(new.clone()).unwrap();
    assert_eq!(dest.config("identity").unwrap(), Some(vec![3; 64]));
    assert_eq!(fs::read(new.join("files/sent-test")).unwrap(), b"file");
    let report = dest.attachment_path("peer", id, false).unwrap();
    assert!(report.starts_with(new.canonicalize().unwrap()));
    assert_eq!(fs::read(report).unwrap(), b"report");
    dest.put("identity", &[4; 64]).unwrap();
    copy_profile(&old, &new).unwrap();
    assert_eq!(dest.config("identity").unwrap(), Some(vec![4; 64]));
    drop((source, dest));
    fs::remove_dir_all(dir).unwrap();
}
