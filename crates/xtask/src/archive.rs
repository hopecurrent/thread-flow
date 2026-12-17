// SPDX-License-Identifier: LicenseRef-Proprietary
//! How a release's asset is packed, and the one file taken out of it
//! (`WEAVE-pin`, `specs/11-weaves.md`; ADR 0022). Which packing a machine's
//! asset has is [`crate::machine`]'s to say. The libraries read each packing
//! the same on every system, so no program has to be on the desk for it
//! (ADR 0025, point 5).

use flate2::read::GzDecoder;
use std::fs::File;
use std::io;
use std::path::{Component, Path};

/// How an asset is packed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Packing {
    /// A tar archive compressed with gzip.
    TarGz,
    /// A zip archive. It keeps no mode for its file: a program on Windows,
    /// the one system whose asset is a zip, needs none.
    Zip,
}

impl Packing {
    /// The ending of an asset's name packed this way, with its dot.
    #[must_use]
    pub fn ending(self) -> &'static str {
        match self {
            Packing::TarGz => ".tar.gz",
            Packing::Zip => ".zip",
        }
    }

    /// Takes the file `member` out of the asset at `archive` and writes it
    /// to `to`, with the mode the asset gives it. Only a plain file by that
    /// name is taken; an asset with none is an error that names both.
    pub fn take(self, archive: &Path, member: &str, to: &Path) -> io::Result<()> {
        let found = match self {
            Packing::TarGz => take_from_tar_gz(archive, member, to)?,
            Packing::Zip => take_from_zip(archive, member, to)?,
        };
        if found {
            Ok(())
        } else {
            Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!("{} holds no file {member}", archive.display()),
            ))
        }
    }
}

/// Whether `path`, as an archive names a file in it, is `member`: a leading
/// `./` is no part of the name.
fn is_member(path: &Path, member: &str) -> bool {
    path.components()
        .filter(|part| *part != Component::CurDir)
        .eq(Path::new(member).components())
}

/// Takes `member` out of the tar.gz at `archive` to `to`, and gives whether
/// it was there. The tar library sets the file's mode from the archive.
fn take_from_tar_gz(archive: &Path, member: &str, to: &Path) -> io::Result<bool> {
    let mut tar = tar::Archive::new(GzDecoder::new(File::open(archive)?));
    for entry in tar.entries()? {
        let mut entry = entry?;
        if entry.header().entry_type().is_file() && is_member(&entry.path()?, member) {
            entry.unpack(to)?;
            return Ok(true);
        }
    }
    Ok(false)
}

/// Takes `member` out of the zip at `archive` to `to`, and gives whether it
/// was there.
fn take_from_zip(archive: &Path, member: &str, to: &Path) -> io::Result<bool> {
    let mut zip = zip::ZipArchive::new(File::open(archive)?)?;
    for index in 0..zip.len() {
        let mut entry = zip.by_index(index)?;
        let name = entry.name()?.into_owned();
        if entry.is_file() && is_member(Path::new(&name), member) {
            io::copy(&mut entry, &mut File::create(to)?)?;
            return Ok(true);
        }
    }
    Ok(false)
}

#[cfg(test)]
pub mod tests {
    #![allow(
        clippy::expect_used,
        reason = "a test fails loudly with expect; this module is test code, not shipped source (ADR 0016)"
    )]
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    /// A tar.gz that holds the file `name`, written as it is, with the bytes
    /// `bytes`, its mode a program's.
    pub fn tar_gz(name: &str, bytes: &[u8]) -> Vec<u8> {
        let mut header = tar::Header::new_old();
        header.as_old_mut().name[..name.len()].copy_from_slice(name.as_bytes());
        header.set_size(bytes.len() as u64);
        header.set_mode(0o755);
        header.set_entry_type(tar::EntryType::Regular);
        header.set_cksum();
        let mut tar = tar::Builder::new(flate2::write::GzEncoder::new(
            Vec::new(),
            flate2::Compression::default(),
        ));
        tar.append(&header, bytes).expect("the file");
        tar.into_inner()
            .expect("the tar")
            .finish()
            .expect("the gzip")
    }

    /// A zip that holds the file `name` with the bytes `bytes`, deflated.
    pub fn zip(name: &str, bytes: &[u8]) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(io::Cursor::new(Vec::new()));
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        zip.start_file(name, options).expect("the file");
        io::Write::write_all(&mut zip, bytes).expect("its bytes");
        zip.finish().expect("the zip").into_inner()
    }

    /// A fresh folder for `test`, outside the tree, with the asset `bytes`
    /// in it as `asset`.
    fn folder(test: &str, asset: &str, bytes: &[u8]) -> PathBuf {
        let folder =
            std::env::temp_dir().join(format!("xtask-archive-{test}-{}", std::process::id()));
        // A folder left from an earlier run goes first; none is no failure.
        drop(fs::remove_dir_all(&folder));
        fs::create_dir_all(&folder).expect("the folder");
        fs::write(folder.join(asset), bytes).expect("the asset");
        folder
    }

    /// `WEAVE-pin`: the one file is taken out of a tar.gz, with no program.
    #[test]
    fn the_file_is_taken_out_of_a_tar_gz() {
        let at = folder("tar-gz", "a.tar.gz", &tar_gz("stol", b"binary"));
        let taken = Packing::TarGz.take(&at.join("a.tar.gz"), "stol", &at.join("stol"));
        let bytes = fs::read(at.join("stol")).expect("the file taken");
        fs::remove_dir_all(&at).expect("the folder goes");
        assert_eq!(
            (taken.ok(), bytes.as_slice()),
            (Some(()), b"binary".as_slice())
        );
    }

    /// A tar.gz that names its file `./stol` holds `stol`.
    #[test]
    fn a_leading_dot_folder_is_no_part_of_the_name() {
        let at = folder("dot", "a.tar.gz", &tar_gz("./stol", b"binary"));
        let taken = Packing::TarGz.take(&at.join("a.tar.gz"), "stol", &at.join("stol"));
        let bytes = fs::read(at.join("stol")).expect("the file taken");
        fs::remove_dir_all(&at).expect("the folder goes");
        assert_eq!(
            (taken.ok(), bytes.as_slice()),
            (Some(()), b"binary".as_slice())
        );
    }

    /// An asset that does not hold the file is an error that names both.
    #[test]
    fn an_asset_without_the_file_is_an_error_that_names_both() {
        let at = folder("missing", "a.tar.gz", &tar_gz("README", b"words"));
        let archive = at.join("a.tar.gz");
        let taken = Packing::TarGz
            .take(&archive, "stol", &at.join("stol"))
            .map_err(|err| (err.kind(), err.to_string()));
        let left = at.join("stol").exists();
        fs::remove_dir_all(&at).expect("the folder goes");
        assert_eq!(
            (taken, left),
            (
                Err((
                    io::ErrorKind::NotFound,
                    format!("{} holds no file stol", archive.display())
                )),
                false
            )
        );
    }

    /// An asset that is no archive is an error.
    #[test]
    fn an_asset_that_is_no_archive_is_an_error() {
        let at = folder("garbage", "a.tar.gz", b"asset");
        let taken = Packing::TarGz.take(&at.join("a.tar.gz"), "stol", &at.join("stol"));
        fs::remove_dir_all(&at).expect("the folder goes");
        assert!(taken.is_err());
    }

    /// `WEAVE-pin`: the one file is taken out of a zip, as stol's release
    /// for Windows packs `stol.exe`.
    #[test]
    fn the_file_is_taken_out_of_a_zip() {
        let at = folder("zip", "a.zip", &zip("stol.exe", b"binary"));
        let taken = Packing::Zip.take(&at.join("a.zip"), "stol.exe", &at.join("stol.exe"));
        let bytes = fs::read(at.join("stol.exe")).expect("the file taken");
        fs::remove_dir_all(&at).expect("the folder goes");
        assert_eq!(
            (taken.ok(), bytes.as_slice()),
            (Some(()), b"binary".as_slice())
        );
    }

    /// A zip that does not hold the file is an error that names both, as a
    /// tar.gz is.
    #[test]
    fn a_zip_without_the_file_is_an_error_that_names_both() {
        let at = folder("zip-missing", "a.zip", &zip("README", b"words"));
        let archive = at.join("a.zip");
        let taken = Packing::Zip
            .take(&archive, "stol.exe", &at.join("stol.exe"))
            .map_err(|err| (err.kind(), err.to_string()));
        fs::remove_dir_all(&at).expect("the folder goes");
        assert_eq!(
            taken,
            Err((
                io::ErrorKind::NotFound,
                format!("{} holds no file stol.exe", archive.display())
            ))
        );
    }

    /// Each packing names its asset's ending.
    #[test]
    fn each_packing_names_its_ending() {
        assert_eq!(
            [Packing::TarGz.ending(), Packing::Zip.ending()],
            [".tar.gz", ".zip"]
        );
    }
}
