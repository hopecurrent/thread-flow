// SPDX-License-Identifier: LicenseRef-Proprietary
//! Windows' own calls, through Microsoft's bindings (`windows-sys`), each in
//! a small safe function. This is the one module of the workspace where
//! `unsafe` is allowed
//! (`design/decisions/0026-the-windows-file-calls-windows-itself.md`), and
//! its rules are these:
//!
//! - each `unsafe` block does one thing, and its `// SAFETY:` comment says
//!   why that is sound;
//! - a handle Windows gives becomes an [`OwnedHandle`] or a [`File`] in the
//!   next statement, and memory Windows allocates is held by [`Local`],
//!   which frees it;
//! - no raw handle or pointer leaves the function that made it, except
//!   inside one of those owning types;
//! - what safe Rust can do is done outside: the access list Windows is
//!   given, and the one it gives back, are bytes that `access.rs` builds and
//!   reads with every bound checked.

use std::ffi::c_void;
use std::fs::File;
use std::io;
use std::mem::{size_of, size_of_val};
use std::os::windows::ffi::OsStrExt as _;
use std::os::windows::io::{
    AsRawHandle as _, FromRawHandle as _, HandleOrInvalid, HandleOrNull, OwnedHandle,
};
use std::path::{Component, Path, Prefix};
use std::ptr;

use windows_sys::Win32::Foundation::{
    ERROR_NO_MORE_FILES, ERROR_SUCCESS, FILETIME, LocalFree, WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows_sys::Win32::Security::Authorization::{
    GetSecurityInfo, SE_FILE_OBJECT, SetSecurityInfo,
};
use windows_sys::Win32::Security::{
    DACL_SECURITY_INFORMATION, GetSecurityDescriptorLength, GetTokenInformation,
    OWNER_SECURITY_INFORMATION, PROTECTED_DACL_SECURITY_INFORMATION, SECURITY_ATTRIBUTES,
    TOKEN_QUERY, TokenUser,
};
use windows_sys::Win32::Storage::FileSystem::{
    CREATE_NEW, CreateDirectoryW, CreateFileW, DELETE, FILE_ATTRIBUTE_NORMAL,
    FILE_DISPOSITION_INFO, FILE_FLAG_OPEN_REPARSE_POINT, FILE_GENERIC_WRITE, FILE_READ_ATTRIBUTES,
    FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, FileDispositionInfo,
    SetFileInformationByHandle,
};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetProcessTimes, OpenProcess, OpenProcessToken,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE, TerminateProcess,
    WaitForSingleObject,
};

use super::access::Descriptor;

// Paths -----------------------------------------------------------------

/// `path` as Windows' calls take it: made whole (`std::path::absolute`,
/// which resolves `.` and `..`), in the verbatim form `\\?\`, which has no
/// limit of 260 characters, and ended by a zero. A path in that form, as
/// the hub gives it, stays as it is.
fn wide(path: &Path) -> io::Result<Vec<u16>> {
    let whole = std::path::absolute(path)?;
    let units: Vec<u16> = whole.as_os_str().encode_wide().collect();
    let mut wide: Vec<u16> = match whole.components().next() {
        Some(Component::Prefix(prefix)) => match prefix.kind() {
            Prefix::Disk(_) => r"\\?\".encode_utf16().chain(units).collect(),
            // `\\server\share` becomes `\\?\UNC\server\share`.
            Prefix::UNC(..) => r"\\?\UNC"
                .encode_utf16()
                .chain(units.into_iter().skip(1))
                .collect(),
            _ => units,
        },
        _ => units,
    };
    if wide.contains(&0) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "a path holds a zero character",
        ));
    }
    wide.push(0);
    Ok(wide)
}

/// The length of a structure as Windows' calls take it.
fn length_of<T>() -> io::Result<u32> {
    u32::try_from(size_of::<T>()).map_err(io::Error::other)
}

/// An error Windows returned as a value rather than set as the last error.
fn returned(code: u32) -> io::Error {
    io::Error::from_raw_os_error(code.cast_signed())
}

// Memory Windows allocates ---------------------------------------------

/// Memory Windows allocated with `LocalAlloc` and handed to this module,
/// freed once, when this is dropped. It is never cloned and its address
/// never leaves this module.
struct Local(ptr::NonNull<c_void>);

impl Drop for Local {
    fn drop(&mut self) {
        // SAFETY: only `read_descriptor` makes a `Local`, from the address a
        // successful `GetSecurityInfo` returned, which Windows documents as
        // freed with `LocalFree`; this is the one owner, so it is freed once.
        let _still_held = unsafe { LocalFree(self.0.as_ptr()) };
    }
}

// This account ----------------------------------------------------------

/// The access token of this process, open to be read.
fn process_token() -> io::Result<OwnedHandle> {
    // SAFETY: `GetCurrentProcess` takes nothing and returns a pseudo-handle
    // that stands for this process and needs no closing.
    let this = unsafe { GetCurrentProcess() };
    let mut raw = ptr::null_mut();
    // SAFETY: `this` is the pseudo-handle above; `raw` is a valid place for
    // the handle Windows writes, and lives across the call.
    let opened = unsafe { OpenProcessToken(this, TOKEN_QUERY, &raw mut raw) };
    if opened == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the call succeeded, so `raw` is a new handle to the token that
    // nothing else holds; the `OwnedHandle` is its one owner and closes it.
    Ok(unsafe { OwnedHandle::from_raw_handle(raw) })
}

/// The bytes of this account's security identifier (SID): the user of this
/// process's own token, which is the account whatever the token's default
/// owner is (an elevated process's default owner is the Administrators
/// group; `design/seams/system.md`, "Known differences").
pub(crate) fn this_account() -> io::Result<Vec<u8>> {
    let token = process_token()?;
    // `TOKEN_USER` is a SID's address and its attributes, and the SID, of at
    // most 68 bytes, follows them: 256 bytes hold it, aligned as Windows
    // needs, since the first field is an address.
    let mut words = [0_usize; 256 / size_of::<usize>()];
    let room = u32::try_from(size_of_val(&words)).map_err(io::Error::other)?;
    let mut written = 0_u32;
    // SAFETY: the token handle is borrowed from `token`, open across the
    // call; `words` is `room` writable bytes, aligned for `TOKEN_USER`, and
    // `written` a valid place; Windows writes no more than `room` bytes.
    let done = unsafe {
        GetTokenInformation(
            token.as_raw_handle(),
            TokenUser,
            words.as_mut_ptr().cast(),
            room,
            &raw mut written,
        )
    };
    if done == 0 {
        return Err(io::Error::last_os_error());
    }
    // The SID's address points into `words`: as an offset from its start it
    // is read without following any pointer.
    let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_ne_bytes()).collect();
    let address = bytes
        .get(..size_of::<usize>())
        .and_then(|first| <[u8; size_of::<usize>()]>::try_from(first).ok())
        .map(usize::from_ne_bytes);
    let end = usize::try_from(written).map_err(io::Error::other)?;
    address
        .and_then(|address| address.checked_sub(words.as_ptr().addr()))
        .and_then(|at| bytes.get(at..end.min(bytes.len())))
        .map(<[u8]>::to_vec)
        .ok_or_else(|| io::Error::other("Windows gave this account's identifier outside its room"))
}

// Files and folders -----------------------------------------------------

/// `descriptor` as the attributes of an object being made, with no handle
/// to inherit. The address in it is the descriptor's, so it is used only
/// while `descriptor` lives.
fn attributes(descriptor: &Descriptor) -> io::Result<SECURITY_ATTRIBUTES> {
    Ok(SECURITY_ATTRIBUTES {
        nLength: length_of::<SECURITY_ATTRIBUTES>()?,
        lpSecurityDescriptor: descriptor.words().as_ptr().cast_mut().cast(),
        bInheritHandle: 0,
    })
}

/// Makes the new file `path` with `descriptor` as its owner and access
/// list, in the one call that makes it, and opens it to be written. A file
/// or a link already at `path` is never opened: the call fails.
pub(crate) fn create_file(path: &Path, descriptor: &Descriptor) -> io::Result<File> {
    let name = wide(path)?;
    let attributes = attributes(descriptor)?;
    // SAFETY: `name` ends in a zero and lives across the call; `attributes`
    // points at `descriptor`, a whole self-relative security descriptor
    // (`Descriptor`'s invariant), which lives across the call and which
    // Windows only reads; no template handle is given; `CREATE_NEW` makes a
    // new file or fails, and `FILE_FLAG_OPEN_REPARSE_POINT` never follows a
    // link at `path`.
    let raw = unsafe {
        CreateFileW(
            name.as_ptr(),
            FILE_GENERIC_WRITE | FILE_READ_ATTRIBUTES | DELETE,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            &raw const attributes,
            CREATE_NEW,
            FILE_ATTRIBUTE_NORMAL | FILE_FLAG_OPEN_REPARSE_POINT,
            ptr::null_mut(),
        )
    };
    // SAFETY: `raw` is what `CreateFileW` returned: a new handle nothing
    // else holds, or `INVALID_HANDLE_VALUE`, which the conversion below
    // turns into an error without closing it.
    let handle = unsafe { HandleOrInvalid::from_raw_handle(raw) };
    OwnedHandle::try_from(handle)
        .map(File::from)
        .map_err(|_| io::Error::last_os_error())
}

/// Makes the one new folder `path` with `descriptor` as its owner and
/// access list, in the one call that makes it. Something already at `path`
/// is never taken: the call fails.
pub(crate) fn create_folder(path: &Path, descriptor: &Descriptor) -> io::Result<()> {
    let name = wide(path)?;
    let attributes = attributes(descriptor)?;
    // SAFETY: `name` ends in a zero and lives across the call; `attributes`
    // points at `descriptor`, a whole self-relative security descriptor
    // (`Descriptor`'s invariant), which lives across the call and which
    // Windows only reads.
    let made = unsafe { CreateDirectoryW(name.as_ptr(), &raw const attributes) };
    if made == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

/// The owner and the access list of the file or folder `file` holds open,
/// as the bytes of a self-relative security descriptor, read through the
/// handle, never through a path.
pub(crate) fn read_descriptor(file: &File) -> io::Result<Vec<u8>> {
    let mut found = ptr::null_mut();
    // SAFETY: the handle is borrowed from `file`, open across the call; the
    // places for the owner, group and lists are null, which the call allows
    // when the descriptor itself is asked for; `found` is a valid place for
    // the address of the descriptor Windows allocates.
    let code = unsafe {
        GetSecurityInfo(
            file.as_raw_handle(),
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
            &raw mut found,
        )
    };
    if code != ERROR_SUCCESS {
        return Err(returned(code));
    }
    let held = ptr::NonNull::new(found)
        .map(Local)
        .ok_or_else(|| io::Error::other("Windows gave no security descriptor"))?;
    // Every descriptor starts with a header of at least 20 bytes, whose
    // fourth byte holds the flag `SE_SELF_RELATIVE` (0x80 in the high byte
    // of the control word): only a self-relative one is one run of bytes.
    // SAFETY: `held` is a descriptor Windows allocated and that lives until
    // `held` is dropped; its first four bytes are always there, and are
    // only read.
    let head = unsafe { std::slice::from_raw_parts(held.0.as_ptr().cast::<u8>(), 4) };
    if head.get(3).is_none_or(|high| high & 0x80 == 0) {
        return Err(io::Error::other(
            "Windows gave a security descriptor that is not in one piece",
        ));
    }
    // SAFETY: `held` is a valid descriptor that lives across the call, which
    // only reads it.
    let length = unsafe { GetSecurityDescriptorLength(held.0.as_ptr()) };
    let length = usize::try_from(length).map_err(io::Error::other)?;
    // SAFETY: a self-relative descriptor is `length` bytes in one run from
    // its start, all in the allocation `held` owns, which lives while the
    // bytes are copied out and is not written meanwhile.
    let bytes = unsafe { std::slice::from_raw_parts(held.0.as_ptr().cast::<u8>(), length) };
    Ok(bytes.to_vec())
}

/// Sets the owner and the access list of the file or folder `file` holds
/// open to `descriptor`'s, with the list protected from what the folder
/// above would give it. On a folder, Windows passes the list's inheritable
/// entry down to what inside takes its entries from it.
pub(crate) fn write_descriptor(file: &File, descriptor: &Descriptor) -> io::Result<()> {
    let start = descriptor.words().as_ptr().cast::<u8>();
    let owner = start.wrapping_add(descriptor.owner_at());
    let list = start.wrapping_add(descriptor.list_at());
    // SAFETY: the handle is borrowed from `file`, open across the call;
    // `owner` and `list` point at a whole SID and a whole access list inside
    // `descriptor` (`Descriptor`'s invariant), which lives across the call
    // and which Windows only reads; no group or system list is given.
    let code = unsafe {
        SetSecurityInfo(
            file.as_raw_handle(),
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION
                | DACL_SECURITY_INFORMATION
                | PROTECTED_DACL_SECURITY_INFORMATION,
            owner.cast_mut().cast(),
            ptr::null_mut(),
            list.cast(),
            ptr::null(),
        )
    };
    if code == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(returned(code))
    }
}

/// Deletes the file `file` holds open, through its handle, when the last
/// handle to it closes: the file the handle holds, never another put at its
/// path. The handle must have been opened with the right to delete.
pub(crate) fn delete_when_closed(file: &File) -> io::Result<()> {
    let delete = FILE_DISPOSITION_INFO { DeleteFile: 1 };
    let size = length_of::<FILE_DISPOSITION_INFO>()?;
    // SAFETY: the handle is borrowed from `file`, open across the call;
    // `delete` is a whole `FILE_DISPOSITION_INFO` of `size` bytes that
    // lives across the call, and which Windows only reads.
    let done = unsafe {
        SetFileInformationByHandle(
            file.as_raw_handle(),
            FileDispositionInfo,
            (&raw const delete).cast(),
            size,
        )
    };
    if done == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

// Processes -------------------------------------------------------------

/// A process held open: while this lives Windows gives its id to no other
/// process, so what is done through it is done to this one.
#[derive(Debug)]
pub(crate) struct Process(OwnedHandle);

impl Process {
    /// The process `id`, held open to read when it started, to end it, and
    /// to wait for it.
    pub(crate) fn open(id: u32) -> io::Result<Process> {
        // SAFETY: the call takes plain values and returns a new handle or
        // null.
        let raw = unsafe {
            OpenProcess(
                PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
                0,
                id,
            )
        };
        // SAFETY: `raw` is what `OpenProcess` returned: a new handle nothing
        // else holds, or null, which the conversion below turns into an
        // error.
        let handle = unsafe { HandleOrNull::from_raw_handle(raw) };
        OwnedHandle::try_from(handle)
            .map(Process)
            .map_err(|_| io::Error::last_os_error())
    }

    /// When the process was made, in 100-nanosecond steps since 1601-01-01
    /// in UTC, as Windows keeps it.
    pub(crate) fn made(&self) -> io::Result<u64> {
        let mut made = FILETIME::default();
        let (mut ended, mut kernel, mut user) = (
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
        );
        // SAFETY: the handle is borrowed from `self`, open across the call;
        // the four places are valid `FILETIME`s that live across it.
        let done = unsafe {
            GetProcessTimes(
                self.0.as_raw_handle(),
                &raw mut made,
                &raw mut ended,
                &raw mut kernel,
                &raw mut user,
            )
        };
        if done == 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(u64::from(made.dwHighDateTime) << 32 | u64::from(made.dwLowDateTime))
        }
    }

    /// Ends the process at once.
    pub(crate) fn end(&self) -> io::Result<()> {
        // SAFETY: the handle is borrowed from `self`, open across the call,
        // with the right to end the process.
        let done = unsafe { TerminateProcess(self.0.as_raw_handle(), 1) };
        if done == 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(())
        }
    }

    /// Whether the process has ended, without waiting.
    pub(crate) fn has_ended(&self) -> io::Result<bool> {
        // SAFETY: the handle is borrowed from `self`, open across the call,
        // with the right to wait on it; a wait of 0 returns at once.
        let state = unsafe { WaitForSingleObject(self.0.as_raw_handle(), 0) };
        match state {
            WAIT_OBJECT_0 => Ok(true),
            WAIT_TIMEOUT => Ok(false),
            _ => Err(io::Error::last_os_error()),
        }
    }
}

/// Each process that runs now, as its id and its parent's id, from one
/// snapshot of the process table. A parent's id is the one it had when the
/// child started: the parent may have ended since, and its id be another's.
pub(crate) fn processes() -> io::Result<Vec<(u32, u32)>> {
    // SAFETY: the call takes plain values and returns a new handle or
    // `INVALID_HANDLE_VALUE`.
    let raw = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    // SAFETY: `raw` is what `CreateToolhelp32Snapshot` returned: a new handle
    // nothing else holds, or `INVALID_HANDLE_VALUE`, which the conversion
    // below turns into an error.
    let snapshot = unsafe { HandleOrInvalid::from_raw_handle(raw) };
    let snapshot = OwnedHandle::try_from(snapshot).map_err(|_| io::Error::last_os_error())?;
    let mut entry = PROCESSENTRY32W {
        dwSize: length_of::<PROCESSENTRY32W>()?,
        ..PROCESSENTRY32W::default()
    };
    let mut found = Vec::new();
    // SAFETY: the snapshot handle is borrowed from `snapshot`, open across
    // the call; `entry` is a whole `PROCESSENTRY32W` whose size field is
    // set, as the call needs, and which lives across it.
    let mut more = unsafe { Process32FirstW(snapshot.as_raw_handle(), &raw mut entry) };
    while more != 0 {
        found.push((entry.th32ProcessID, entry.th32ParentProcessID));
        // SAFETY: as for `Process32FirstW` above.
        more = unsafe { Process32NextW(snapshot.as_raw_handle(), &raw mut entry) };
    }
    let last = io::Error::last_os_error();
    if last.raw_os_error() == Some(ERROR_NO_MORE_FILES.cast_signed()) {
        Ok(found)
    } else {
        Err(last)
    }
}
