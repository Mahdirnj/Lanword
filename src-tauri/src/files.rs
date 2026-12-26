use crate::model::Result;
use std::{
    fs, io,
    path::{Path, PathBuf},
};

pub fn local_path(path: &Path) -> bool {
    #[cfg(windows)]
    {
        use std::path::{Component, Prefix};
        let Some(Component::Prefix(prefix)) = path.components().next() else {
            return false;
        };
        let drive = match prefix.kind() {
            Prefix::Disk(drive) | Prefix::VerbatimDisk(drive) if path.is_absolute() => drive,
            _ => return false,
        };
        let root = [u16::from(drive), u16::from(b':'), u16::from(b'\\'), 0];
        // Fixed, removable, optical and RAM drives are local. Network drives return 4.
        matches!(
            unsafe { windows_sys::Win32::Storage::FileSystem::GetDriveTypeW(root.as_ptr()) },
            2 | 3 | 5 | 6
        )
    }
    #[cfg(not(windows))]
    {
        path.is_absolute()
    }
}

pub fn local_directory(path: &Path, create: bool) -> Result<PathBuf> {
    if !local_path(path) {
        return Err("select a local folder".into());
    }
    if create && !path.try_exists()? {
        let ancestor = path
            .ancestors()
            .skip(1)
            .find(|parent| parent.is_dir())
            .ok_or("folder is unavailable")?;
        if !local_path(&ancestor.canonicalize()?) {
            return Err("select a local folder".into());
        }
        fs::create_dir_all(path)?;
    }
    let resolved = path.canonicalize()?;
    if !local_path(&resolved) || !resolved.is_dir() {
        return Err("select a local folder".into());
    }
    Ok(resolved)
}

pub fn safe_file_name(name: &str) -> String {
    let sanitized: String = name
        .chars()
        .map(|c| {
            if c.is_control() || r#"<>:"/\|?*"#.contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let trimmed = sanitized.trim_matches([' ', '.']);
    if trimmed.is_empty() {
        return "attachment".into();
    }
    let prefix = trimmed
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    let reserved = matches!(prefix.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || prefix
            .strip_prefix("COM")
            .or_else(|| prefix.strip_prefix("LPT"))
            .is_some_and(|number| {
                matches!(
                    number,
                    "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
                )
            });
    let name = if trimmed.chars().count() > 100 {
        let path = Path::new(trimmed);
        let stem: String = path
            .file_stem()
            .and_then(|part| part.to_str())
            .unwrap_or(trimmed)
            .chars()
            .take(82)
            .collect();
        let extension = path
            .extension()
            .and_then(|part| part.to_str())
            .map(|part| part.chars().take(16).collect::<String>());
        extension.map_or_else(|| stem.clone(), |extension| format!("{stem}.{extension}"))
    } else {
        trimmed.into()
    };
    if reserved { format!("_{name}") } else { name }
}

pub fn unused_file_name(directory: &Path, name: &str) -> io::Result<String> {
    fn vacant(path: &Path) -> io::Result<bool> {
        match fs::symlink_metadata(path) {
            Ok(_) => Ok(false),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(true),
            Err(error) => Err(error),
        }
    }

    if vacant(&directory.join(name))? {
        return Ok(name.into());
    }
    let path = Path::new(name);
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or(name);
    let extension = path
        .extension()
        .and_then(|s| s.to_str())
        .map_or(String::new(), |s| format!(".{s}"));
    for index in 2.. {
        let candidate = format!("{stem} ({index}){extension}");
        if vacant(&directory.join(&candidate))? {
            return Ok(candidate);
        }
    }
    unreachable!()
}

pub fn publish_file(source: &Path, target: &Path) -> io::Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Storage::FileSystem::{MOVEFILE_WRITE_THROUGH, MoveFileExW};
        let source: Vec<u16> = source.as_os_str().encode_wide().chain([0]).collect();
        let target: Vec<u16> = target.as_os_str().encode_wide().chain([0]).collect();
        // Without REPLACE_EXISTING this cannot overwrite an unrelated file.
        if unsafe { MoveFileExW(source.as_ptr(), target.as_ptr(), MOVEFILE_WRITE_THROUGH) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        fs::hard_link(source, target)?;
        fs::remove_file(source)
    }
}
