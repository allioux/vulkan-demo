//! Finds the file that the player downloaded.

use std::io;
use std::path::PathBuf;

/// Returns the program, or the application bundle on macOS.
pub(crate) fn launcher() -> io::Result<PathBuf> {
    let program = std::env::current_exe()?.canonicalize()?;
    #[cfg(target_os = "macos")]
    if let Some(bundle) = program
        .ancestors()
        .find(|path| path.extension().is_some_and(|extension| extension == "app"))
    {
        return Ok(translocation::original(bundle).unwrap_or_else(|| bundle.to_owned()));
    }
    Ok(program)
}

/// macOS opens a downloaded application from a temporary read-only copy until the player
/// moves it. This asks the system where the application really is.
#[cfg(target_os = "macos")]
mod translocation {
    use std::ffi::{CStr, OsStr, c_char, c_void};
    use std::os::unix::ffi::OsStrExt;
    use std::path::{Path, PathBuf};
    use std::ptr;

    type Url = *const c_void;
    type OriginalPath = unsafe extern "C" fn(Url, *mut *const c_void) -> Url;

    const RTLD_LAZY: i32 = 1;
    const SECURITY: &CStr = c"/System/Library/Frameworks/Security.framework/Security";

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFURLCreateFromFileSystemRepresentation(
            allocator: *const c_void,
            path: *const u8,
            length: isize,
            is_directory: u8,
        ) -> Url;
        fn CFURLGetFileSystemRepresentation(
            url: Url,
            resolve: u8,
            buffer: *mut u8,
            size: isize,
        ) -> u8;
        fn CFRelease(object: *const c_void);
    }

    unsafe extern "C" {
        fn dlopen(path: *const c_char, mode: i32) -> *mut c_void;
        fn dlsym(library: *mut c_void, name: *const c_char) -> *mut c_void;
    }

    /// Returns `None` if the application already runs from its own folder.
    pub(super) fn original(bundle: &Path) -> Option<PathBuf> {
        // Only the system creates this folder.
        if !bundle
            .components()
            .any(|part| part.as_os_str() == "AppTranslocation")
        {
            return None;
        }
        let path = bundle.as_os_str().as_bytes();
        let mut buffer = [0_u8; 4096];
        // SAFETY: Every pointer is valid for its call, and results are checked before use.
        // The function has had this signature since macOS 10.12.
        unsafe {
            let library = dlopen(SECURITY.as_ptr(), RTLD_LAZY);
            if library.is_null() {
                return None;
            }
            let symbol = dlsym(library, c"SecTranslocateCreateOriginalPathForURL".as_ptr());
            if symbol.is_null() {
                return None;
            }
            let original_path = std::mem::transmute::<*mut c_void, OriginalPath>(symbol);
            let url = CFURLCreateFromFileSystemRepresentation(
                ptr::null(),
                path.as_ptr(),
                path.len() as isize,
                1,
            );
            if url.is_null() {
                return None;
            }
            let original = original_path(url, ptr::null_mut());
            CFRelease(url);
            if original.is_null() {
                return None;
            }
            let size = buffer.len() as isize;
            let found =
                CFURLGetFileSystemRepresentation(original, 1, buffer.as_mut_ptr(), size) != 0;
            CFRelease(original);
            if !found {
                return None;
            }
        }
        let path = CStr::from_bytes_until_nul(&buffer).ok()?;
        Some(PathBuf::from(OsStr::from_bytes(path.to_bytes())))
    }
}
