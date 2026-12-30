//! Thin safe wrappers over the few Win32 calls the application needs.

use std::io;
use std::path::Path;
use std::ptr::{null, null_mut};

use serde::{Deserialize, Serialize};
use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_ACCESS_DENIED, ERROR_FILE_NOT_FOUND, ERROR_LOCK_VIOLATION,
    ERROR_PATH_NOT_FOUND, ERROR_SHARING_VIOLATION, HANDLE, INVALID_HANDLE_VALUE, RECT,
};
use windows_sys::Win32::Globalization::GetUserDefaultLocaleName;
use windows_sys::Win32::Storage::FileSystem::{
    BY_HANDLE_FILE_INFORMATION, CreateFileW, DELETE, FILE_ATTRIBUTE_DIRECTORY,
    FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_ID_INFO, FILE_READ_ATTRIBUTES,
    FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, FileIdInfo, FindClose, FindFirstFileW,
    GetFileInformationByHandle, GetFileInformationByHandleEx, GetLogicalDrives,
    GetVolumeInformationByHandleW, MoveFileExW, OPEN_EXISTING, WIN32_FIND_DATAW,
};

use windows_sys::Win32::UI::HiDpi::GetDpiForSystem;
use windows_sys::Win32::UI::WindowsAndMessaging::{SPI_GETWORKAREA, SystemParametersInfoW};

use crate::path::wide;

/// Identifies a file across renames.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fingerprint {
    pub volume: u64,
    pub id_high: u64,
    pub id_low: u64,
    /// The file system keeps `id` unchanged across renames (NTFS, ReFS).
    pub stable: bool,
    pub is_dir: bool,
    pub size: u64,
    pub created: u64,
    pub modified: u64,
}

impl Fingerprint {
    /// Whether `other` is the same file or folder as `self`.
    pub fn matches(&self, other: &Fingerprint) -> bool {
        if self.is_dir != other.is_dir {
            return false;
        }
        if self.stable && other.stable {
            return self.volume == other.volume
                && self.id_high == other.id_high
                && self.id_low == other.id_low;
        }
        // Without stable identifiers, fall back to what a rename preserves.
        // A folder's size and write time change when its content changes.
        self.created == other.created
            && (self.is_dir || (self.size == other.size && self.modified == other.modified))
    }
}

/// What is found at a path right now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Probe {
    /// The name as stored on disk, which may differ in case from the path asked for.
    pub name: String,
    pub attributes: u32,
    pub fingerprint: Fingerprint,
}

struct Handle(HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: the handle was returned by CreateFileW and is closed once.
        unsafe { CloseHandle(self.0) };
    }
}

fn open(path: &[u16], access: u32) -> io::Result<Handle> {
    // SAFETY: `path` is NUL-terminated; the other pointers may be null.
    let handle = unsafe {
        CreateFileW(
            path.as_ptr(),
            access,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            null(),
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
            null_mut(),
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        Err(io::Error::last_os_error())
    } else {
        Ok(Handle(handle))
    }
}

fn is_not_found(error: &io::Error) -> bool {
    matches!(
        error.raw_os_error().map(|c| c as u32),
        Some(ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND)
    )
}

fn join_u32(high: u32, low: u32) -> u64 {
    (u64::from(high) << 32) | u64::from(low)
}

fn find(path: &[u16]) -> io::Result<Option<WIN32_FIND_DATAW>> {
    // SAFETY: WIN32_FIND_DATAW is plain data for which all-zero is valid.
    let mut data: WIN32_FIND_DATAW = unsafe { std::mem::zeroed() };
    // SAFETY: `path` is NUL-terminated and `data` is writable.
    let handle = unsafe { FindFirstFileW(path.as_ptr(), &mut data) };
    if handle == INVALID_HANDLE_VALUE {
        let error = io::Error::last_os_error();
        return if is_not_found(&error) {
            Ok(None)
        } else {
            Err(error)
        };
    }
    // SAFETY: `handle` came from FindFirstFileW.
    unsafe { FindClose(handle) };
    Ok(Some(data))
}

fn name_of(data: &WIN32_FIND_DATAW) -> String {
    let length = data
        .cFileName
        .iter()
        .position(|u| *u == 0)
        .unwrap_or(data.cFileName.len());
    String::from_utf16_lossy(&data.cFileName[..length])
}

fn has_stable_ids(handle: &Handle) -> bool {
    let mut name = [0u16; 32];
    // SAFETY: the buffer length matches; unused outputs are null.
    let ok = unsafe {
        GetVolumeInformationByHandleW(
            handle.0,
            null_mut(),
            0,
            null_mut(),
            null_mut(),
            null_mut(),
            name.as_mut_ptr(),
            name.len() as u32,
        )
    };
    if ok == 0 {
        return false;
    }
    let length = name.iter().position(|u| *u == 0).unwrap_or(name.len());
    matches!(
        String::from_utf16_lossy(&name[..length]).as_str(),
        "NTFS" | "ReFS"
    )
}

fn fingerprint_of(handle: &Handle) -> io::Result<Fingerprint> {
    // SAFETY: plain data, all-zero is valid.
    let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: `handle` is open and `info` is writable.
    if unsafe { GetFileInformationByHandle(handle.0, &mut info) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let mut volume = u64::from(info.dwVolumeSerialNumber);
    let mut id_high = 0;
    let mut id_low = join_u32(info.nFileIndexHigh, info.nFileIndexLow);
    let stable = has_stable_ids(handle) && id_low != 0;

    // Prefer the 128-bit identifier, which ReFS requires.
    // SAFETY: plain data, all-zero is valid.
    let mut wide_id: FILE_ID_INFO = unsafe { std::mem::zeroed() };
    // SAFETY: the buffer is exactly one FILE_ID_INFO.
    let ok = unsafe {
        GetFileInformationByHandleEx(
            handle.0,
            FileIdInfo,
            (&raw mut wide_id).cast(),
            size_of::<FILE_ID_INFO>() as u32,
        )
    };
    if ok != 0 {
        let bytes = wide_id.FileId.Identifier;
        let mut half = [0u8; 8];
        half.copy_from_slice(&bytes[..8]);
        id_low = u64::from_le_bytes(half);
        half.copy_from_slice(&bytes[8..]);
        id_high = u64::from_le_bytes(half);
        volume = wide_id.VolumeSerialNumber;
    }

    let time =
        |t: windows_sys::Win32::Foundation::FILETIME| join_u32(t.dwHighDateTime, t.dwLowDateTime);
    Ok(Fingerprint {
        volume,
        id_high,
        id_low,
        stable,
        is_dir: info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY != 0,
        size: join_u32(info.nFileSizeHigh, info.nFileSizeLow),
        created: time(info.ftCreationTime),
        modified: time(info.ftLastWriteTime),
    })
}

/// Looks at `path` without following links. `None` means nothing is there.
pub fn probe(path: &Path) -> io::Result<Option<Probe>> {
    let units = wide(path)?;
    let Some(data) = find(&units)? else {
        return Ok(None);
    };
    let fingerprint = match open(&units, FILE_READ_ATTRIBUTES) {
        Ok(handle) => fingerprint_of(&handle)?,
        Err(error) if is_not_found(&error) => return Ok(None),
        Err(error) => return Err(error),
    };
    Ok(Some(Probe {
        name: name_of(&data),
        attributes: data.dwFileAttributes,
        fingerprint,
    }))
}

/// Renames within a volume. Fails if `to` already names a different file; it
/// never replaces anything and never falls back to copy-and-delete.
pub fn rename_no_replace(from: &Path, to: &Path) -> io::Result<()> {
    let from = wide(from)?;
    let to = wide(to)?;
    // SAFETY: both strings are NUL-terminated. Flags 0: no replace, no copy.
    if unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), 0) } == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    Ok,
    InUse,
    Denied,
    Missing,
    Other(u32),
}

/// Whether the item can currently be opened for renaming. Nothing is changed:
/// the handle is opened with the DELETE right that a rename needs and closed.
pub fn rename_access(path: &Path) -> Access {
    let Ok(units) = wide(path) else {
        return Access::Missing;
    };
    match open(&units, DELETE) {
        Ok(_) => Access::Ok,
        Err(error) if is_not_found(&error) => Access::Missing,
        Err(error) => match error.raw_os_error().map(|c| c as u32) {
            Some(ERROR_SHARING_VIOLATION | ERROR_LOCK_VIOLATION) => Access::InUse,
            Some(ERROR_ACCESS_DENIED) => Access::Denied,
            code => Access::Other(code.unwrap_or(0)),
        },
    }
}

/// Roots of the mounted drives, such as `C:\`. Does not touch the drives.
pub fn logical_drives() -> Vec<String> {
    // SAFETY: the call takes no arguments.
    let mask = unsafe { GetLogicalDrives() };
    (0..26u8)
        .filter(|i| mask & (1 << i) != 0)
        .map(|i| format!("{}:\\", char::from(b'A' + i)))
        .collect()
}

/// The user's locale, for example `zh-TW`.
pub fn user_locale_name() -> Option<String> {
    // LOCALE_NAME_MAX_LENGTH
    let mut buffer = [0u16; 85];
    // SAFETY: the length passed matches the buffer.
    let length = unsafe { GetUserDefaultLocaleName(buffer.as_mut_ptr(), buffer.len() as i32) };
    let length = usize::try_from(length).ok()?.checked_sub(1)?;
    Some(String::from_utf16_lossy(&buffer[..length]))
}

/// The part of the primary screen not covered by the taskbar, in logical
/// (DPI independent) pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WorkArea {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// Only meaningful in a DPI-aware process, which the application manifest makes.
pub fn primary_work_area() -> Option<WorkArea> {
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    // SAFETY: SPI_GETWORKAREA writes one RECT to the pointer it is given.
    let ok = unsafe { SystemParametersInfoW(SPI_GETWORKAREA, 0, (&raw mut rect).cast(), 0) };
    // SAFETY: the call takes no arguments.
    let dpi = unsafe { GetDpiForSystem() };
    if ok == 0 || dpi == 0 {
        return None;
    }
    let scale = dpi as f32 / 96.0;
    Some(WorkArea {
        x: rect.left as f32 / scale,
        y: rect.top as f32 / scale,
        width: (rect.right - rect.left) as f32 / scale,
        height: (rect.bottom - rect.top) as f32 / scale,
    })
}
