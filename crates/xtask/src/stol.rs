// SPDX-License-Identifier: LicenseRef-Proprietary
//! The `stol` binary at the pin, fetched by one command: `cargo xtask stol
//! [--name N] [--data DIR] [--plan]` (`WEAVE-pin`, `specs/11-weaves.md`;
//! ADR 0022).
//!
//! The pin is the release's tag and its assets' checksums in `stol.pin`,
//! read by [`crate::pin`], the module the server reads it with. The command
//! downloads the release's asset for this machine with the desk's own `gh`,
//! checks its SHA-256 against the pin before it unpacks anything, takes the
//! one file out of it ([`crate::archive`]), and keeps it in the data folder
//! at the path the server looks for it, [`pin::binary`], with one rename.
//! The binary's name in the asset is the one the asset's system gives a
//! program ([`Machine::executable`]); where it is kept is the server's alone
//! to say. A binary already there is left alone and nothing is fetched; a new pin is a new path, so it fetches anew. The folder it
//! fetches into, beside the binary's, goes whether the fetch ends well or
//! not, so a checksum that does not match leaves nothing behind. The last
//! line it prints is the binary's path. It names no address and holds no
//! token: `gh` knows both. It builds nothing.

use crate::archive::Packing;
use crate::machine::{self, Machine, Release};
use crate::pin::{self, Built};
use crate::run::{self, Failed};
use sha2::{Digest, Sha256};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// The usage of `cargo xtask stol`.
pub const USAGE: &str = "usage: cargo xtask stol [--name N] [--data DIR] [--plan]";

/// The repository `stol` is released from, as GitHub names it.
const REPOSITORY: &str = "hopecurrent/stol";

/// What `cargo xtask stol` was asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Options {
    /// The data folder, when one is named.
    data: Option<PathBuf>,
    /// The instance's name, as `cargo xtask live` takes it.
    name: String,
    /// Whether to print the steps and run nothing.
    plan: bool,
}

/// Reads the arguments after `stol`.
fn parse(args: &[String]) -> Result<Options, Failed> {
    let refuse = |why: &str| Failed::new(format!("xtask stol: {why}\n{USAGE}"), 2);
    let mut options = Options {
        data: None,
        name: String::from("live"),
        plan: false,
    };
    let mut words = args.iter();
    while let Some(word) = words.next() {
        match word.as_str() {
            "--plan" => options.plan = true,
            "--data" => {
                let folder = words
                    .next()
                    .ok_or_else(|| refuse("--data needs a folder"))?;
                options.data = Some(PathBuf::from(folder));
            }
            "--name" => {
                let name = words.next().ok_or_else(|| refuse("--name needs a name"))?;
                if !crate::live::is_a_name(name) {
                    return Err(refuse(&format!("'{name}' is not a name for a data folder")));
                }
                options.name.clone_from(name);
            }
            other => return Err(refuse(&format!("no option '{other}'"))),
        }
    }
    Ok(options)
}

/// The build of `stol` released for the system `os` on the processor
/// `arch`, as `std::env::consts` names them; [`crate::machine`] knows each.
/// Any other is refused in one sentence.
fn target(os: &str, arch: &str) -> Result<Release, String> {
    // A system xtask does not know has no release of `stol` either.
    Machine::of(os, arch)
        .map_err(|_| machine::no_stol(os, arch))?
        .stol()
}

/// The name of the asset of the release `tag` for the build `release`.
fn asset(tag: &str, release: Release) -> String {
    format!(
        "{}-{tag}-{}{}",
        pin::BINARY,
        release.target,
        release.packing.ending()
    )
}

/// One fetch: the asset, the checksum the pin holds for it, and where it
/// goes.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Fetch {
    /// The release's tag.
    tag: String,
    /// The asset's name.
    asset: String,
    /// The SHA-256 the pin holds for the asset.
    sum: String,
    /// How the asset is packed.
    packing: Packing,
    /// The binary's name in the asset.
    member: String,
    /// The folder the asset is fetched into and unpacked in: beside the
    /// folder of the binary, and named for the same tag.
    workshop: PathBuf,
    /// Where the binary is kept: the path the server looks for it at,
    /// [`pin::binary`], and no other.
    kept: PathBuf,
}

impl Fetch {
    /// The fetch of `built`'s binary on the platform `os` and `arch`. A
    /// platform with no asset, and an asset the pin holds no checksum for,
    /// are refused. The binary is named in the asset by the name the
    /// platform gives a program, and kept where the server looks for it.
    fn of(built: &Built, os: &str, arch: &str) -> Result<Fetch, String> {
        let tag = built.pin.id();
        let release = target(os, arch)?;
        let member = Machine::of(os, arch)
            .map_err(|unhandled| unhandled.to_string())?
            .executable(pin::BINARY);
        let asset = asset(tag, release);
        let sum = built
            .pin
            .sum(&asset)
            .map_err(|refused| refused.to_string())?
            .to_owned();
        let folder = built.path.parent().unwrap_or(&built.path);
        let workshop = folder.with_file_name(format!("{tag}.fetch"));
        Ok(Fetch {
            tag: tag.to_owned(),
            asset,
            sum,
            packing: release.packing,
            kept: built.path.clone(),
            member,
            workshop,
        })
    }

    /// Where the asset is, once it is downloaded.
    fn archive(&self) -> PathBuf {
        self.workshop.join(&self.asset)
    }

    /// Where the binary is, once it is unpacked.
    fn unpacked(&self) -> PathBuf {
        self.workshop.join(&self.member)
    }

    /// The command that downloads the asset into the workshop.
    fn download(&self) -> Vec<String> {
        let at = self.workshop.display().to_string();
        [
            "gh",
            "release",
            "download",
            &self.tag,
            "--repo",
            REPOSITORY,
            "--pattern",
            &self.asset,
            "--dir",
            &at,
        ]
        .map(str::to_owned)
        .to_vec()
    }

    /// What the fetch does, a line for each step, in order.
    fn plan(&self) -> Vec<String> {
        vec![
            self.download().join(" "),
            format!(
                "check the SHA-256 of {} is {}",
                self.archive().display(),
                self.sum
            ),
            format!(
                "take {} out of {} as {}",
                self.member,
                self.archive().display(),
                self.unpacked().display()
            ),
            format!(
                "keep {} as {}",
                self.unpacked().display(),
                self.kept.display()
            ),
        ]
    }
}

/// The SHA-256 of `bytes`, in lowercase hexadecimal.
fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Whether `bytes` are the asset that was pinned: their SHA-256 is `pinned`.
/// When it is not, the failure names both values.
fn checked(asset: &str, bytes: &[u8], pinned: &str) -> Result<(), Failed> {
    let found = sha256(bytes);
    if found == pinned {
        return Ok(());
    }
    Err(Failed::new(
        format!(
            "xtask stol: the SHA-256 of {asset} is {found}, and stol.pin holds {pinned}: it is \
             not the asset that was pinned, and nothing is kept"
        ),
        1,
    ))
}

/// Runs `cargo xtask stol`.
pub fn stol(args: &[String]) -> Result<(), Failed> {
    let options = parse(args)?;
    let data = match options.data {
        Some(data) => data,
        None => {
            let home = machine::home()
                .ok_or_else(|| Failed::new("xtask stol: no home folder: HOME is not set", 2))?;
            crate::live::data_folder(&home, &options.name)
        }
    };
    let refuse = |refused: String| Failed::new(format!("xtask stol: {refused}"), 2);
    let built = pin::built(&data).map_err(|refused| refuse(refused.to_string()))?;
    let (os, arch) = machine::here();
    let fetch = Fetch::of(&built, os, arch).map_err(refuse)?;
    println!("== stol at {}", fetch.tag);
    if fetch.kept.is_file() {
        println!("   already here");
    } else {
        for line in fetch.plan() {
            println!("   {line}");
        }
        if !options.plan {
            make(&fetch, &|words| {
                let words: Vec<&str> = words.iter().map(String::as_str).collect();
                run::run(&words)
            })?;
        }
    }
    println!("{}", fetch.kept.display());
    Ok(())
}

/// A failure of the file system at `path`.
fn failed(path: &Path, err: &io::Error) -> Failed {
    Failed::new(format!("xtask stol: {}: {err}", path.display()), 1)
}

/// Removes the workshop; one that is not there is no failure.
fn sweep(workshop: &Path) -> Result<(), Failed> {
    match fs::remove_dir_all(workshop) {
        Err(err) if err.kind() != io::ErrorKind::NotFound => Err(failed(workshop, &err)),
        _ => Ok(()),
    }
}

/// Fetches the binary into a fresh workshop and keeps it, with `run` to run
/// the command that downloads. The workshop goes whether that ends well or
/// not.
fn make(fetch: &Fetch, run: &dyn Fn(&[String]) -> Result<(), Failed>) -> Result<(), Failed> {
    // A workshop left by a run that was stopped half way is not this run's.
    sweep(&fetch.workshop)?;
    let made = fetch_and_keep(fetch, run);
    let swept = sweep(&fetch.workshop);
    made.and(swept)
}

/// Downloads the asset, checks it is the one that was pinned before it
/// unpacks it, unpacks the very bytes it checked, and keeps the binary with
/// one rename, so a file where the
/// binary is kept is always a whole binary of the pinned asset.
fn fetch_and_keep(
    fetch: &Fetch,
    run: &dyn Fn(&[String]) -> Result<(), Failed>,
) -> Result<(), Failed> {
    fs::create_dir_all(&fetch.workshop).map_err(|err| failed(&fetch.workshop, &err))?;
    run(&fetch.download())?;
    let archive = fetch.archive();
    let bytes = fs::read(&archive).map_err(|err| failed(&archive, &err))?;
    checked(&fetch.asset, &bytes, &fetch.sum)?;
    let unpacked = fetch.unpacked();
    fetch
        .packing
        .take(&archive, &bytes, &fetch.member, &unpacked)
        .map_err(|err| failed(&unpacked, &err))?;
    let folder = fetch.kept.parent().unwrap_or(&fetch.kept);
    fs::create_dir_all(folder).map_err(|err| failed(folder, &err))?;
    fs::rename(fetch.unpacked(), &fetch.kept).map_err(|err| failed(&fetch.kept, &err))
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::expect_used,
        clippy::panic,
        reason = "a test fails loudly with expect and panic; this module is test code, not shipped source (ADR 0016)"
    )]
    use super::*;
    use crate::pin::Pin;

    /// The SHA-256 of the bytes `asset`.
    const SUM_OF_ASSET: &str = "d59386e0ae435e292fbe0ebcdb954b75ed5fb3922091277cb19f798fc5d50718";

    /// A pin of the release `v1.2.3-rc.1` that holds `sum` for this desk's
    /// asset on macOS, and the binary's place under `data`, here or not.
    fn built(data: &Path, sum: &str, here: bool) -> Built {
        let written = format!("v1.2.3-rc.1\n{sum}  stol-v1.2.3-rc.1-aarch64-apple-darwin.tar.gz\n");
        let pin = Pin::read(&written).expect("a pin");
        Built {
            path: pin::binary(data, &pin),
            pin,
            here,
        }
    }

    /// The fetch of that pin on macOS.
    fn fetch(data: &Path, sum: &str) -> Fetch {
        Fetch::of(&built(data, sum, false), "macos", "aarch64").expect("a fetch")
    }

    /// A fresh, empty data folder for `test`, outside the tree.
    fn folder(test: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("xtask-stol-{test}-{}", std::process::id()));
        // A folder left from an earlier run goes first; none is no failure.
        drop(fs::remove_dir_all(&folder));
        fs::create_dir_all(&folder).expect("the folder");
        folder
    }

    /// Stands in for `gh`: the download writes `asset` where the asset
    /// goes. The unpacking is the tooling's own, and runs no program.
    fn stand_in(fetch: &Fetch, asset: Vec<u8>) -> impl Fn(&[String]) -> Result<(), Failed> {
        let archive = fetch.archive();
        move |words: &[String]| {
            match words.first().map(String::as_str) {
                Some("gh") => fs::write(&archive, &asset).expect("the asset"),
                other => panic!("no stand-in for {other:?}"),
            }
            Ok(())
        }
    }

    /// Every file and folder under `data/stol`, by name.
    fn left(data: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(data.join("stol"))
            .expect("the folder of binaries")
            .map(|entry| {
                entry
                    .expect("an entry")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        names.sort();
        names
    }

    /// `WEAVE-pin`: each platform `stol` is released for has its asset's name.
    #[test]
    fn each_released_platform_names_its_asset() {
        let name = |os, arch| target(os, arch).map(|target| asset("v0.1.0", target));
        assert_eq!(
            [
                name("macos", "aarch64"),
                name("linux", "x86_64"),
                name("linux", "aarch64"),
            ],
            [
                Ok(String::from("stol-v0.1.0-aarch64-apple-darwin.tar.gz")),
                Ok(String::from("stol-v0.1.0-x86_64-unknown-linux-musl.tar.gz")),
                Ok(String::from(
                    "stol-v0.1.0-aarch64-unknown-linux-musl.tar.gz"
                )),
            ]
        );
    }

    /// `WEAVE-pin`: a platform with no asset is refused in one sentence.
    #[test]
    fn a_platform_with_no_release_is_refused_in_one_sentence() {
        for (os, arch) in [
            ("macos", "x86_64"),
            ("windows", "aarch64"),
            ("freebsd", "aarch64"),
        ] {
            assert_eq!(
                target(os, arch),
                Err(format!(
                    "stol has no release for {os} on {arch}: it is released for macos on \
                     aarch64, for linux on x86_64 and aarch64, and for windows on x86_64"
                ))
            );
        }
    }

    /// `WEAVE-pin`: a pin with no checksum for this platform's asset is
    /// refused in words, and so is a platform with no asset.
    #[test]
    fn a_fetch_needs_the_pins_checksum_for_the_platform_at_hand() {
        let built = built(Path::new("/d"), &"a".repeat(64), false);
        assert_eq!(
            Fetch::of(&built, "linux", "x86_64"),
            Err(String::from(
                "stol.pin holds no checksum for the asset \
                 stol-v1.2.3-rc.1-x86_64-unknown-linux-musl.tar.gz"
            ))
        );
        assert_eq!(
            Fetch::of(&built, "windows", "x86_64"),
            Err(String::from(
                "stol.pin holds no checksum for the asset \
                 stol-v1.2.3-rc.1-x86_64-pc-windows-msvc.zip"
            ))
        );
        assert_eq!(
            Fetch::of(&built, "freebsd", "aarch64").map_err(|said| said.contains("no release")),
            Err(true)
        );
    }

    /// `WEAVE-pin`: the fetch is of the pinned release's asset, checked
    /// against the pin's checksum before it is unpacked, and kept where the
    /// server looks; the workshop is beside the binary's folder.
    #[test]
    fn a_fetch_downloads_checks_unpacks_and_keeps_in_that_order() {
        let sum = "a".repeat(64);
        let asset = "stol-v1.2.3-rc.1-aarch64-apple-darwin.tar.gz";
        let data = Path::new("/d");
        let shop = data.join("stol").join("v1.2.3-rc.1.fetch");
        let kept = built(data, &sum, false).path;
        assert_eq!(
            fetch(data, &sum).plan(),
            [
                format!(
                    "gh release download v1.2.3-rc.1 --repo hopecurrent/stol --pattern {asset} \
                     --dir {}",
                    shop.display()
                ),
                format!(
                    "check the SHA-256 of {} is {sum}",
                    shop.join(asset).display()
                ),
                format!(
                    "take stol out of {} as {}",
                    shop.join(asset).display(),
                    shop.join("stol").display()
                ),
                format!(
                    "keep {} as {}",
                    shop.join("stol").display(),
                    kept.display()
                ),
            ]
        );
    }

    /// `WEAVE-pin`: the SHA-256 is the standard one, in lowercase hex.
    #[test]
    fn the_sha_256_of_bytes_is_written_in_lowercase_hex() {
        assert_eq!(
            sha256(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(sha256(b"asset"), SUM_OF_ASSET);
    }

    /// `WEAVE-pin`: bytes whose SHA-256 is the pin's are the pinned asset.
    #[test]
    fn bytes_with_the_pinned_checksum_pass() {
        assert_eq!(
            checked("a.tar.gz", b"asset", SUM_OF_ASSET).map_err(|failed| failed.message),
            Ok(())
        );
    }

    /// `WEAVE-pin`: bytes with another SHA-256 are refused, and the refusal
    /// names both values.
    #[test]
    fn bytes_with_another_checksum_are_refused_with_both_values_named() {
        let pinned = "a".repeat(64);
        assert_eq!(
            checked("a.tar.gz", b"asset", &pinned).map_err(|failed| (failed.message, failed.code)),
            Err((
                format!(
                    "xtask stol: the SHA-256 of a.tar.gz is {SUM_OF_ASSET}, and stol.pin holds \
                     {pinned}: it is not the asset that was pinned, and nothing is kept"
                ),
                1
            ))
        );
    }

    /// `WEAVE-pin`: an asset with the pinned checksum is unpacked and kept
    /// where the server looks, and the workshop goes.
    #[test]
    fn an_asset_with_the_pinned_checksum_is_kept_and_the_workshop_goes() {
        let data = folder("kept");
        let asset = crate::archive::tests::tar_gz("stol", b"binary");
        let fetch = fetch(&data, &sha256(&asset));
        // A workshop a stopped run left is swept first.
        fs::create_dir_all(&fetch.workshop).expect("a left workshop");
        fs::write(fetch.unpacked(), b"left").expect("a left file");
        let made = make(&fetch, &stand_in(&fetch, asset)).map_err(|failed| failed.message);
        let kept = fs::read(&fetch.kept).expect("the kept binary");
        let left = left(&data);
        fs::remove_dir_all(&data).expect("the data folder goes");
        assert_eq!((made, kept.as_slice()), (Ok(()), b"binary".as_slice()));
        assert_eq!(left, ["v1.2.3-rc.1"]);
    }

    /// `WEAVE-pin`: an asset with another checksum is not unpacked, and
    /// nothing of it is left behind.
    #[test]
    fn an_asset_with_another_checksum_is_never_unpacked_and_leaves_nothing() {
        let data = folder("mismatch");
        let fetch = fetch(&data, &"a".repeat(64));
        let archive = fetch.archive();
        let made = make(&fetch, &|words: &[String]| {
            assert_eq!(
                words.first().map(String::as_str),
                Some("gh"),
                "nothing is unpacked"
            );
            fs::write(&archive, b"asset").expect("the asset");
            Ok(())
        })
        .map_err(|failed| failed.message.contains(SUM_OF_ASSET));
        let left = left(&data);
        fs::remove_dir_all(&data).expect("the data folder goes");
        assert_eq!(made, Err(true));
        assert_eq!(left, Vec::<String>::new());
    }

    /// `WEAVE-pin`: a download that fails keeps nothing and leaves nothing.
    #[test]
    fn a_download_that_fails_leaves_nothing() {
        let data = folder("failed");
        let fetch = fetch(&data, SUM_OF_ASSET);
        let made = make(&fetch, &|_: &[String]| Err(Failed::new("gh failed", 4)))
            .map_err(|failed| (failed.message, failed.code));
        let left = left(&data);
        fs::remove_dir_all(&data).expect("the data folder goes");
        assert_eq!(made, Err((String::from("gh failed"), 4)));
        assert_eq!(left, Vec::<String>::new());
    }

    /// `WEAVE-pin`: a download that leaves no asset is a failure that names
    /// the file, and leaves nothing.
    #[test]
    fn a_download_that_leaves_no_asset_is_a_failure_that_names_the_file() {
        let data = folder("empty");
        let fetch = fetch(&data, SUM_OF_ASSET);
        let made = make(&fetch, &|_: &[String]| Ok(()))
            .map_err(|failed| failed.message.contains("aarch64-apple-darwin.tar.gz"));
        let left = left(&data);
        fs::remove_dir_all(&data).expect("the data folder goes");
        assert_eq!(made, Err(true));
        assert_eq!(left, Vec::<String>::new());
    }

    /// What [`make`] does with `fetch` when the download writes `asset`:
    /// its result, the bytes of the binary it kept, if any, and what it
    /// left under `data`, which goes after.
    fn made_with(
        data: &Path,
        fetch: &Fetch,
        asset: &[u8],
    ) -> (Result<(), String>, Option<Vec<u8>>, Vec<String>) {
        let archive = fetch.archive();
        let made = make(fetch, &|_: &[String]| {
            fs::write(&archive, asset).map_err(|err| Failed::new(err.to_string(), 1))
        });
        let kept = fs::read(&fetch.kept).ok();
        let left = left(data);
        fs::remove_dir_all(data).expect("the data folder goes");
        (made.map_err(|failed| failed.message), kept, left)
    }

    /// `WEAVE-pin`: an asset packed as a tar.gz with the pinned checksum is
    /// unpacked in Rust, with no `tar` program, kept where the server looks,
    /// and the workshop goes.
    #[test]
    fn a_tar_gz_asset_with_the_pinned_checksum_is_unpacked_and_kept() {
        let data = folder("tar-gz");
        let asset = crate::archive::tests::tar_gz("stol", b"binary");
        let fetch = fetch(&data, &sha256(&asset));
        assert_eq!(
            made_with(&data, &fetch, &asset),
            (
                Ok(()),
                Some(b"binary".to_vec()),
                vec![String::from("v1.2.3-rc.1")]
            )
        );
    }

    /// `WEAVE-pin`, ADR 0022 point 3: a whole, valid tar.gz whose SHA-256 is
    /// not the pin's is refused with both values named, is never unpacked,
    /// and leaves nothing behind.
    #[test]
    fn a_valid_tar_gz_with_another_checksum_is_refused_and_nothing_is_kept() {
        let data = folder("valid-but-not-pinned");
        let asset = crate::archive::tests::tar_gz("stol", b"binary");
        let fetch = fetch(&data, &"a".repeat(64));
        let (made, kept, left) = made_with(&data, &fetch, &asset);
        assert_eq!(
            (
                made.map_err(|said| said.contains(&sha256(&asset))),
                kept,
                left
            ),
            (Err(true), None, Vec::<String>::new())
        );
    }

    /// The fetch on Windows of a pin of the release `v1.2.3-rc.1` that
    /// holds `sum` for its Windows asset, with the binary's place under
    /// `data`.
    fn fetch_on_windows(data: &Path, sum: &str) -> Fetch {
        let written = format!("v1.2.3-rc.1\n{sum}  stol-v1.2.3-rc.1-x86_64-pc-windows-msvc.zip\n");
        let pin = Pin::read(&written).expect("a pin");
        let built = Built {
            path: pin::binary(data, &pin),
            pin,
            here: false,
        };
        Fetch::of(&built, "windows", "x86_64").expect("a fetch")
    }

    /// Where the server looks for the binary of the release `v1.2.3-rc.1`
    /// under `data`, on the system at hand ([`pin::binary`]).
    fn where_the_server_looks(data: &Path) -> PathBuf {
        let pin = Pin::read("v1.2.3-rc.1\n").expect("a pin");
        pin::binary(data, &pin)
    }

    /// `WEAVE-pin`: on Windows the asset is the release's zip, the binary in
    /// it is `stol.exe`, and it is kept where the server looks for it.
    #[test]
    fn a_fetch_on_windows_takes_stol_exe_out_of_the_zip_and_keeps_it_so() {
        let sum = "a".repeat(64);
        let data = Path::new("d");
        let asset = "stol-v1.2.3-rc.1-x86_64-pc-windows-msvc.zip";
        let shop = data.join("stol").join("v1.2.3-rc.1.fetch");
        let kept = where_the_server_looks(data);
        assert_eq!(
            fetch_on_windows(data, &sum).plan(),
            [
                format!(
                    "gh release download v1.2.3-rc.1 --repo hopecurrent/stol --pattern {asset} \
                     --dir {}",
                    shop.display()
                ),
                format!(
                    "check the SHA-256 of {} is {sum}",
                    shop.join(asset).display()
                ),
                format!(
                    "take stol.exe out of {} as {}",
                    shop.join(asset).display(),
                    shop.join("stol.exe").display()
                ),
                format!(
                    "keep {} as {}",
                    shop.join("stol.exe").display(),
                    kept.display()
                ),
            ]
        );
    }

    /// `WEAVE-pin`: a zip with the pinned checksum is unpacked, its
    /// `stol.exe` kept where the server looks, and the workshop goes.
    #[test]
    fn a_zip_asset_with_the_pinned_checksum_is_unpacked_and_kept_as_stol_exe() {
        let data = folder("zip");
        let asset = crate::archive::tests::zip("stol.exe", b"binary");
        let fetch = fetch_on_windows(&data, &sha256(&asset));
        let kept = where_the_server_looks(&data);
        assert_eq!(
            (fetch.kept.clone(), made_with(&data, &fetch, &asset)),
            (
                kept,
                (
                    Ok(()),
                    Some(b"binary".to_vec()),
                    vec![String::from("v1.2.3-rc.1")]
                )
            )
        );
    }

    /// `WEAVE-pin`, ADR 0022 point 4: on every machine stol is released for,
    /// the binary is kept at exactly the path the server looks for it at,
    /// [`pin::binary`], so a fetched stol is found.
    #[test]
    fn the_binary_is_kept_where_the_server_looks_on_every_released_machine() {
        let machines = [
            ("macos", "aarch64"),
            ("linux", "x86_64"),
            ("linux", "aarch64"),
            ("windows", "x86_64"),
        ];
        let sum = "a".repeat(64);
        let written = machines.iter().fold(
            String::from(
                "v1.2.3
",
            ),
            |pin, (os, arch)| {
                let release = target(os, arch).expect("a release");
                format!(
                    "{pin}{sum}  {}
",
                    asset("v1.2.3", release)
                )
            },
        );
        let pin = Pin::read(&written).expect("a pin");
        let data = Path::new("data");
        let built = Built {
            path: pin::binary(data, &pin),
            pin: pin.clone(),
            here: false,
        };
        let kept: Vec<PathBuf> = machines
            .iter()
            .map(|(os, arch)| Fetch::of(&built, os, arch).expect("a fetch").kept)
            .collect();
        assert_eq!(kept, vec![pin::binary(data, &pin); machines.len()]);
    }

    /// What `parse` makes of `args`.
    fn read(args: &[&str]) -> Result<Options, String> {
        let args: Vec<String> = args.iter().map(|&arg| arg.to_owned()).collect();
        parse(&args).map_err(|failed| failed.message)
    }

    /// `WEAVE-pin`: the command names a data folder by name or by path.
    #[test]
    fn the_options_name_the_data_folder_and_the_plan() {
        assert_eq!(
            read(&["--plan", "--name", "demo", "--data", "/d"]),
            Ok(Options {
                data: Some(PathBuf::from("/d")),
                name: String::from("demo"),
                plan: true,
            })
        );
    }

    /// `WEAVE-pin`: a word the command does not know is refused with the usage.
    #[test]
    fn an_unknown_word_or_a_missing_value_is_refused_with_the_usage() {
        assert_eq!(
            read(&["main"]),
            Err(format!("xtask stol: no option 'main'\n{USAGE}"))
        );
        assert_eq!(
            read(&["--data"]),
            Err(format!("xtask stol: --data needs a folder\n{USAGE}"))
        );
        assert_eq!(
            read(&["--name"]),
            Err(format!("xtask stol: --name needs a name\n{USAGE}"))
        );
        assert_eq!(
            read(&["--name", "a/b"]),
            Err(format!(
                "xtask stol: 'a/b' is not a name for a data folder\n{USAGE}"
            ))
        );
    }
}
