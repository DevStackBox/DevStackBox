//! Windows-only migration. Every data open and publish is relative to a held directory.
use std::{
    fs::{File, OpenOptions},
    io::{self, Error},
    os::windows::{
        fs::OpenOptionsExt,
        io::{AsRawHandle, FromRawHandle},
    },
    path::{Component, Path, Prefix},
    ptr,
};
use windows_sys::{
    Wdk::{Foundation::OBJECT_ATTRIBUTES, Storage::FileSystem as nt},
    Win32::{
        Foundation::{STATUS_OBJECT_NAME_COLLISION, UNICODE_STRING},
        Storage::FileSystem as win,
    },
};

fn invalid() -> Error {
    Error::other("Migration requires unlinked local files and ordinary Windows names.")
}
fn component(name: &str) -> io::Result<Vec<u16>> {
    let base = name
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end()
        .to_ascii_uppercase();
    if name.is_empty()
        || name.ends_with(['.', ' '])
        || name.contains(['/', '\\', ':', '?', '*', '"', '<', '>', '|'])
        || name.chars().any(char::is_control)
        || matches!(
            base.as_str(),
            "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
        )
        || ["COM", "LPT"].iter().any(|p| {
            base.strip_prefix(p)
                .is_some_and(|s| s.chars().count() == 1 && "0123456789¹²³".contains(s))
        })
    {
        return Err(invalid());
    }
    let wide: Vec<_> = name.encode_utf16().collect();
    if wide.len() > 255 {
        return Err(invalid());
    }
    Ok(wide)
}
fn inspect(file: &File, dir: bool) -> io::Result<(u32, u32, u32)> {
    // SAFETY: output storage is valid for this synchronous call on a live file.
    let mut info: win::BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
    if unsafe { win::GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0 {
        return Err(Error::last_os_error());
    }
    if info.dwFileAttributes & win::FILE_ATTRIBUTE_REPARSE_POINT != 0
        || (info.dwFileAttributes & win::FILE_ATTRIBUTE_DIRECTORY != 0) != dir
        || (!dir && info.nNumberOfLinks != 1)
    {
        return Err(invalid());
    }
    Ok((
        info.dwVolumeSerialNumber,
        info.nFileIndexHigh,
        info.nFileIndexLow,
    ))
}
fn child(parent: &File, name: &str, dir: bool, create: bool) -> io::Result<File> {
    let mut wide = component(name)?;
    let len = (wide.len() * 2) as u16;
    let mut text = UNICODE_STRING {
        Length: len,
        MaximumLength: len,
        Buffer: wide.as_mut_ptr(),
    };
    // SAFETY: the only NT name is a single validated component. Parent, text and
    // its backing buffer remain live until the synchronous operation completes.
    unsafe {
        let mut attr: OBJECT_ATTRIBUTES = std::mem::zeroed();
        attr.Length = std::mem::size_of::<OBJECT_ATTRIBUTES>() as u32;
        attr.RootDirectory = parent.as_raw_handle();
        attr.ObjectName = &mut text;
        attr.Attributes = 0x40; // OBJ_CASE_INSENSITIVE
        let mut ios = std::mem::zeroed();
        let mut raw = ptr::null_mut();
        let (access, mode) = match (dir, create) {
            (true, true) => (
                win::FILE_READ_ATTRIBUTES | win::FILE_TRAVERSE,
                nt::FILE_OPEN_IF,
            ),
            (true, false) => (
                win::FILE_READ_ATTRIBUTES | win::FILE_TRAVERSE,
                nt::FILE_OPEN,
            ),
            (false, true) => (
                win::FILE_GENERIC_WRITE | win::DELETE | win::FILE_READ_ATTRIBUTES,
                nt::FILE_CREATE,
            ),
            (false, false) => (win::FILE_GENERIC_READ, nt::FILE_OPEN),
        };
        let status = nt::NtCreateFile(
            &mut raw,
            access | win::SYNCHRONIZE,
            &attr,
            &mut ios,
            ptr::null(),
            win::FILE_ATTRIBUTE_NORMAL,
            if dir {
                win::FILE_SHARE_READ | win::FILE_SHARE_WRITE
            } else if create {
                0 // Do not allow another reader to serve partially copied bytes.
            } else {
                win::FILE_SHARE_READ
            },
            mode,
            nt::FILE_OPEN_REPARSE_POINT
                | nt::FILE_SYNCHRONOUS_IO_NONALERT
                | if dir {
                    nt::FILE_DIRECTORY_FILE
                } else {
                    nt::FILE_NON_DIRECTORY_FILE
                },
            ptr::null(),
            0,
        );
        if status < 0 {
            return Err(Error::other(format!(
                "Cannot open migration item ({status:#x})"
            )));
        }
        let file = File::from_raw_handle(raw);
        inspect(&file, dir)?;
        Ok(file)
    }
}
fn anchor(path: &Path, create_last: bool) -> io::Result<Vec<File>> {
    let mut parts = path.components();
    let Some(Component::Prefix(prefix)) = parts.next() else {
        return Err(invalid());
    };
    let Prefix::Disk(letter) = prefix.kind() else {
        return Err(invalid());
    };
    if parts.next() != Some(Component::RootDir) {
        return Err(invalid());
    }
    let drive = format!("{}:\\", letter as char);
    let wide: Vec<_> = drive.encode_utf16().chain([0]).collect();
    // SAFETY: zero-terminated drive root with space for the filesystem name.
    let mut fs = [0u16; 32];
    if unsafe { win::GetDriveTypeW(wide.as_ptr()) } != 3
        || unsafe {
            win::GetVolumeInformationW(
                wide.as_ptr(),
                ptr::null_mut(),
                0,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                fs.as_mut_ptr(),
                32,
            )
        } == 0
        || !fs.starts_with(&[78, 84, 70, 83, 0])
    {
        return Err(invalid());
    }
    let root = OpenOptions::new()
        .access_mode(win::FILE_READ_ATTRIBUTES | win::FILE_TRAVERSE)
        .share_mode(win::FILE_SHARE_READ | win::FILE_SHARE_WRITE)
        .custom_flags(win::FILE_FLAG_BACKUP_SEMANTICS | win::FILE_FLAG_OPEN_REPARSE_POINT)
        .open(drive)?;
    inspect(&root, true)?;
    let mut chain = vec![root];
    let mut parts = parts.peekable();
    while let Some(part) = parts.next() {
        let Component::Normal(name) = part else {
            return Err(invalid());
        };
        chain.push(child(
            chain.last().unwrap(),
            name.to_str().ok_or_else(invalid)?,
            true,
            create_last && parts.peek().is_none(),
        )?);
    }
    Ok(chain)
}
fn publish(dest: &File, name: &str, mut source: File) -> io::Result<u32> {
    let wide = component(name)?;
    let mut temp = child(
        dest,
        &format!(".dsb-{}.tmp", crate::utils::database_io::unique_suffix()),
        false,
        true,
    )?;
    let result = (|| {
        std::io::copy(&mut source, &mut temp)?;
        temp.sync_all()?;
        // Zeroed flags prohibit replacing existing names, including hard links.
        // SAFETY: usize alignment covers FILE_RENAME_INFORMATION and the allocated
        // buffer includes the complete variable-length UTF-16 suffix.
        unsafe {
            let mut data = vec![
                0usize;
                (std::mem::size_of::<nt::FILE_RENAME_INFORMATION>()
                    + wide.len() * 2)
                    .div_ceil(std::mem::size_of::<usize>())
            ];
            let info = data.as_mut_ptr().cast::<nt::FILE_RENAME_INFORMATION>();
            (*info).RootDirectory = dest.as_raw_handle();
            (*info).FileNameLength = (wide.len() * 2) as u32;
            ptr::copy_nonoverlapping(
                wide.as_ptr(),
                ptr::addr_of_mut!((*info).FileName).cast(),
                wide.len(),
            );
            let mut ios = std::mem::zeroed();
            let status = nt::NtSetInformationFile(
                temp.as_raw_handle(),
                &mut ios,
                info.cast(),
                std::mem::size_of_val(data.as_slice()) as u32,
                nt::FileRenameInformation,
            );
            match status {
                STATUS_OBJECT_NAME_COLLISION => Ok(0),
                s if s < 0 => Err(Error::other(format!("Migration publish failed ({s:#x})"))),
                _ => Ok(1),
            }
        }
    })();
    if !matches!(result, Ok(1)) {
        // SAFETY: delete only our unpublished temporary file by its owned handle.
        unsafe {
            let mut ios = std::mem::zeroed();
            let status = nt::NtSetInformationFile(
                temp.as_raw_handle(),
                &mut ios,
                (&1u8 as *const u8).cast(),
                1,
                nt::FileDispositionInformation,
            );
            if status < 0 {
                return Err(Error::other(format!(
                    "Could not remove migration staging file ({status:#x})"
                )));
            }
        }
    }
    result
}
fn walk(path: &Path, source: &File, dest: &File, depth: usize) -> io::Result<u32> {
    if depth > 128 {
        return Err(invalid());
    }
    let mut count = 0u32;
    // Enumeration supplies names only. Both parents and their ancestors stay
    // open without delete sharing. Never open an enumerated path for data.
    for item in std::fs::read_dir(path)? {
        let item = item?;
        let name = item.file_name().into_string().map_err(|_| invalid())?;
        let dir = item.file_type()?.is_dir();
        let input = child(source, &name, dir, false)?;
        let added = if dir {
            walk(
                &item.path(),
                &input,
                &child(dest, &name, true, true)?,
                depth + 1,
            )?
        } else {
            publish(dest, &name, input)?
        };
        count = count.checked_add(added).ok_or_else(invalid)?;
    }
    Ok(count)
}
pub(super) fn copy_tree(src: &Path, dest: &Path) -> Result<u32, String> {
    (|| {
        let from = anchor(src, false)?;
        let to = anchor(dest, true)?;
        let source = from.last().unwrap();
        let destination = to.last().unwrap();
        let a = inspect(source, true)?;
        let b = inspect(destination, true)?;
        for h in &to {
            if inspect(h, true)? == a {
                return Err(invalid());
            }
        }
        for h in &from {
            if inspect(h, true)? == b {
                return Err(invalid());
            }
        }
        walk(src, source, destination, 0)
    })()
    .map_err(|e: io::Error| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    #[test]
    fn confined_copy() {
        for name in ["../x", "NUL.txt", "a:stream", "foo.", "con ", "LPT1"] {
            assert!(component(name).is_err());
        }
        assert!(anchor(Path::new(r"\\server\htdocs"), false).is_err());
        let root = std::env::temp_dir().join(crate::utils::database_io::unique_suffix());
        let src = root.join("htdocs");
        let dest = root.join("www");
        let outside = root.join("outside");
        fs::create_dir_all(src.join("deep")).unwrap();
        fs::create_dir(&outside).unwrap();
        fs::write(src.join("deep/data"), "safe").unwrap();
        assert_eq!(copy_tree(&src, &dest).unwrap(), 1);
        fs::write(dest.join("deep/data"), "existing").unwrap();
        assert_eq!(copy_tree(&src, &dest).unwrap(), 0);
        assert_eq!(fs::read(dest.join("deep/data")).unwrap(), b"existing");
        assert_eq!(fs::read_dir(dest.join("deep")).unwrap().count(), 1);
        let held = anchor(&dest.join("deep"), false).unwrap();
        let target = dest.join("deep");
        let moved = root.join("moved");
        std::thread::scope(|s| {
            s.spawn(|| {
                for _ in 0..64 {
                    assert!(fs::rename(&target, &moved).is_err());
                }
            });
        });
        drop(held);
        fs::rename(&target, &moved).unwrap();
        let status = crate::utils::process::create_hidden_command("cmd.exe")
            .args(["/c", "mklink", "/J"])
            .arg(&target)
            .arg(&outside)
            .output()
            .unwrap();
        assert!(status.status.success());
        assert!(copy_tree(&src, &dest).is_err());
        assert!(!outside.join("data").exists());
        assert!(copy_tree(&dest, &src).is_err());
        assert!(!outside.join("data").exists());
        fs::remove_dir(&target).unwrap();
        assert!(copy_tree(&src, &src).is_err());
        fs::hard_link(src.join("deep/data"), outside.join("linked")).unwrap();
        assert!(copy_tree(&src, &dest).is_err());
        fs::remove_dir_all(root).unwrap();
    }
}
