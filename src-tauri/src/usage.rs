use crate::{model::Result, network::Lanword};
use serde::Serialize;
use std::{
    fs::{self, File},
    io::Read,
    path::Path,
    sync::Arc,
};

#[derive(Default, Serialize)]
pub struct Usage {
    database: u64,
    attachments: u64,
    received: u64,
    cache: u64,
    freed: u64,
    skipped: u32,
}

fn regular(path: &Path) -> bool {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return false;
    };
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return false;
        }
    }
    meta.is_file() || meta.is_dir()
}

fn identical(copy: &Path, original: &Path) -> Result<bool> {
    if !regular(original) || !original.is_file() {
        return Ok(false);
    }
    let mut a = File::open(copy)?;
    let mut b = File::open(original)?;
    if a.metadata()?.len() != b.metadata()?.len() {
        return Ok(false);
    }
    let mut left = [0; 32768];
    let mut right = [0; 32768];
    loop {
        let n = a.read(&mut left)?;
        if n == 0 {
            return Ok(b.read(&mut right)? == 0);
        }
        b.read_exact(&mut right[..n])?;
        if left[..n] != right[..n] {
            return Ok(false);
        }
    }
}

fn scan(root: &Path, clean: bool) -> Result<Usage> {
    let mut usage = Usage::default();
    for suffix in ["", "-wal", "-shm"] {
        let path = root.join(format!("lanword.sqlite3{suffix}"));
        if regular(&path) {
            usage.database += path.metadata()?.len();
        }
    }
    let files = root.join("files");
    if !regular(&files) {
        return Err("Attachment directory unavailable".into());
    }
    for entry in fs::read_dir(&files)? {
        let path = entry?.path();
        if regular(&path) && path.is_file() {
            usage.attachments += path.metadata()?.len();
        }
    }
    let opened = root.join("opened");
    if !regular(&opened) {
        return Ok(usage);
    }
    for folder in fs::read_dir(opened)? {
        let folder = folder?;
        let dir = folder.path();
        if !regular(&dir) || !dir.is_dir() {
            continue;
        }
        let name = folder.file_name();
        let key = name.to_string_lossy();
        if !key.starts_with("sent-") && !key.starts_with("received-") {
            continue;
        }
        let original = files.join(&name);
        for entry in fs::read_dir(&dir)? {
            let path = entry?.path();
            if !regular(&path) || !path.is_file() {
                continue;
            }
            let size = path.metadata()?.len();
            if clean
                && path
                    .extension()
                    .is_none_or(|ext| !ext.eq_ignore_ascii_case("part"))
                && identical(&path, &original).unwrap_or(false)
                && fs::remove_file(&path).is_ok()
            {
                usage.freed += size;
            } else {
                usage.cache += size;
                if clean {
                    usage.skipped += 1;
                }
            }
        }
    }
    Ok(usage)
}

#[tauri::command]
pub async fn storage_usage(
    state: tauri::State<'_, Arc<Lanword>>,
    clean: bool,
) -> std::result::Result<Usage, String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || -> Result<Usage>{
        let (root,received)={
            let store=state.store.lock().unwrap();
            let received=store.connection.query_row(
                "SELECT coalesce(sum(json_extract(m.file,'$.size')),0) FROM received_files r JOIN messages m
                ON m.peer=r.peer AND m.id=r.id WHERE m.outgoing=0 AND m.transfer='complete' AND r.name IS NOT NULL",[],|row|row.get(0))?;
            (store.root.clone(),received)
        };
        let mut usage=scan(&root,clean)?;
        usage.received=received;
        Ok(usage)
    }).await.map_err(|e|e.to_string())?.map_err(|e|e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cleanup_preserves_edits_missing_originals_and_transfers() {
        let root = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        let cache = root.join("opened/sent-test");
        fs::create_dir_all(&cache).unwrap();
        fs::create_dir_all(root.join("files")).unwrap();
        fs::write(root.join("files/sent-test"), "source").unwrap();
        fs::write(root.join("files/upload.part"), "pending").unwrap();
        fs::write(cache.join("copy.txt"), "source").unwrap();
        fs::write(cache.join("edit.txt"), "edited").unwrap();
        assert_eq!(scan(&root, false).unwrap().cache, 12);
        assert_eq!(scan(&root, true).unwrap().freed, 6);
        assert_eq!(fs::read(cache.join("edit.txt")).unwrap(), b"edited");
        fs::rename(root.join("files/sent-test"), root.join("files/saved")).unwrap();
        assert_eq!(scan(&root, true).unwrap().skipped, 1);
        assert!(root.join("files/upload.part").exists());
        fs::remove_dir_all(root).unwrap();
    }
}
