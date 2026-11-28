//! Selective StringData reader: never reads name, relative path, or argument contents.

use std::io::{self, Read, Seek, SeekFrom};

use super::{ShortcutPathContext, HEADER_SIZE, MAX_LINK_INFO_BYTES, SHELL_LINK_CLSID};
use crate::application_catalog::registry::local_path_comparison_key;

const MAX_LINK: u64 = 1024 * 1024;
const MAX_PATH_UNITS: usize = 1024;

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "invalid shortcut context")
}

fn read_at<const N: usize>(
    reader: &mut (impl Read + Seek),
    offset: u64,
    size: u64,
) -> io::Result<[u8; N]> {
    if offset
        .checked_add(N as u64)
        .filter(|end| *end <= size)
        .is_none()
    {
        return Err(invalid());
    }
    reader.seek(SeekFrom::Start(offset))?;
    let mut bytes = [0; N];
    reader.read_exact(&mut bytes)?;
    Ok(bytes)
}

/// Extract only working-directory and icon path hints from the verified shortcut handle.
pub(crate) fn read_shortcut_context(
    reader: &mut (impl Read + Seek),
) -> io::Result<ShortcutPathContext> {
    let size = reader.seek(SeekFrom::End(0))?;
    if !(HEADER_SIZE as u64..=MAX_LINK).contains(&size) {
        return Err(invalid());
    }
    let header = read_at::<HEADER_SIZE>(reader, 0, size)?;
    if u32::from_le_bytes(header[..4].try_into().map_err(|_| invalid())?) != HEADER_SIZE as u32
        || header[4..20] != SHELL_LINK_CLSID
    {
        return Err(invalid());
    }
    let flags = u32::from_le_bytes(header[20..24].try_into().map_err(|_| invalid())?);
    let mut offset = HEADER_SIZE as u64;
    if flags & 1 != 0 {
        let len = u16::from_le_bytes(read_at::<2>(reader, offset, size)?) as u64;
        offset = offset
            .checked_add(2 + len)
            .filter(|p| *p <= size)
            .ok_or_else(invalid)?;
    }
    if flags & 2 != 0 {
        let len = u32::from_le_bytes(read_at::<4>(reader, offset, size)?) as usize;
        if !(0x1c..=MAX_LINK_INFO_BYTES).contains(&len) {
            return Err(invalid());
        }
        offset = offset
            .checked_add(len as u64)
            .filter(|p| *p <= size)
            .ok_or_else(invalid)?;
    }
    let unicode = flags & 0x80 != 0;
    let mut result = ShortcutPathContext {
        working_directory_key: None,
        icon_location_key: None,
        has_arguments: flags & 0x20 != 0,
        target_key: None,
    };
    for flag in [4_u32, 8, 16, 32, 64] {
        if flags & flag == 0 {
            continue;
        }
        let count = u16::from_le_bytes(read_at::<2>(reader, offset, size)?) as usize;
        offset += 2;
        let bytes = count
            .checked_mul(if unicode { 2 } else { 1 })
            .ok_or_else(invalid)?;
        let end = offset
            .checked_add(bytes as u64)
            .filter(|p| *p <= size)
            .ok_or_else(invalid)?;
        if flag == 16 || flag == 64 {
            if count == 0 || count > MAX_PATH_UNITS {
                return Err(invalid());
            }
            reader.seek(SeekFrom::Start(offset))?;
            let mut data = vec![0; bytes];
            reader.read_exact(&mut data)?;
            let value = if unicode {
                let units: Vec<u16> = data
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|&pair| u16::from_le_bytes(pair))
                    .collect();
                String::from_utf16(&units).map_err(|_| invalid())?
            } else {
                if !data.is_ascii() {
                    return Err(invalid());
                }
                String::from_utf8(data).map_err(|_| invalid())?
            };
            // This is a literal hint only, never a command. Reject common argument-shaped tails.
            if value.starts_with(r"\\?\") || value.contains(" --") {
                return Err(invalid());
            }
            let key = local_path_comparison_key(&value).ok_or_else(invalid)?;
            if flag == 16 {
                result.working_directory_key = Some(key);
            } else {
                result.icon_location_key = Some(key);
            }
        }
        offset = end;
    }
    Ok(result)
}

#[cfg(test)]
mod tests;
