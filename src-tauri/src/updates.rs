use reqwest::StatusCode;
use semver::Version;
use serde::{Deserialize, Serialize};
use std::time::Duration;

const API: &str = "https://api.github.com/repos/Mahdirnj/Lanword/releases/latest";
const RELEASES: &str = "https://github.com/Mahdirnj/Lanword/releases";

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    browser_download_url: String,
    state: String,
}

#[derive(Serialize)]
pub struct Update {
    current: String,
    latest: String,
    newer: bool,
    arch: &'static str,
    exe: bool,
    msi: bool,
}

fn stable(tag: &str) -> Result<Version, &'static str> {
    let v = Version::parse(tag.strip_prefix('v').unwrap_or(tag)).map_err(|_| "invalidRelease")?;
    if !v.pre.is_empty() || !v.build.is_empty() {
        return Err("invalidRelease");
    }
    Ok(v)
}

const ARCH: &str = if cfg!(target_arch = "x86") {
    "x86"
} else {
    "x64"
};

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Installer {
    Exe,
    Msi,
}

// Match only the files produced by the Windows release workflow.
fn download_url(tag: &str, installer: Installer) -> Result<String, &'static str> {
    let v = stable(tag)?;
    let suffix = match installer {
        Installer::Exe => "-setup.exe",
        Installer::Msi => "_en-US.msi",
    };
    Ok(format!(
        "{RELEASES}/download/{tag}/Lanword_{v}_{ARCH}{suffix}"
    ))
}

fn compare(current: &Version, release: Release) -> Result<Update, &'static str> {
    let latest = stable(&release.tag_name)?;
    let available = |installer| {
        let url = download_url(&release.tag_name, installer)?;
        Ok::<_, &'static str>(
            release
                .assets
                .iter()
                .any(|a| a.state == "uploaded" && a.browser_download_url == url),
        )
    };
    Ok(Update {
        current: current.to_string(),
        newer: latest > *current,
        arch: ARCH,
        exe: available(Installer::Exe)?,
        msi: available(Installer::Msi)?,
        latest: release.tag_name,
    })
}

async fn fetch() -> Result<Release, &'static str> {
    let response = reqwest::Client::builder()
        .user_agent(concat!("Lanword/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|_| "offline")?
        .get(API)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|_| "offline")?;
    match response.status() {
        StatusCode::OK => response.json().await.map_err(|_| "invalidRelease"),
        StatusCode::NOT_FOUND => Err("noRelease"),
        StatusCode::FORBIDDEN | StatusCode::TOO_MANY_REQUESTS => Err("limited"),
        _ => Err("offline"),
    }
}

#[tauri::command]
pub async fn check_update(app: tauri::AppHandle) -> Result<Update, &'static str> {
    compare(&app.package_info().version, fetch().await?)
}

#[tauri::command]
pub fn open_release(tag: Option<String>, installer: Option<Installer>) -> Result<(), String> {
    let url = match tag {
        Some(tag) => download_url(&tag, installer.unwrap_or(Installer::Exe))?,
        None => RELEASES.to_owned(),
    };
    crate::commands::open_default(&url).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_versions_and_checks_the_windows_asset() {
        let current = Version::new(1, 9, 0);
        let check = |tag: &str, url: &str| {
            compare(
                &current,
                Release {
                    tag_name: tag.into(),
                    assets: vec![Asset {
                        browser_download_url: url.into(),
                        state: "uploaded".into(),
                    }],
                },
            )
        };
        let base = format!("{RELEASES}/download/v1.10.0/Lanword_1.10.0_{ARCH}");
        let latest = check("v1.10.0", &format!("{base}-setup.exe")).unwrap();
        assert!(latest.newer && latest.exe && !latest.msi);
        let msi = check("v1.10.0", &format!("{base}_en-US.msi")).unwrap();
        assert!(msi.msi && !msi.exe);
        let other = if ARCH == "x64" { "x86" } else { "x64" };
        assert!(
            !check(
                "v1.10.0",
                &format!("{RELEASES}/download/v1.10.0/Lanword_1.10.0_{other}-setup.exe")
            )
            .unwrap()
            .exe
        );
        assert!(!check("v1.10.0", "https://example.com/a.exe").unwrap().exe);
        assert!(!check("v1.9.0", "").unwrap().newer);
        assert!(!check("v1.8.0", "").unwrap().newer);
        assert!(download_url("v2.0.0-beta.1", Installer::Exe).is_err());
        assert!(download_url("../other", Installer::Msi).is_err());
    }

    #[test]
    #[ignore = "requires GitHub access"]
    fn public_releases_endpoint() {
        match tauri::async_runtime::block_on(fetch()) {
            Ok(release) => {
                stable(&release.tag_name).unwrap();
            }
            Err(reason) => assert_eq!(reason, "noRelease"),
        }
    }
}
