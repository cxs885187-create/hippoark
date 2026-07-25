use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use zeroize::Zeroize;

use crate::{MASTER_KEY_LENGTH, MasterKey, ProtectedBlob, SecretError};

pub(crate) fn load_or_create(path: &Path) -> Result<MasterKey, SecretError> {
    if path.exists() {
        return load(path);
    }

    let parent = path.parent().ok_or(SecretError::StorageIo)?;
    fs::create_dir_all(parent).map_err(|_| SecretError::StorageIo)?;

    let mut bytes = [0_u8; MASTER_KEY_LENGTH];
    getrandom::fill(&mut bytes).map_err(|_| SecretError::RandomGeneration)?;
    let master_key = MasterKey::from_bytes(bytes);
    bytes.zeroize();
    let protected = protect_for_current_user(&master_key)?;

    match write_atomically(path, protected.as_bytes()) {
        Ok(()) => Ok(master_key),
        Err(AtomicWriteError::DestinationExists) => load(path),
        Err(AtomicWriteError::Io) => Err(SecretError::StorageIo),
    }
}

fn load(path: &Path) -> Result<MasterKey, SecretError> {
    let bytes = fs::read(path).map_err(|_| SecretError::StorageIo)?;
    unprotect_for_current_user(&ProtectedBlob::new(bytes))
}

enum AtomicWriteError {
    DestinationExists,
    Io,
}

fn write_atomically(path: &Path, bytes: &[u8]) -> Result<(), AtomicWriteError> {
    let temp_path = unique_temp_path(path).map_err(|_| AtomicWriteError::Io)?;
    let result = (|| {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp_path)
            .map_err(|_| AtomicWriteError::Io)?;
        file.write_all(bytes).map_err(|_| AtomicWriteError::Io)?;
        file.flush().map_err(|_| AtomicWriteError::Io)?;
        file.sync_all().map_err(|_| AtomicWriteError::Io)?;
        drop(file);

        publish_new_file(&temp_path, path)
    })();

    if temp_path.exists() {
        let _ = fs::remove_file(&temp_path);
    }
    result
}

#[cfg(windows)]
fn publish_new_file(temp_path: &Path, path: &Path) -> Result<(), AtomicWriteError> {
    use std::io;
    use std::iter;
    use std::os::windows::ffi::OsStrExt;

    use windows_sys::Win32::Foundation::{ERROR_ALREADY_EXISTS, ERROR_FILE_EXISTS};
    use windows_sys::Win32::Storage::FileSystem::{MOVEFILE_WRITE_THROUGH, MoveFileExW};

    let temp_wide = temp_path
        .as_os_str()
        .encode_wide()
        .chain(iter::once(0))
        .collect::<Vec<_>>();
    let path_wide = path
        .as_os_str()
        .encode_wide()
        .chain(iter::once(0))
        .collect::<Vec<_>>();
    // SAFETY: both paths are live, NUL-terminated UTF-16 buffers. Omitting the
    // replace-existing flag is required to preserve the first published key.
    let moved = unsafe {
        MoveFileExW(
            temp_wide.as_ptr(),
            path_wide.as_ptr(),
            MOVEFILE_WRITE_THROUGH,
        )
    };
    if moved == 0 {
        let code = io::Error::last_os_error().raw_os_error();
        return match code {
            Some(code)
                if code == ERROR_ALREADY_EXISTS as i32 || code == ERROR_FILE_EXISTS as i32 =>
            {
                Err(AtomicWriteError::DestinationExists)
            }
            _ => Err(AtomicWriteError::Io),
        };
    }

    flush_parent_directory(path.parent().ok_or(AtomicWriteError::Io)?)
}

#[cfg(windows)]
fn flush_parent_directory(parent: &Path) -> Result<(), AtomicWriteError> {
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;

    use windows_sys::Win32::Storage::FileSystem::{FILE_FLAG_BACKUP_SEMANTICS, FlushFileBuffers};

    let directory = OpenOptions::new()
        .write(true)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
        .open(parent)
        .map_err(|_| AtomicWriteError::Io)?;
    // SAFETY: directory owns a valid handle opened with backup semantics for this call.
    let flushed = unsafe { FlushFileBuffers(directory.as_raw_handle().cast()) };
    if flushed == 0 {
        Err(AtomicWriteError::Io)
    } else {
        Ok(())
    }
}

#[cfg(not(windows))]
fn publish_new_file(temp_path: &Path, path: &Path) -> Result<(), AtomicWriteError> {
    match fs::rename(temp_path, path) {
        Ok(()) => Ok(()),
        Err(_) if path.exists() => Err(AtomicWriteError::DestinationExists),
        Err(_) => Err(AtomicWriteError::Io),
    }
}

fn unique_temp_path(path: &Path) -> Result<PathBuf, SecretError> {
    let file_name = path.file_name().ok_or(SecretError::StorageIo)?;
    for _ in 0..16 {
        let mut random = [0_u8; 8];
        getrandom::fill(&mut random).map_err(|_| SecretError::RandomGeneration)?;
        let suffix = random
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        let candidate =
            path.with_file_name(format!("{}.tmp-{suffix}", file_name.to_string_lossy()));
        if !candidate.exists() {
            return Ok(candidate);
        }
    }
    Err(SecretError::StorageIo)
}

#[cfg(windows)]
pub fn protect_for_current_user(master_key: &MasterKey) -> Result<ProtectedBlob, SecretError> {
    use std::ptr;

    use windows_sys::Win32::Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData,
    };

    let input = CRYPT_INTEGER_BLOB {
        cbData: MASTER_KEY_LENGTH as u32,
        pbData: master_key.as_bytes().as_ptr().cast_mut(),
    };
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: ptr::null_mut(),
    };
    // SAFETY: all pointers refer to live buffers for the duration of the call, optional
    // parameters are null, and the returned LocalAlloc buffer is copied and freed below.
    let succeeded = unsafe {
        CryptProtectData(
            &input,
            ptr::null(),
            ptr::null(),
            ptr::null(),
            ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    };
    if succeeded == 0 {
        return Err(SecretError::ProtectionFailed);
    }

    copy_and_free(output)
        .map(ProtectedBlob::new)
        .ok_or(SecretError::ProtectionFailed)
}

#[cfg(windows)]
pub fn unprotect_for_current_user(blob: &ProtectedBlob) -> Result<MasterKey, SecretError> {
    use std::ptr;

    use windows_sys::Win32::Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptUnprotectData,
    };

    let input_length =
        u32::try_from(blob.as_bytes().len()).map_err(|_| SecretError::UnprotectionFailed)?;
    let input = CRYPT_INTEGER_BLOB {
        cbData: input_length,
        pbData: blob.as_bytes().as_ptr().cast_mut(),
    };
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: ptr::null_mut(),
    };
    // SAFETY: all pointers refer to live buffers for the duration of the call, optional
    // parameters are null, and the returned LocalAlloc buffer is copied and freed below.
    let succeeded = unsafe {
        CryptUnprotectData(
            &input,
            ptr::null_mut(),
            ptr::null(),
            ptr::null(),
            ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    };
    if succeeded == 0 {
        return Err(SecretError::UnprotectionFailed);
    }

    let mut bytes = copy_and_free(output).ok_or(SecretError::UnprotectionFailed)?;
    if bytes.len() != MASTER_KEY_LENGTH {
        bytes.zeroize();
        return Err(SecretError::InvalidKeyLength);
    }
    let mut key = [0_u8; MASTER_KEY_LENGTH];
    key.copy_from_slice(&bytes);
    bytes.zeroize();
    let master_key = MasterKey::from_bytes(key);
    key.zeroize();
    Ok(master_key)
}

#[cfg(windows)]
fn copy_and_free(
    output: windows_sys::Win32::Security::Cryptography::CRYPT_INTEGER_BLOB,
) -> Option<Vec<u8>> {
    use windows_sys::Win32::Foundation::LocalFree;

    if output.pbData.is_null() {
        return None;
    }

    // SAFETY: DPAPI returned a LocalAlloc buffer of cbData bytes. We copy it, clear the
    // native allocation, and release it exactly once with LocalFree.
    let copied = unsafe {
        let native = std::slice::from_raw_parts_mut(output.pbData, output.cbData as usize);
        let copied = native.to_vec();
        native.zeroize();
        let _ = LocalFree(output.pbData.cast());
        copied
    };
    Some(copied)
}

#[cfg(not(windows))]
pub fn protect_for_current_user(_master_key: &MasterKey) -> Result<ProtectedBlob, SecretError> {
    Err(SecretError::UnsupportedPlatform)
}

#[cfg(not(windows))]
pub fn unprotect_for_current_user(_blob: &ProtectedBlob) -> Result<MasterKey, SecretError> {
    Err(SecretError::UnsupportedPlatform)
}
