//! Which installer of a release this computer takes (J31). Pure.

use tc_api::app_update::{InstallerKind, ReleaseVersion};
use tc_api::refusal::AppUpdateRefusal;
use tc_door43::github::{GithubAsset, GithubRelease, MAX_ASSET_BYTES};

use crate::config::HostOs;

/// The computers a release ships an installer for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Platform {
    WindowsX64,
    MacosArm64,
    LinuxX64,
}

/// The processor this build runs on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Arch {
    X86_64,
    Aarch64,
    Other,
}

impl Arch {
    /// The processor this binary was built for, which is the one it runs on.
    pub(crate) fn of_build() -> Self {
        if cfg!(target_arch = "x86_64") {
            Self::X86_64
        } else if cfg!(target_arch = "aarch64") {
            Self::Aarch64
        } else {
            Self::Other
        }
    }
}

/// The platform of a computer, when releases ship an installer for it.
pub(crate) fn platform(os: HostOs, arch: Arch) -> Option<Platform> {
    match (os, arch) {
        (HostOs::Windows, Arch::X86_64) => Some(Platform::WindowsX64),
        (HostOs::MacOs, Arch::Aarch64) => Some(Platform::MacosArm64),
        (HostOs::Linux, Arch::X86_64) => Some(Platform::LinuxX64),
        _ => None,
    }
}

impl Platform {
    fn installer(self) -> InstallerKind {
        match self {
            Self::WindowsX64 => InstallerKind::WindowsExe,
            Self::MacosArm64 => InstallerKind::MacosPkg,
            Self::LinuxX64 => InstallerKind::LinuxZip,
        }
    }

    /// The asset names this platform accepts, most wanted first. `v` is the version's whole
    /// text, build metadata included. Windows never takes an `-unsigned` installer.
    fn names(self, v: &str) -> Vec<String> {
        match self {
            Self::WindowsX64 => vec![format!("translationCore4-{v}-windows-x64.exe")],
            Self::MacosArm64 => vec![
                format!("translationCore4-{v}-macos-arm64.pkg"),
                format!("translationCore4-{v}-macos-arm64-unsigned.pkg"),
            ],
            Self::LinuxX64 => vec![format!("translationCore4-{v}-linux-x64.zip")],
        }
    }
}

/// The installer chosen from a release, with the digest a download is checked against.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Chosen<'a> {
    pub(crate) asset: &'a GithubAsset,
    pub(crate) sha256: [u8; 32],
    pub(crate) installer: InstallerKind,
}

/// Whether an asset can be offered at all: uploaded, and of a size a download may have.
fn counts(asset: &GithubAsset) -> bool {
    asset.uploaded && asset.size > 0 && asset.size <= MAX_ASSET_BYTES
}

/// The installer of `release` for `platform`. No installer for this computer (or no platform
/// at all) is `NoInstaller`; one without a SHA-256 digest is `NoDigest`, so nothing is ever
/// downloaded that could not be checked.
pub(crate) fn select_asset<'a>(
    release: &'a GithubRelease,
    version: &ReleaseVersion,
    platform: Option<Platform>,
) -> Result<Chosen<'a>, AppUpdateRefusal> {
    let no_installer = || AppUpdateRefusal::NoInstaller {
        version: version.clone(),
    };
    let platform = platform.ok_or_else(no_installer)?;
    let asset = platform
        .names(version.as_str())
        .iter()
        .find_map(|name| {
            release
                .assets
                .iter()
                .find(|asset| asset.name == *name && counts(asset))
        })
        .ok_or_else(no_installer)?;
    let sha256 = asset.sha256.ok_or_else(|| AppUpdateRefusal::NoDigest {
        version: version.clone(),
    })?;
    Ok(Chosen {
        asset,
        sha256,
        installer: platform.installer(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asset(name: &str) -> GithubAsset {
        GithubAsset {
            name: name.to_owned(),
            size: 10,
            sha256: Some([7; 32]),
            uploaded: true,
        }
    }

    fn release(assets: Vec<GithubAsset>) -> GithubRelease {
        GithubRelease {
            tag: "v4.2.0".to_owned(),
            draft: false,
            prerelease: false,
            assets,
        }
    }

    fn v(text: &str) -> ReleaseVersion {
        ReleaseVersion::parse(text).unwrap()
    }

    fn chosen(
        release: &GithubRelease,
        version: &str,
        platform: Platform,
    ) -> Result<(String, InstallerKind), AppUpdateRefusal> {
        select_asset(release, &v(version), Some(platform))
            .map(|c| (c.asset.name.clone(), c.installer))
    }

    /// INV-APP-UPDATE-ASSET-SCHEME.
    #[test]
    fn the_installer_is_chosen_by_platform_and_never_unsigned_on_windows() {
        let all = release(vec![
            asset("translationCore4-4.2.0-windows-x64-unsigned.exe"),
            asset("translationCore4-4.2.0-windows-x64.exe"),
            asset("translationCore4-4.2.0-macos-arm64-unsigned.pkg"),
            asset("translationCore4-4.2.0-macos-arm64.pkg"),
            asset("translationCore4-4.2.0-linux-x64.zip"),
        ]);
        assert_eq!(
            chosen(&all, "4.2.0", Platform::WindowsX64),
            Ok((
                "translationCore4-4.2.0-windows-x64.exe".to_owned(),
                InstallerKind::WindowsExe
            ))
        );
        assert_eq!(
            chosen(&all, "4.2.0", Platform::MacosArm64),
            Ok((
                "translationCore4-4.2.0-macos-arm64.pkg".to_owned(),
                InstallerKind::MacosPkg
            ))
        );
        assert_eq!(
            chosen(&all, "4.2.0", Platform::LinuxX64),
            Ok((
                "translationCore4-4.2.0-linux-x64.zip".to_owned(),
                InstallerKind::LinuxZip
            ))
        );
        // Today's release: only the unsigned pkg on macOS, which is taken; on Windows the
        // unsigned exe never is.
        let unsigned = release(vec![
            asset("translationCore4-4.2.0-windows-x64-unsigned.exe"),
            asset("translationCore4-4.2.0-macos-arm64-unsigned.pkg"),
        ]);
        assert_eq!(
            chosen(&unsigned, "4.2.0", Platform::MacosArm64),
            Ok((
                "translationCore4-4.2.0-macos-arm64-unsigned.pkg".to_owned(),
                InstallerKind::MacosPkg
            ))
        );
        assert_eq!(
            chosen(&unsigned, "4.2.0", Platform::WindowsX64),
            Err(AppUpdateRefusal::NoInstaller {
                version: v("4.2.0")
            })
        );
        // Build metadata is part of the name.
        let built = release(vec![asset("translationCore4-4.2.0+b7-linux-x64.zip")]);
        assert!(chosen(&built, "4.2.0+b7", Platform::LinuxX64).is_ok());
        assert!(chosen(&built, "4.2.0", Platform::LinuxX64).is_err());
        // A computer releases ship nothing for.
        assert_eq!(platform(HostOs::Linux, Arch::Aarch64), None);
        assert_eq!(platform(HostOs::MacOs, Arch::X86_64), None);
        assert_eq!(platform(HostOs::Windows, Arch::Other), None);
        assert_eq!(
            platform(HostOs::Windows, Arch::X86_64),
            Some(Platform::WindowsX64)
        );
        assert_eq!(
            platform(HostOs::MacOs, Arch::Aarch64),
            Some(Platform::MacosArm64)
        );
        assert_eq!(
            platform(HostOs::Linux, Arch::X86_64),
            Some(Platform::LinuxX64)
        );
        assert_eq!(
            select_asset(&all, &v("4.2.0"), None),
            Err(AppUpdateRefusal::NoInstaller {
                version: v("4.2.0")
            })
        );
    }

    /// INV-APP-UPDATE-ASSET-SCHEME.
    #[test]
    fn an_asset_of_another_version_or_not_uploaded_is_never_chosen() {
        let name = "translationCore4-4.2.0-linux-x64.zip";
        let refused = Err(AppUpdateRefusal::NoInstaller {
            version: v("4.2.0"),
        });
        let other = release(vec![asset("translationCore4-4.1.0-linux-x64.zip")]);
        assert_eq!(chosen(&other, "4.2.0", Platform::LinuxX64), refused);
        let mut starter = asset(name);
        starter.uploaded = false;
        assert_eq!(
            chosen(&release(vec![starter]), "4.2.0", Platform::LinuxX64),
            refused
        );
        let mut empty = asset(name);
        empty.size = 0;
        assert_eq!(
            chosen(&release(vec![empty]), "4.2.0", Platform::LinuxX64),
            refused
        );
        let mut huge = asset(name);
        huge.size = MAX_ASSET_BYTES + 1;
        assert_eq!(
            chosen(&release(vec![huge]), "4.2.0", Platform::LinuxX64),
            refused
        );
        let mut no_digest = asset(name);
        no_digest.sha256 = None;
        assert_eq!(
            chosen(&release(vec![no_digest]), "4.2.0", Platform::LinuxX64),
            Err(AppUpdateRefusal::NoDigest {
                version: v("4.2.0")
            })
        );
        assert_eq!(
            select_asset(
                &release(vec![asset(name)]),
                &v("4.2.0"),
                Some(Platform::LinuxX64)
            )
            .map(|c| c.sha256),
            Ok([7; 32])
        );
    }
}
