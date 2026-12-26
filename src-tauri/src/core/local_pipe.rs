//! Same-executable, same-logon pipes shared by independent local protocols.
use std::{
    io,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
};
use tokio::net::windows::named_pipe::ServerOptions;
use windows_sys::Win32::{
    Foundation::*,
    Security::*,
    System::{Pipes::*, Threading::*},
};

fn denied() -> io::Error {
    io::ErrorKind::PermissionDenied.into()
}

fn identity(process: HANDLE) -> io::Result<(u32, i32)> {
    // SAFETY: Windows returns an owned token and writes a fixed-size statistics structure.
    unsafe {
        let mut raw = std::ptr::null_mut();
        if OpenProcessToken(process, TOKEN_QUERY, &mut raw) == 0 {
            return Err(denied());
        }
        let token = OwnedHandle::from_raw_handle(raw);
        let mut info: TOKEN_STATISTICS = std::mem::zeroed();
        let mut len = 0;
        if GetTokenInformation(
            token.as_raw_handle(),
            TokenStatistics,
            (&mut info as *mut TOKEN_STATISTICS).cast(),
            std::mem::size_of_val(&info) as u32,
            &mut len,
        ) == 0
        {
            return Err(denied());
        }
        Ok((
            info.AuthenticationId.LowPart,
            info.AuthenticationId.HighPart,
        ))
    }
}
pub(crate) fn peer(handle: HANDLE, server: bool) -> io::Result<u32> {
    // SAFETY: both endpoints are local pipe handles. Keep the process handle through validation.
    unsafe {
        let mut pid = 0;
        let ok = if server {
            GetNamedPipeClientProcessId(handle, &mut pid)
        } else {
            GetNamedPipeServerProcessId(handle, &mut pid)
        };
        if ok == 0 || pid == 0 {
            return Err(denied());
        }
        verify_local_process(pid)?;
        Ok(pid)
    }
}

/// Require the same executable and Windows logon for desktop and relay peers.
fn verify_local_process(pid: u32) -> io::Result<()> {
    // SAFETY: retain the process handle until both identity checks complete.
    unsafe {
        let raw = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if raw.is_null() {
            return Err(denied());
        }
        let process = OwnedHandle::from_raw_handle(raw);
        let mut name = vec![0u16; 32768];
        let mut len = name.len() as u32;
        if QueryFullProcessImageNameW(process.as_raw_handle(), 0, name.as_mut_ptr(), &mut len) == 0
            || std::path::PathBuf::from(
                String::from_utf16(&name[..len as usize]).map_err(|_| denied())?,
            )
            .canonicalize()?
                != std::env::current_exe()?.canonicalize()?
            || identity(raw)? != identity(GetCurrentProcess())?
        {
            return Err(denied());
        }
        Ok(())
    }
}
pub(crate) fn listener(name: &str) -> io::Result<tokio::net::windows::named_pipe::NamedPipeServer> {
    use windows_sys::Win32::Security::Authorization::ConvertStringSecurityDescriptorToSecurityDescriptorW;
    let acl: Vec<u16> = "D:P(A;;GA;;;OW)".encode_utf16().chain([0]).collect();
    let mut descriptor = std::ptr::null_mut();
    // SAFETY: the descriptor is Windows allocated, only used during CreateNamedPipe
    // and freed exactly once. The DACL grants access to the object owner only.
    unsafe {
        if ConvertStringSecurityDescriptorToSecurityDescriptorW(
            acl.as_ptr(),
            1,
            &mut descriptor,
            std::ptr::null_mut(),
        ) == 0
        {
            return Err(io::Error::last_os_error());
        }
        let mut attributes = SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor,
            bInheritHandle: 0,
        };
        let result = ServerOptions::new()
            .first_pipe_instance(true)
            .reject_remote_clients(true)
            .max_instances(1)
            .create_with_security_attributes_raw(
                name,
                (&mut attributes as *mut SECURITY_ATTRIBUTES).cast(),
            );
        LocalFree(descriptor);
        result
    }
}
