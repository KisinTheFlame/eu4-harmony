//! Windows Error Reporting runtime-exception callback, exported from
//! `eu4_harmony_core.dll` and loaded out-of-process into `WerFault.exe` after a
//! fatal exception (such as fail-fast heap corruption that bypasses the game's
//! own exception filter).
//!
//! `eu4_harmony_core.dll` performs no hooking or thread creation in `DllMain`,
//! and delay-loads `dbghelp.dll` (`/DELAYLOAD:dbghelp.dll`), so normal gameplay
//! never loads `dbghelp.dll` while `WerFault.exe` can invoke these three
//! callbacks cleanly without shipping a separate crash-dump DLL.
//!
//! Every exported WER symbol is a minimal tail trampoline in `.text$zzz`
//! (matching `eu4_harmony_bootstrap`) so crash-stack resolution without a PDB
//! never misattributes core frames to an exported symbol.
use std::ffi::c_void;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write as _};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::path::Path;
use std::ptr::{null, null_mut};
use windows_sys::Win32::{
    Foundation::{E_INVALIDARG, E_UNEXPECTED, FILETIME, GENERIC_WRITE, HANDLE, S_OK},
    Storage::FileSystem::{FileDispositionInfo, SetFileInformationByHandle, DELETE, FILE_DISPOSITION_INFO},
    System::{
        Diagnostics::Debug::{MiniDumpNormal, MiniDumpWriteDump, CONTEXT, EXCEPTION_POINTERS, MINIDUMP_EXCEPTION_INFORMATION},
        ErrorReporting::WER_RUNTIME_EXCEPTION_INFORMATION,
        Threading::{GetProcessId, GetProcessTimes, GetThreadId, QueryFullProcessImageNameW},
    },
};

fn write_dump(info: &WER_RUNTIME_EXCEPTION_INFORMATION) -> io::Result<()> {
    let mut image = [0; 32768];
    let mut len = image.len() as u32;
    if unsafe { QueryFullProcessImageNameW(info.hProcess, 0, image.as_mut_ptr(), &mut len) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let image = String::from_utf16_lossy(&image[..len as usize]);
    if !Path::new(&image).file_name().is_some_and(|name| name.eq_ignore_ascii_case("eu4.exe")) {
        return Ok(());
    }
    let dir = eu4_harmony_folders::windows_dump_root().ok_or_else(|| io::Error::other("no local app data folder"))?.join("eu4-harmony");
    let tid = unsafe { GetThreadId(info.hThread) };
    let mut record = info.exceptionRecord;
    // Nested record pointers would point into the faulting process.
    record.ExceptionRecord = null_mut();
    #[repr(align(16))]
    struct Aligned(CONTEXT);
    let mut aligned = Aligned(info.context);
    let mut pointers = EXCEPTION_POINTERS { ExceptionRecord: &mut record, ContextRecord: &mut aligned.0 };
    let exception = MINIDUMP_EXCEPTION_INFORMATION { ThreadId: tid, ExceptionPointers: &mut pointers, ClientPointers: 0 };
    write(&dir, info.hProcess, &exception)
}

fn write(dir: &Path, process: HANDLE, exception: &MINIDUMP_EXCEPTION_INFORMATION) -> io::Result<()> {
    let pid = unsafe { GetProcessId(process) };
    let mut times = [FILETIME::default(); 4];
    let [created, exited, kernel, user] = &mut times;
    if pid == 0 || exception.ThreadId == 0 || unsafe { GetProcessTimes(process, created, exited, kernel, user) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let created = (u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime);
    fs::create_dir_all(dir)?;
    let name = format!("harmony-{pid}-{created:016x}");
    let stage = dir.join(format!("{name}.partial"));
    let file = OpenOptions::new().write(true).create_new(true).access_mode(GENERIC_WRITE | DELETE).share_mode(0).open(&stage)?;
    let complete = dir.join(format!("{name}.dmp"));
    if complete.exists() {
        drop(file);
        return fs::remove_file(stage);
    }
    // Windows drops the partial file if writing is interrupted in DbgHelp.
    // Publish only after all bytes have reached the file.
    let result = delete_on_close(&file, true).and_then(|()| {
        if unsafe { MiniDumpWriteDump(process, pid, file.as_raw_handle(), MiniDumpNormal, exception, null(), null()) } == 0 {
            return Err(io::Error::last_os_error());
        }
        file.sync_all()?;
        delete_on_close(&file, false)
    });
    drop(file);
    if let Err(e) = result.and_then(|()| fs::rename(&stage, complete)) {
        let _ = fs::remove_file(stage);
        return Err(e);
    }
    prune(dir);
    Ok(())
}

fn delete_on_close(file: &File, delete: bool) -> io::Result<()> {
    let disposition = FILE_DISPOSITION_INFO { DeleteFile: delete };
    if unsafe { SetFileInformationByHandle(file.as_raw_handle(), FileDispositionInfo, (&raw const disposition).cast(), size_of_val(&disposition) as u32) } == 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// Keep the last five completed Harmony captures within the total-size and age
/// bounds (always keeping at least the newest). Leave Windows' own files alone.
fn prune(dir: &Path) {
    eu4_harmony_folders::prune_dumps(dir, Some(5), eu4_harmony_folders::DUMP_MAX_BYTES, eu4_harmony_folders::DUMP_MAX_AGE, |name| {
        eu4_harmony_folders::captured_dump_id(name).is_some()
    });
}

const MAX_ERROR_LOG_BYTES: u64 = 64 * 1024;

fn note_error(detail: &str) {
    let Some(root) = eu4_harmony_folders::windows_dump_root() else { return };
    let dir = root.join("eu4-harmony");
    if fs::create_dir_all(&dir).is_err() {
        return;
    }
    let path = dir.join("wer-callback-errors.log");
    let truncate = fs::metadata(&path).is_ok_and(|m| m.len() >= MAX_ERROR_LOG_BYTES);
    let mut opts = OpenOptions::new();
    opts.create(true).write(true);
    if truncate {
        opts.truncate(true);
    } else {
        opts.append(true);
    }
    if let Ok(mut file) = opts.open(&path) {
        let _ = writeln!(file, "{detail}");
    }
}

#[inline(never)]
unsafe extern "system" fn exception_event_callback_entry(info: *const WER_RUNTIME_EXCEPTION_INFORMATION, claimed: *mut i32) -> i32 {
    if claimed.is_null() || info.is_null() {
        return E_INVALIDARG;
    }
    *claimed = 0;
    let _ = std::panic::catch_unwind(|| {
        let size = (*info).dwSize as usize;
        let expected = size_of::<WER_RUNTIME_EXCEPTION_INFORMATION>();
        if size < expected {
            note_error(&format!("WER_RUNTIME_EXCEPTION_INFORMATION too small: got {size}, expected at least {expected}"));
        } else if (*info).bIsFatal != 0 {
            if let Err(e) = write_dump(&*info) {
                let pid = GetProcessId((*info).hProcess);
                note_error(&format!("pid {pid}: write_dump failed: {e}"));
            }
        }
    });
    S_OK
}

// Windows requires these three export names. Declining ownership lets the
// normal Windows reporting and any existing LocalDumps policy continue.
#[unsafe(no_mangle)]
#[unsafe(link_section = ".text$zzz")]
pub unsafe extern "system" fn OutOfProcessExceptionEventCallback(
    _: *const c_void,
    info: *const WER_RUNTIME_EXCEPTION_INFORMATION,
    claimed: *mut i32,
    _: *mut u16,
    _: *mut u32,
    _: *mut u32,
) -> i32 {
    exception_event_callback_entry(info, claimed)
}

#[unsafe(no_mangle)]
#[unsafe(link_section = ".text$zzz")]
pub extern "system" fn OutOfProcessExceptionEventSignatureCallback(
    _: *const c_void,
    _: *const WER_RUNTIME_EXCEPTION_INFORMATION,
    _: u32,
    _: *mut u16,
    _: *mut u32,
    _: *mut u16,
    _: *mut u32,
) -> i32 {
    E_UNEXPECTED
}

#[unsafe(no_mangle)]
#[unsafe(link_section = ".text$zzz")]
pub extern "system" fn OutOfProcessExceptionEventDebuggerLaunchCallback(
    _: *const c_void,
    _: *const WER_RUNTIME_EXCEPTION_INFORMATION,
    _: *mut i32,
    _: *mut u16,
    _: *mut u32,
    _: *mut i32,
) -> i32 {
    E_UNEXPECTED
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retention_only_rotates_completed_harmony_captures() {
        let dir = std::env::temp_dir().join(format!("harmony-dump-retention-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir(&dir).unwrap();
        let captures: Vec<_> = (1..=7).map(|n| dir.join(format!("harmony-123-{n:016x}.dmp"))).collect();
        for file in &captures {
            fs::write(file, []).unwrap();
        }
        for name in ["eu4.exe.123.dmp", "harmony-123-0000000000000001.partial", "notes.txt"] {
            fs::write(dir.join(name), []).unwrap();
        }
        prune(&dir);
        assert!(captures[..2].iter().all(|file| !file.exists()));
        assert!(captures[2..].iter().all(|file| file.exists()));
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 8);
        fs::remove_dir_all(dir).unwrap();
    }
}
