//! Tells whether a pipe was created by the current user.

use std::fs::File;
use std::os::windows::io::AsRawHandle;
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::{CloseHandle, LocalFree};
use windows_sys::Win32::Security::Authorization::{GetSecurityInfo, SE_KERNEL_OBJECT};
use windows_sys::Win32::Security::{
    EqualSid, GetTokenInformation, IsWellKnownSid, OWNER_SECURITY_INFORMATION, PSID, TOKEN_QUERY, TOKEN_USER, TokenUser,
    WinBuiltinAdministratorsSid,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

/// True if the pipe belongs to the current user or to the administrators, who own what an
/// elevated process creates. Any problem counts as foreign.
pub fn is_trusted(pipe: &File) -> bool {
    let mut owner: PSID = null_mut();
    let mut descriptor = null_mut();
    // SAFETY: the handle is open, the out-pointers are valid, and `owner` points into
    // `descriptor`, which is freed only after its last use.
    unsafe {
        let error = GetSecurityInfo(
            pipe.as_raw_handle(),
            SE_KERNEL_OBJECT,
            OWNER_SECURITY_INFORMATION,
            &mut owner,
            null_mut(),
            null_mut(),
            null_mut(),
            &mut descriptor,
        );
        if error != 0 {
            return false;
        }
        let trusted = !owner.is_null() && (IsWellKnownSid(owner, WinBuiltinAdministratorsSid) != 0 || is_current_user(owner));
        LocalFree(descriptor);
        trusted
    }
}

/// # Safety
/// `sid` must point to a valid SID.
unsafe fn is_current_user(sid: PSID) -> bool {
    // TOKEN_USER with the longest possible SID takes 84 bytes. u64 gives the alignment.
    let mut buffer = [0u64; 16];
    let (mut token, mut length) = (null_mut(), 0);
    // SAFETY: the buffer is aligned and its real size is passed. The token is closed once.
    unsafe {
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return false;
        }
        let size = size_of_val(&buffer) as u32;
        let known = GetTokenInformation(token, TokenUser, buffer.as_mut_ptr().cast(), size, &mut length) != 0;
        CloseHandle(token);
        known && EqualSid(sid, (*buffer.as_ptr().cast::<TOKEN_USER>()).User.Sid) != 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::OpenOptions;

    #[test]
    fn pipe_of_another_account_is_foreign() {
        // The network service owns this pipe, and Windows lets every user open it.
        let pipe = OpenOptions::new().read(true).write(true).open(r"\\.\pipe\epmapper").unwrap();
        assert!(!is_trusted(&pipe));
    }
}
