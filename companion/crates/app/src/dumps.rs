//! What keeps the dumps a system writes of a failed program from putting the person's
//! games, held in memory only, on the disk.
//!
//! On Linux and macOS the program sets its core dump limit to zero, which the web view
//! processes it starts on Linux inherit. Windows has no such limit. There the program keeps
//! its heap out of what Windows Error Reporting collects, and removes the crash dumps the
//! web view's processes write of themselves as soon as the web view says one failed.

/// Make no core dump of the program, nor of the web view processes it starts on Linux,
/// which inherit the limit. The system's own dumps and its crash catcher,
/// `systemd-coredump` where there is one, honour the limit.
#[cfg(unix)]
pub fn turn_off() {
    use rustix::process::{Resource, Rlimit, getrlimit, setrlimit};
    let limit = getrlimit(Resource::Core);
    let none = Rlimit {
        current: Some(0),
        ..limit
    };
    if let Err(error) = setrlimit(Resource::Core, none) {
        eprintln!("riffle-companion: core dumps could not be turned off: {error}");
    }
}

/// Keep the heap, where the person's games are held, out of what Windows Error Reporting
/// collects when the program fails. Windows offers a program no way to refuse every dump
/// of itself: excluding it from reporting (`WerAddExcludedApplication`) is a lasting
/// setting of the person's account, kept after the program is gone, not of this run.
/// Leaving out the heap is the setting Windows documents for the current process alone:
/// <https://learn.microsoft.com/en-us/windows/win32/api/werapi/nf-werapi-wersetflags>.
#[cfg(windows)]
pub fn turn_off() {
    use windows::Win32::System::ErrorReporting::{WER_FAULT_REPORTING_FLAG_NOHEAP, WerSetFlags};
    // SAFETY: the call takes flags by value and changes only this process's settings.
    if let Err(error) = unsafe { WerSetFlags(WER_FAULT_REPORTING_FLAG_NOHEAP) } {
        eprintln!("riffle-companion: heap dumps could not be turned off: {error}");
    }
}

/// Remove the crash dumps the window's web view processes wrote, now and after each
/// failure the web view reports. WebView2 documents no setting that stops them: each of its
/// processes that crashes writes a minidump to the environment's failure report folder and
/// then raises `ProcessFailed`, and that folder may hold dumps of earlier failures:
/// <https://learn.microsoft.com/en-us/microsoft-edge/webview2/reference/win32/icorewebview2environment11>.
#[cfg(windows)]
pub fn remove_web_view_dumps(window: &tauri::WebviewWindow) {
    let not_removed = |error: &dyn std::fmt::Display| {
        eprintln!("riffle-companion: the web view's crash dumps are not removed: {error}");
    };
    let watched = window.with_webview(move |webview| {
        if let Err(error) = watch(&webview) {
            not_removed(&error);
        }
    });
    if let Err(error) = watched {
        not_removed(&error);
    }
}

#[cfg(windows)]
fn watch(webview: &tauri::webview::PlatformWebview) -> windows::core::Result<()> {
    use std::path::{Path, PathBuf};

    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Environment11;
    use webview2_com::{ProcessFailedEventHandler, take_pwstr};
    use windows::core::{Interface, PWSTR};

    let environment = webview.environment().cast::<ICoreWebView2Environment11>()?;
    let mut path = PWSTR::null();
    // SAFETY: the call hands back a string WebView2 allocated, which take_pwstr copies and
    // then frees.
    unsafe { environment.FailureReportFolderPath(&mut path)? };
    let folder = PathBuf::from(take_pwstr(path));
    crate::remove_files(&folder, Path::is_file);
    let removed = ProcessFailedEventHandler::create(Box::new(move |_, _| {
        crate::remove_files(&folder, Path::is_file);
        Ok(())
    }));
    let mut token = 0_i64;
    // SAFETY: both calls are made on the thread that owns the web view, as with_webview
    // runs them, and the handler lives as long as the web view holds it.
    unsafe {
        let core = webview.controller().CoreWebView2()?;
        core.add_ProcessFailed(&removed, &mut token)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn the_program_makes_no_core_dump() {
        use rustix::process::{Resource, getrlimit};
        turn_off();
        assert_eq!(getrlimit(Resource::Core).current, Some(0));
    }

    #[cfg(windows)]
    #[test]
    fn windows_error_reporting_leaves_out_the_programs_heap() {
        use windows::Win32::System::ErrorReporting::{
            WER_FAULT_REPORTING_FLAG_NOHEAP, WerGetFlags,
        };
        use windows::Win32::System::Threading::GetCurrentProcess;
        turn_off();
        // SAFETY: the handle is the current process's own, which needs no closing.
        let flags = unsafe { WerGetFlags(GetCurrentProcess()) }.unwrap();
        assert!(flags.contains(WER_FAULT_REPORTING_FLAG_NOHEAP));
    }
}
