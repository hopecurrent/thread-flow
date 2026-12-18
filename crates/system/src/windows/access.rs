// SPDX-License-Identifier: LicenseRef-Proprietary
//! An owner and an access list as Windows keeps them, in bytes: the one
//! that leaves a file or a folder to this account alone, and the reading of
//! one Windows gives back (`design/seams/system.md`, "A file only this
//! account reads"). Safe Rust only: every length and offset is checked
//! before it is used. The calls that hand these bytes to Windows are in
//! `calls.rs`
//! (`design/decisions/0026-the-windows-file-calls-windows-itself.md`).
//!
//! The layouts are Windows' own, little-endian: a self-relative security
//! descriptor (`SECURITY_DESCRIPTOR_RELATIVE`), a SID, an access list
//! (`ACL`) and its entries (`ACE_HEADER`, `ACCESS_ALLOWED_ACE`).

use std::fmt;

/// `SE_DACL_PRESENT`: the descriptor has an access list. Without one,
/// every account may open the object.
const LIST_PRESENT: u16 = 0x0004;
/// `SE_DACL_PROTECTED`: the list takes no entries from the folder above.
const LIST_PROTECTED: u16 = 0x1000;
/// `SE_SELF_RELATIVE`: the descriptor is one run of bytes.
const SELF_RELATIVE: u16 = 0x8000;
/// `ACL_REVISION`.
const LIST_REVISION: u8 = 2;
/// `ACCESS_ALLOWED_ACE_TYPE`.
const ALLOWS: u8 = 0;
/// `ACCESS_DENIED_ACE_TYPE`: an entry that takes rights away, which lets
/// no one in.
const DENIES: u8 = 1;
/// `OBJECT_INHERIT_ACE`: files made inside take the entry.
const TO_FILES: u8 = 0x01;
/// `CONTAINER_INHERIT_ACE`: folders made inside take the entry.
const TO_FOLDERS: u8 = 0x02;
/// `NO_PROPAGATE_INHERIT_ACE`: what is made inside takes the entry, and
/// passes it no further.
const NOT_FURTHER: u8 = 0x04;
/// `INHERIT_ONLY_ACE`: the entry is only for what is made inside.
const ONLY_INSIDE: u8 = 0x08;
/// `INHERITED_ACE`: the entry came from the folder above.
const INHERITED: u8 = 0x10;
/// `FILE_ALL_ACCESS`: full control of a file or a folder.
const FULL_CONTROL: u32 = 0x001F_01FF;
/// The length of a self-relative descriptor's header.
const HEADER: usize = 20;

/// A security identifier (SID), as Windows lays one out: revision 1, the
/// count of its parts, six bytes of authority, and the parts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Sid(Vec<u8>);

impl Sid {
    /// The whole SID at the start of `bytes`, when there is one.
    pub(crate) fn read(bytes: &[u8]) -> Option<Sid> {
        let parts = *bytes.get(1)?;
        if *bytes.first()? != 1 || parts > 15 {
            return None;
        }
        bytes
            .get(..8 + 4 * usize::from(parts))
            .map(|sid| Sid(sid.to_vec()))
    }

    /// `S-1-5-32-544`, the group Administrators, whose members may take any
    /// file on the device (`design/seams/system.md`).
    fn administrators() -> Sid {
        Sid(vec![1, 2, 0, 0, 0, 0, 0, 5, 32, 0, 0, 0, 0x20, 0x02, 0, 0])
    }

    /// The SID's length in bytes, at most 68.
    fn length(&self) -> u16 {
        8 + 4 * u16::from(self.0.get(1).copied().unwrap_or(0))
    }
}

/// `S-1-5-21-…`, as `icacls` takes it after a `*`.
impl fmt::Display for Sid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let revision = self.0.first().copied().unwrap_or(0);
        let authority = self
            .0
            .get(2..8)
            .unwrap_or_default()
            .iter()
            .fold(0_u64, |sum, byte| sum << 8 | u64::from(*byte));
        write!(f, "S-{revision}-{authority}")?;
        for part in self.0.get(8..).unwrap_or_default().as_chunks::<4>().0 {
            write!(f, "-{}", u32::from_le_bytes(*part))?;
        }
        Ok(())
    }
}

/// What the descriptor is for: a folder's one entry also goes to what is
/// made inside it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    File,
    Folder,
}

/// A self-relative security descriptor whose owner is one account and whose
/// access list is protected and holds one entry, that account's full
/// control; a folder's entry goes to the files and folders made inside it.
///
/// Its invariant, which `calls.rs` relies on: the words are a whole,
/// well-formed self-relative descriptor; the owner is a whole SID at
/// [`Descriptor::owner_at`], and the list a whole access list at
/// [`Descriptor::list_at`], both inside the words. Only
/// [`Descriptor::only`] makes one, and nothing changes one after.
#[derive(Debug)]
pub(crate) struct Descriptor {
    /// In words of four bytes, so the list is aligned as Windows needs.
    words: Vec<u32>,
    list_at: usize,
}

impl Descriptor {
    /// The descriptor that leaves an object of `kind` to `account` alone.
    pub(crate) fn only(account: &Sid, kind: Kind) -> Descriptor {
        let sid = account.length();
        let entry = 8 + sid;
        let list = 8 + entry;
        // `HEADER` is 20, so this is at most 88.
        let list_at = 20 + sid;
        let mut bytes = Vec::with_capacity(usize::from(list_at + list));
        // The header: revision 1, its control word, then where the owner,
        // the group (none), the system list (none) and the access list are.
        bytes.extend([1, 0]);
        bytes.extend((SELF_RELATIVE | LIST_PRESENT | LIST_PROTECTED).to_le_bytes());
        bytes.extend(20_u32.to_le_bytes());
        bytes.extend(0_u32.to_le_bytes());
        bytes.extend(0_u32.to_le_bytes());
        bytes.extend(u32::from(list_at).to_le_bytes());
        bytes.extend(&account.0);
        // The access list: its revision, its length, one entry.
        bytes.extend([LIST_REVISION, 0]);
        bytes.extend(list.to_le_bytes());
        bytes.extend(1_u16.to_le_bytes());
        bytes.extend(0_u16.to_le_bytes());
        // The entry: it allows, to what is made inside when on a folder,
        // full control, to the account.
        let flags = match kind {
            Kind::File => 0,
            Kind::Folder => TO_FILES | TO_FOLDERS,
        };
        bytes.extend([ALLOWS, flags]);
        bytes.extend(entry.to_le_bytes());
        bytes.extend(FULL_CONTROL.to_le_bytes());
        bytes.extend(&account.0);
        // Every part's length is a multiple of four, so every byte lands
        // in a word.
        let words = bytes
            .chunks(4)
            .map(|part| {
                let mut four = [0_u8; 4];
                for (to, from) in four.iter_mut().zip(part) {
                    *to = *from;
                }
                u32::from_ne_bytes(four)
            })
            .collect();
        Descriptor {
            words,
            list_at: usize::from(list_at),
        }
    }

    /// The descriptor's words.
    pub(crate) fn words(&self) -> &[u32] {
        &self.words
    }

    /// Where the owner's SID starts, in bytes.
    pub(crate) fn owner_at(&self) -> usize {
        HEADER
    }

    /// Where the access list starts, in bytes.
    pub(crate) fn list_at(&self) -> usize {
        self.list_at
    }
}

/// Why an owner and an access list do not leave an object to the account
/// alone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Fault {
    /// No access list at all: every account may open it, as on a device
    /// that keeps none (FAT, exFAT).
    NoList,
    /// Entries for others given to it directly; their SIDs, to name them.
    Listed(Vec<Sid>),
    /// Entries for others, every one taken from the folder above.
    FromAbove,
    /// The owner is another account, which may change the list.
    Owner,
    /// A folder whose entry for the account does not go to what is made
    /// inside it, so what is made there takes the device's default list.
    NotPassedDown,
    /// Bytes that are not a whole descriptor.
    Unreadable,
}

/// A little-endian `u16` at `at`.
fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    let two = bytes.get(at..at.checked_add(2)?)?;
    Some(u16::from_le_bytes(<[u8; 2]>::try_from(two).ok()?))
}

/// A little-endian `u32` at `at`, as an offset.
fn offset_at(bytes: &[u8], at: usize) -> Option<usize> {
    let four = bytes.get(at..at.checked_add(4)?)?;
    usize::try_from(u32::from_le_bytes(<[u8; 4]>::try_from(four).ok()?)).ok()
}

/// One entry of an access list: its type, its flags, and the SID it names
/// when its type names one where an allowing or denying entry does.
struct Entry {
    kind: u8,
    flags: u8,
    sid: Option<Sid>,
}

/// The entries of the access list at `at` in `bytes`, or none when the
/// list is not whole.
fn entries(bytes: &[u8], at: usize) -> Option<Vec<Entry>> {
    let size = usize::from(u16_at(bytes, at.checked_add(2)?)?);
    let count = u16_at(bytes, at.checked_add(4)?)?;
    let list = bytes.get(at..at.checked_add(size)?)?;
    let mut found = Vec::with_capacity(usize::from(count));
    let mut next = 8;
    for _ in 0..count {
        let kind = *list.get(next)?;
        let flags = *list.get(next + 1)?;
        let length = usize::from(u16_at(list, next + 2)?);
        let entry = list.get(next..next.checked_add(length)?)?;
        if length < 8 {
            return None;
        }
        let sid = match kind {
            ALLOWS | DENIES => Some(Sid::read(entry.get(8..)?)?),
            _ => None,
        };
        found.push(Entry { kind, flags, sid });
        next += length;
    }
    Some(found)
}

/// Whether the self-relative descriptor `bytes` leaves an object of `kind`
/// to `account` alone: its owner is the account, or the group
/// Administrators, whose members may take any file anyway; it has an
/// access list, and every entry that lets anyone in is the account's; and
/// on a folder, an entry of the account's goes to the files and folders
/// made inside. An entry that denies lets no one in, and is not counted.
pub(crate) fn judge(bytes: &[u8], account: &Sid, kind: Kind) -> Result<(), Fault> {
    let control = u16_at(bytes, 2).ok_or(Fault::Unreadable)?;
    if control & SELF_RELATIVE == 0 {
        return Err(Fault::Unreadable);
    }
    let owner = offset_at(bytes, 4)
        .and_then(|at| bytes.get(at..))
        .and_then(Sid::read)
        .ok_or(Fault::Unreadable)?;
    let list_at = offset_at(bytes, 16).ok_or(Fault::Unreadable)?;
    if control & LIST_PRESENT == 0 || list_at == 0 {
        return Err(Fault::NoList);
    }
    let entries = entries(bytes, list_at).ok_or(Fault::Unreadable)?;
    let others: Vec<&Entry> = entries
        .iter()
        .filter(|entry| entry.kind != DENIES && entry.sid.as_ref() != Some(account))
        .collect();
    if !others.is_empty() {
        if others.iter().all(|entry| entry.flags & INHERITED != 0) {
            return Err(Fault::FromAbove);
        }
        return Err(Fault::Listed(
            others
                .iter()
                .filter(|entry| entry.flags & INHERITED == 0)
                .filter_map(|entry| entry.sid.clone())
                .collect(),
        ));
    }
    if owner != *account && owner != Sid::administrators() {
        return Err(Fault::Owner);
    }
    let passed_down = entries.iter().any(|entry| {
        entry.kind == ALLOWS
            && entry.flags & (TO_FILES | TO_FOLDERS) == TO_FILES | TO_FOLDERS
            && entry.flags & NOT_FURTHER == 0
    });
    let applies_here = entries
        .iter()
        .any(|entry| entry.kind == ALLOWS && entry.flags & ONLY_INSIDE == 0);
    if kind == Kind::Folder && !(passed_down && applies_here) {
        return Err(Fault::NotPassedDown);
    }
    Ok(())
}
