// SPDX-License-Identifier: LicenseRef-Proprietary
//! How a release's asset is packed, and the one file taken out of it
//! (`WEAVE-pin`, `specs/11-weaves.md`; ADR 0022). Which packing a machine's
//! asset has is [`crate::machine`]'s to say. The libraries read each packing
//! the same on every system, so no program has to be on the desk for it
//! (ADR 0025, point 5).

use flate2::read::GzDecoder;
use std::fs::File;
use std::io::{self, Cursor};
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

    /// Takes the file `member` out of `bytes`, the asset that was read from
    /// `archive` and checked, and writes it to `to`, with the mode the asset
    /// gives it. The bytes checked are the bytes unpacked: the file is not
    /// read again, so nothing can change it between the two. Only a plain
    /// file by that name is taken; an asset with none is an error that names
    /// both.
    pub fn take(self, archive: &Path, bytes: &[u8], member: &str, to: &Path) -> io::Result<()> {
        let found = match self {
            Packing::TarGz => take_from_tar_gz(bytes, member, to)?,
            Packing::Zip => take_from_zip(bytes, member, to)?,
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

/// Takes `member` out of the tar.gz `bytes` to `to`, and gives whether it
/// was there. The tar library sets the file's mode from the archive.
fn take_from_tar_gz(bytes: &[u8], member: &str, to: &Path) -> io::Result<bool> {
    let mut tar = tar::Archive::new(GzDecoder::new(Cursor::new(bytes)));
    for entry in tar.entries()? {
        let mut entry = entry?;
        if entry.header().entry_type().is_file() && is_member(&entry.path()?, member) {
            entry.unpack(to)?;
            return Ok(true);
        }
    }
    Ok(false)
}

/// Takes `member` out of the zip `bytes` to `to`, and gives whether it was
/// there.
fn take_from_zip(bytes: &[u8], member: &str, to: &Path) -> io::Result<bool> {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes))?;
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

    /// What [`Packing::take`] makes of the asset `bytes`, packed as
    /// `packing`, asked for `member`, in a fresh folder for `test` outside
    /// the tree: the file's bytes, or the error's kind and words with the
    /// asset's path written `ASSET`. The folder goes after.
    fn taken(
        test: &str,
        packing: Packing,
        bytes: &[u8],
        member: &str,
    ) -> Result<Vec<u8>, (io::ErrorKind, String)> {
        let at = std::env::temp_dir().join(format!("xtask-archive-{test}-{}", std::process::id()));
        // A folder left from an earlier run goes first; none is no failure.
        drop(fs::remove_dir_all(&at));
        fs::create_dir_all(&at).expect("the folder");
        let asset = at.join(format!("asset{}", packing.ending()));
        fs::write(&asset, bytes).expect("the asset");
        let to = at.join(member);
        let taken = packing
            .take(&asset, bytes, member, &to)
            .and_then(|()| fs::read(&to))
            .map_err(|err| {
                let words = err.to_string();
                (
                    err.kind(),
                    words.replace(&asset.display().to_string(), "ASSET"),
                )
            });
        fs::remove_dir_all(&at).expect("the folder goes");
        taken
    }

    /// `WEAVE-pin`: the one file is taken out of a tar.gz, with no program.
    #[test]
    fn the_file_is_taken_out_of_a_tar_gz() {
        let asset = tar_gz("stol", b"binary");
        assert_eq!(
            taken("tar-gz", Packing::TarGz, &asset, "stol"),
            Ok(b"binary".to_vec())
        );
    }

    /// A tar.gz that names its file `./stol` holds `stol`.
    #[test]
    fn a_leading_dot_folder_is_no_part_of_the_name() {
        let asset = tar_gz("./stol", b"binary");
        assert_eq!(
            taken("dot", Packing::TarGz, &asset, "stol"),
            Ok(b"binary".to_vec())
        );
    }

    /// `WEAVE-pin`: the one file is taken out of a zip, as stol's release
    /// for Windows packs `stol.exe`.
    #[test]
    fn the_file_is_taken_out_of_a_zip() {
        let asset = zip("stol.exe", b"binary");
        assert_eq!(
            taken("zip", Packing::Zip, &asset, "stol.exe"),
            Ok(b"binary".to_vec())
        );
    }

    /// An asset that does not hold the file is an error that names both,
    /// whichever way it is packed.
    #[test]
    fn an_asset_without_the_file_is_an_error_that_names_both() {
        let (tar_gz, zip) = (tar_gz("README", b"words"), zip("README", b"words"));
        assert_eq!(
            [
                taken("missing-tar-gz", Packing::TarGz, &tar_gz, "stol"),
                taken("missing-zip", Packing::Zip, &zip, "stol.exe"),
            ],
            [
                Err((
                    io::ErrorKind::NotFound,
                    String::from("ASSET holds no file stol")
                )),
                Err((
                    io::ErrorKind::NotFound,
                    String::from("ASSET holds no file stol.exe")
                )),
            ]
        );
    }

    /// An asset that is no archive is an error, whichever way it is packed.
    #[test]
    fn an_asset_that_is_no_archive_is_an_error() {
        assert_eq!(
            [
                taken("garbage-tar-gz", Packing::TarGz, b"asset", "stol").is_err(),
                taken("garbage-zip", Packing::Zip, b"asset", "stol.exe").is_err(),
            ],
            [true, true]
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
