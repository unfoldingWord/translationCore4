//! The app update's download job (J31): list the releases again, check the offer is still
//! the one asked for, empty the updates folder, download the installer checked against
//! GitHub's size and SHA-256, and keep it under its asset name. An installer this run already
//! kept for the asked version is checked again first and answered at once while it is still
//! the file that was checked.

use std::io::Read;
use std::path::{Path, PathBuf};

use tc_api::app_update::{ReadyUpdate, ReleaseVersion, Sha256Hex};
use tc_api::jobs::Phase;
use tc_api::refusal::AppUpdateRefusal;
use tc_door43::DownloadTo;
use tc_door43::github::{Expected, GithubClient, GithubError, is_part_file};

use super::asset::{Platform, select_asset};
use super::offer::offer;
use super::slot::{Attempt, SlotEvent, step};
use super::{Call, OWNER, REPO, api_error, refused};
use crate::app::{App, lock};
use crate::jobs::{JobCtx, JobEnd};
use crate::resources::JobWatch;

/// What a download job needs, taken when it was asked for.
pub(super) struct Download {
    pub(super) client: GithubClient,
    pub(super) running: ReleaseVersion,
    pub(super) version: ReleaseVersion,
    pub(super) platform: Option<Platform>,
    pub(super) folder: PathBuf,
    /// The installer of this version this run already kept (`SlotAnswer::Start`).
    pub(super) kept: Option<ReadyUpdate>,
}

/// Sends the job's `Ended` to the slot when it is dropped, however the job ends: a panic or
/// an aborted task cannot leave the slot downloading a job that is gone.
pub(super) struct EndGuard {
    app: App,
    attempt: Attempt,
    ready: Option<ReadyUpdate>,
}

impl EndGuard {
    pub(super) fn new(app: App, attempt: Attempt) -> Self {
        Self {
            app,
            attempt,
            ready: None,
        }
    }
}

impl Drop for EndGuard {
    fn drop(&mut self) {
        let mut slot = lock(&self.app.inner.updates.slot);
        let (ended, _) = step(
            &slot,
            SlotEvent::Ended {
                attempt: self.attempt,
                ready: self.ready.take(),
            },
        );
        *slot = ended;
    }
}

fn failed(refusal: AppUpdateRefusal) -> JobEnd {
    JobEnd::Failed(refused(refusal))
}

fn github_end(error: GithubError, call: Call) -> JobEnd {
    match error {
        GithubError::Cancelled => JobEnd::Cancelled,
        other => JobEnd::Failed(api_error(other, call)),
    }
}

pub(super) async fn run(
    download: Download,
    ctx: JobCtx,
    mut guard: EndGuard,
) -> Result<ReadyUpdate, JobEnd> {
    let ready = fetch(download, &ctx).await?;
    guard.ready = Some(ready.clone());
    drop(guard);
    Ok(ready)
}

async fn fetch(download: Download, ctx: &JobCtx) -> Result<ReadyUpdate, JobEnd> {
    let Download {
        client,
        running,
        version,
        platform,
        folder,
        kept,
    } = download;
    if let Some(kept) = kept {
        let file = PathBuf::from(&kept.path);
        let (size, sha256) = (kept.size, kept.sha256.clone());
        let check = tokio::task::spawn_blocking(move || is_still(&file, size, &sha256));
        let same = tokio::select! {
            same = check => same.unwrap_or(false),
            () = ctx.cancel.cancelled() => return Err(JobEnd::Cancelled),
        };
        if same {
            return Ok(kept);
        }
    }
    let releases = tokio::select! {
        listed = client.releases(OWNER, REPO) => listed.map_err(|e| github_end(e, Call::Listing))?,
        () = ctx.cancel.cancelled() => return Err(JobEnd::Cancelled),
    };
    let not_offered = || {
        failed(AppUpdateRefusal::NotOffered {
            version: version.clone(),
        })
    };
    let (offered, release) = offer(&running, &releases).ok_or_else(not_offered)?;
    if offered != version {
        return Err(not_offered());
    }
    let chosen = select_asset(release, &offered, platform).map_err(failed)?;
    let file_name = chosen.asset.name.clone();
    // The shell is given the path as text, so a folder that is not UTF-8 (possible on
    // Windows) is refused before anything is downloaded.
    let path = folder
        .join(&file_name)
        .to_str()
        .map(str::to_owned)
        .ok_or_else(|| {
            failed(AppUpdateRefusal::Disk {
                reason: format!("{} is not UTF-8", folder.display()),
            })
        })?;
    ctx.progress.item(Some(file_name.clone()));
    let watch = JobWatch {
        progress: ctx.progress.clone(),
        cancel: ctx.cancel.clone(),
        phase: Phase::AppUpdate,
    };
    let expect = Expected {
        size: chosen.asset.size,
        sha256: chosen.sha256,
    };
    clear(&folder);
    let verified = client
        .download_asset(
            OWNER,
            REPO,
            &release.tag,
            &file_name,
            expect,
            DownloadTo::folder(&folder).watched_by(&watch),
        )
        .await
        .map_err(|e| github_end(e, Call::Download))?;
    let sha256 = Sha256Hex::of_bytes(&verified.sha256());
    let kept = verified
        .keep_as(&file_name)
        .map_err(|e| github_end(e, Call::Download))?;
    Ok(ReadyUpdate {
        version: offered,
        path,
        file_name,
        size: kept.size(),
        sha256,
        installer: chosen.installer,
    })
}

/// Empties the updates folder before a download: what is in it is an installer an earlier
/// download kept, which this one replaces. The folder is emptied here, not at each start,
/// because the macOS Installer reads the pkg from it after tc4 has quit, and the translator may
/// open tc4 again before it finishes; a start removes only part files ([`remove_part_files`]).
fn clear(folder: &Path) {
    // A file that cannot be removed (Windows refuses while a scanner or a running installer
    // holds it) stays: the download writes a part file of its own name, and the folder is
    // made again by the download. `remove_dir_all` does not follow a symbolic link.
    let _ = std::fs::remove_dir_all(folder);
}

/// At the app's start, removes the part files a download cut short (a power cut, a crash) left
/// in the updates folder, and keeps every finished installer, which the macOS Installer may
/// still be reading. No download runs yet, and the app lock keeps any other tc4 out, so no
/// part file here is being written. Only regular files go: a link is never followed or
/// removed. Best effort: a file that cannot be removed goes at the next download's `clear`.
pub(super) fn remove_part_files(folder: &Path) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let part = entry.file_name().to_str().is_some_and(is_part_file);
        let regular = std::fs::symlink_metadata(&path).is_ok_and(|meta| meta.is_file());
        if part && regular {
            let _ = std::fs::remove_file(&path);
        }
    }
}

/// Whether `file` is still a regular file of `size` bytes with this SHA-256: the installer
/// this run checked, not removed or changed since by another program (a virus scanner).
fn is_still(file: &Path, size: u64, sha256: &Sha256Hex) -> bool {
    let Ok(meta) = std::fs::symlink_metadata(file) else {
        return false;
    };
    if !meta.is_file() || meta.len() != size {
        return false;
    }
    let Ok(mut reader) = std::fs::File::open(file) else {
        return false;
    };
    let mut context = ring::digest::Context::new(&ring::digest::SHA256);
    let mut buffer = vec![0u8; 64 * 1024];
    let mut read: u64 = 0;
    loop {
        match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(n) => {
                context.update(buffer.get(..n).unwrap_or_default());
                read = read.saturating_add(n as u64);
            }
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => return false,
        }
    }
    let digest = context.finish();
    let mut bytes = [0u8; 32];
    // A SHA-256 digest is 32 bytes, so every byte of `bytes` is written.
    for (slot, byte) in bytes.iter_mut().zip(digest.as_ref()) {
        *slot = *byte;
    }
    read == size && Sha256Hex::of_bytes(&bytes) == *sha256
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The names in `folder`, sorted.
    fn names_in(folder: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    /// INV-APP-UPDATE-KEPT-AT-START, on every platform: a start removes the part file a
    /// download cut short left, and keeps every finished installer, which an installer the
    /// shell started may still be reading.
    #[test]
    fn a_start_removes_only_part_files() {
        let dir = tempfile::tempdir().unwrap();
        let installers = [
            "translationCore4-4.0.0-linux-x64.zip",
            "translationCore4-4.0.0-macos-arm64.pkg",
            "translationCore4-4.0.0-windows-x64.exe",
        ];
        for name in installers.iter().copied().chain(["app-update-123-0.part"]) {
            std::fs::write(dir.path().join(name), b"x").unwrap();
        }
        remove_part_files(dir.path());
        assert_eq!(names_in(dir.path()), installers);
    }

    /// A folder that is not there yet is no error.
    #[test]
    fn a_start_without_an_updates_folder_removes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        remove_part_files(&dir.path().join("updates"));
        assert!(names_in(dir.path()).is_empty());
    }

    /// A link named like a part file is neither followed nor removed.
    #[cfg(unix)]
    #[test]
    fn a_start_leaves_a_link_named_like_a_part_file() {
        let dir = tempfile::tempdir().unwrap();
        let updates = dir.path().join("updates");
        std::fs::create_dir(&updates).unwrap();
        let outside = dir.path().join("elsewhere.part");
        std::fs::write(&outside, b"keep").unwrap();
        std::os::unix::fs::symlink(&outside, updates.join("app-update-9-9.part")).unwrap();
        remove_part_files(&updates);
        assert_eq!(names_in(&updates), ["app-update-9-9.part"]);
        assert_eq!(std::fs::read(&outside).unwrap(), b"keep");
    }
}
