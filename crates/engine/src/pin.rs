//! The one Syncthing version agent, hub and tests run with.
//!
//! Checksums from `sha256sum.txt.asc` of the GitHub release
//! (<https://github.com/syncthing/syncthing/releases/tag/v2.2.0>). Raising the version means
//! updating all of them and running the integration tests.

pub const SYNCTHING_VERSION: &str = "v2.2.0";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveKind {
    TarGz,
    Zip,
}

/// One release file for one platform.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Asset {
    /// `syncthing-linux-amd64`, also the top directory inside the archive.
    pub stem: &'static str,
    pub kind: ArchiveKind,
    pub sha256: &'static str,
    /// The binary's name inside that directory.
    pub binary: &'static str,
}

impl Asset {
    /// `syncthing-linux-amd64-v2.2.0`
    pub fn dir_name(&self) -> String {
        format!("{}-{SYNCTHING_VERSION}", self.stem)
    }

    /// `syncthing-linux-amd64-v2.2.0.tar.gz`
    pub fn file_name(&self) -> String {
        let ext = match self.kind {
            ArchiveKind::TarGz => "tar.gz",
            ArchiveKind::Zip => "zip",
        };
        format!("{}.{ext}", self.dir_name())
    }

    pub fn url(&self) -> String {
        format!(
            "https://github.com/syncthing/syncthing/releases/download/{SYNCTHING_VERSION}/{}",
            self.file_name()
        )
    }
}

fn asset(stem: &'static str, kind: ArchiveKind, sha256: &'static str) -> Asset {
    let binary = match kind {
        ArchiveKind::Zip if stem.starts_with("syncthing-windows") => "syncthing.exe",
        _ => "syncthing",
    };
    Asset {
        stem,
        kind,
        sha256,
        binary,
    }
}

/// The asset for an OS and architecture as `std::env::consts` names them.
pub fn asset_for(os: &str, arch: &str) -> Option<Asset> {
    use ArchiveKind::{TarGz, Zip};
    let asset = match (os, arch) {
        ("linux", "x86_64") => asset(
            "syncthing-linux-amd64",
            TarGz,
            "7482a95771c7ac7adf1b59dd1c471ca11ab54387c35557a209d09a7b363dcda4",
        ),
        ("linux", "aarch64") => asset(
            "syncthing-linux-arm64",
            TarGz,
            "b318c3e4952685cc339587a5039a704e5f6c74fe39dd734b5623306f83ae4a36",
        ),
        ("macos", "x86_64" | "aarch64") => asset(
            "syncthing-macos-universal",
            Zip,
            "1bba6d628e0a5598aa24422ab9ccd0045f2bbfdd136468995991848085e3ea08",
        ),
        ("windows", "x86_64") => asset(
            "syncthing-windows-amd64",
            Zip,
            "b1d231de3656f3f0160f0cac88c6652da8e568827971a7b418b2c07de3184315",
        ),
        ("windows", "aarch64") => asset(
            "syncthing-windows-arm64",
            Zip,
            "d33583e0184a0fbbd0756985f8c521fb488c0a3edacebc0b54ae1e9d0a3e7647",
        ),
        _ => return None,
    };
    Some(asset)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linux_amd64_points_at_the_release_tarball() {
        let asset = asset_for("linux", "x86_64").unwrap();
        assert_eq!(
            asset.url(),
            "https://github.com/syncthing/syncthing/releases/download/v2.2.0/syncthing-linux-amd64-v2.2.0.tar.gz"
        );
        assert_eq!(asset.binary, "syncthing");
    }

    #[test]
    fn windows_is_a_zip_with_an_exe() {
        let asset = asset_for("windows", "x86_64").unwrap();
        assert_eq!(asset.file_name(), "syncthing-windows-amd64-v2.2.0.zip");
        assert_eq!(asset.binary, "syncthing.exe");
    }

    #[test]
    fn unknown_platforms_have_no_asset() {
        assert_eq!(asset_for("freebsd", "x86_64"), None);
    }
}
