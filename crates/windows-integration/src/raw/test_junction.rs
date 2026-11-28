//! Test-only junction creation restricted to two process-owned marked temporary roots.

use std::fs::{self, OpenOptions};
use std::io;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::path::Path;

use windows_sys::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS,
    FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
};
use windows_sys::Win32::System::Ioctl::FSCTL_SET_REPARSE_POINT;
use windows_sys::Win32::System::IO::DeviceIoControl;

fn check_root(root: &Path, label: &str) -> io::Result<()> {
    let invalid = || io::Error::other("invalid owned junction fixture root");
    let metadata = fs::symlink_metadata(root)?;
    if !metadata.is_dir()
        || metadata.file_type().is_symlink()
        || crate::inspect_path(root)?.reparse_tag.is_some()
    {
        return Err(invalid());
    }
    let canonical = root.canonicalize()?;
    let temp = std::env::temp_dir().canonicalize()?;
    let prefix = format!(
        "slothspace-windows-same-identity-{label}-{}-",
        std::process::id()
    );
    if canonical.parent() != Some(temp.as_path())
        || !canonical
            .file_name()
            .is_some_and(|name| name.to_string_lossy().starts_with(&prefix))
        || fs::read(root.join(".slothspace-test-root"))? != b"owned-by-windows-integration-test"
    {
        return Err(invalid());
    }
    Ok(())
}

/// Create exactly `a/parent` -> the fixed `moved-parent` of one owned fixture root.
pub(crate) fn create_owned_same_identity_junction(
    a: &Path,
    b: &Path,
    inside: bool,
) -> io::Result<()> {
    check_root(a, "a")?;
    check_root(b, "b")?;
    let link = a.join("parent");
    let target_root = if inside { a } else { b };
    let target = target_root.join("moved-parent").canonicalize()?;
    if target.parent() != Some(target_root.canonicalize()?.as_path()) {
        return Err(io::Error::other(
            "junction target is outside owned fixture root",
        ));
    }
    let target_text = target
        .to_str()
        .and_then(|value| value.strip_prefix(r"\\?\"))
        .ok_or_else(|| io::Error::other("unsupported fixture target"))?;
    let substitute = format!(r"\??\{target_text}")
        .encode_utf16()
        .collect::<Vec<_>>();
    let printable = target_text.encode_utf16().collect::<Vec<_>>();
    let sub_bytes = u16::try_from(substitute.len() * 2)
        .map_err(|_| io::Error::other("fixture path too long"))?;
    let print_bytes = u16::try_from(printable.len() * 2)
        .map_err(|_| io::Error::other("fixture path too long"))?;
    let print_offset = sub_bytes
        .checked_add(2)
        .ok_or_else(|| io::Error::other("fixture path too long"))?;
    let data_length = 8_u16
        .checked_add(print_offset)
        .and_then(|n| n.checked_add(print_bytes))
        .and_then(|n| n.checked_add(2))
        .ok_or_else(|| io::Error::other("fixture path too long"))?;
    let mut buffer = Vec::with_capacity(8 + usize::from(data_length));
    buffer.extend_from_slice(&0xa0000003_u32.to_le_bytes());
    buffer.extend_from_slice(&data_length.to_le_bytes());
    buffer.extend_from_slice(&0_u16.to_le_bytes());
    buffer.extend_from_slice(&0_u16.to_le_bytes());
    buffer.extend_from_slice(&sub_bytes.to_le_bytes());
    buffer.extend_from_slice(&print_offset.to_le_bytes());
    buffer.extend_from_slice(&print_bytes.to_le_bytes());
    for unit in substitute
        .into_iter()
        .chain([0])
        .chain(printable)
        .chain([0])
    {
        buffer.extend_from_slice(&unit.to_le_bytes());
    }
    let file = OpenOptions::new()
        .write(true)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(&link)?;
    let tag = super::attribute_tag(&file)?;
    let final_path = super::final_path(&file)?;
    if tag.attributes & FILE_ATTRIBUTE_DIRECTORY == 0
        || tag.attributes & FILE_ATTRIBUTE_REPARSE_POINT != 0
        || final_path.parent() != Some(a.canonicalize()?.as_path())
    {
        return Err(io::Error::other(
            "junction fixture is not an ordinary owned directory",
        ));
    }
    let mut returned = 0;
    // SAFETY: the handle is a newly created fixture directory beneath a checked owned root;
    // buffer follows the documented mount-point layout and remains live during the call.
    let ok = unsafe {
        DeviceIoControl(
            file.as_raw_handle().cast(),
            FSCTL_SET_REPARSE_POINT,
            buffer.as_ptr().cast(),
            buffer.len() as u32,
            std::ptr::null_mut(),
            0,
            &mut returned,
            std::ptr::null_mut(),
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}
