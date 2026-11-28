//! Selective bounded parser for serialized AppUserModel.ID.

use std::io::{self, Read, Seek, SeekFrom};

const APP_MODEL_FORMAT: [u8; 16] = [
    0x55, 0x28, 0x4c, 0x9f, 0x79, 0x9f, 0x39, 0x4b, 0xa8, 0xd0, 0xe1, 0xd4, 0x2d, 0xe1, 0xd5, 0xf3,
];
const MAX_STORE: usize = 64 * 1024;
const MAX_STORAGES: usize = 64;
const MAX_VALUES: usize = 256;
const MAX_LINK: u64 = 1024 * 1024;
const MAX_BLOCKS: usize = 128;

/// Raw local identity; intentionally not Debug or Serialize.
#[derive(Clone)]
pub struct ShortcutAppId(String);
impl ShortcutAppId {
    /// Raw local metadata; do not serialize, log, or treat as an operation target.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    #[cfg(test)]
    pub(super) fn fixture() -> Self {
        Self("Fixture.Product!Main".into())
    }
}

fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "invalid shortcut property store",
    )
}

fn read_at<const N: usize>(
    reader: &mut (impl Read + Seek),
    start: u64,
    length: usize,
    offset: usize,
) -> io::Result<[u8; N]> {
    offset
        .checked_add(N)
        .filter(|end| *end <= length)
        .ok_or_else(invalid)?;
    reader.seek(SeekFrom::Start(
        start.checked_add(offset as u64).ok_or_else(invalid)?,
    ))?;
    let mut output = [0; N];
    reader.read_exact(&mut output)?;
    Ok(output)
}

fn u32_at(
    reader: &mut (impl Read + Seek),
    start: u64,
    length: usize,
    offset: usize,
) -> io::Result<usize> {
    Ok(u32::from_le_bytes(read_at::<4>(reader, start, length, offset)?) as usize)
}

/// Locate the property store without reading IDLists, StringData or other blocks.
/// The caller supplies a verified, read-only file handle wrapped in its existing budget.
pub(crate) fn read_shortcut_app_id(
    reader: &mut (impl Read + Seek),
) -> io::Result<Option<ShortcutAppId>> {
    let size = reader.seek(SeekFrom::End(0))?;
    if !(super::HEADER_SIZE as u64..=MAX_LINK).contains(&size) {
        return Err(invalid());
    }
    let length = size as usize;
    let header = read_at::<{ super::HEADER_SIZE }>(reader, 0, length, 0)?;
    if u32::from_le_bytes(header[..4].try_into().map_err(|_| invalid())?)
        != super::HEADER_SIZE as u32
        || header[4..20] != super::SHELL_LINK_CLSID
    {
        return Err(invalid());
    }
    let flags = u32::from_le_bytes(header[20..24].try_into().map_err(|_| invalid())?);
    let mut pos = super::HEADER_SIZE;
    if flags & 1 != 0 {
        let count = u16::from_le_bytes(read_at::<2>(reader, 0, length, pos)?) as usize;
        pos = pos
            .checked_add(2)
            .and_then(|p| p.checked_add(count))
            .filter(|p| *p <= length)
            .ok_or_else(invalid)?;
    }
    if flags & 2 != 0 {
        let count = u32_at(reader, 0, length, pos)?;
        if !(0x1c..=super::MAX_LINK_INFO_BYTES).contains(&count) {
            return Err(invalid());
        }
        pos = pos
            .checked_add(count)
            .filter(|p| *p <= length)
            .ok_or_else(invalid)?;
    }
    for flag in [4, 8, 16, 32, 64] {
        if flags & flag != 0 {
            let count = u16::from_le_bytes(read_at::<2>(reader, 0, length, pos)?) as usize;
            let bytes = count
                .checked_mul(if flags & 0x80 != 0 { 2 } else { 1 })
                .ok_or_else(invalid)?;
            pos = pos
                .checked_add(2)
                .and_then(|p| p.checked_add(bytes))
                .filter(|p| *p <= length)
                .ok_or_else(invalid)?;
        }
    }
    let mut found = None;
    let mut found_store = false;
    for _ in 0..MAX_BLOCKS {
        let block_size = u32_at(reader, 0, length, pos)?;
        if block_size == 0 {
            return Ok(found);
        }
        if block_size < 8 {
            return Err(invalid());
        }
        let end = pos
            .checked_add(block_size)
            .filter(|p| *p <= length)
            .ok_or_else(invalid)?;
        let signature = u32_at(reader, 0, length, pos + 4)?;
        if signature == 0xa0000009 {
            if found_store || block_size < 12 {
                return Err(invalid());
            }
            found_store = true;
            found = parse_property_store(reader, (pos + 8) as u64, block_size - 8)?;
        }
        pos = end;
    }
    Err(invalid())
}

/// Reads framing and the single known property; unrelated property values are skipped by seek.
/// The input span is limited by the caller to one property store block.
pub(super) fn parse_property_store(
    reader: &mut (impl Read + Seek),
    start: u64,
    length: usize,
) -> io::Result<Option<ShortcutAppId>> {
    if length > MAX_STORE {
        return Err(invalid());
    }
    let mut cursor = 0usize;
    let mut found = None;
    let mut matching_store = false;
    for _ in 0..MAX_STORAGES {
        let size = u32_at(reader, start, length, cursor)?;
        if size == 0 {
            if cursor.checked_add(4) != Some(length) {
                return Err(invalid());
            }
            return Ok(found);
        }
        let end = cursor
            .checked_add(size)
            .filter(|end| *end <= length)
            .ok_or_else(invalid)?;
        if size < 28 || u32_at(reader, start, length, cursor + 4)? != 0x53505331 {
            return Err(invalid());
        }
        if read_at::<16>(reader, start, length, cursor + 8)? == APP_MODEL_FORMAT {
            if matching_store {
                return Err(invalid());
            }
            matching_store = true;
            let mut position = cursor + 24;
            let mut terminated = false;
            for _ in 0..MAX_VALUES {
                if position.checked_add(4).is_none_or(|v| v > end) {
                    return Err(invalid());
                }
                let value_size = u32_at(reader, start, length, position)?;
                if value_size == 0 {
                    if position + 4 != end {
                        return Err(invalid());
                    }
                    terminated = true;
                    break;
                }
                let value_end = position
                    .checked_add(value_size)
                    .filter(|v| *v <= end)
                    .ok_or_else(invalid)?;
                if value_size < 13 {
                    return Err(invalid());
                }
                let id = u32_at(reader, start, length, position + 4)?;
                if read_at::<1>(reader, start, length, position + 8)? != [0] {
                    return Err(invalid());
                }
                if id == 5 {
                    if found.is_some()
                        || value_size < 17
                        || read_at::<4>(reader, start, length, position + 9)? != [0x1f, 0, 0, 0]
                    {
                        return Err(invalid());
                    }
                    let units = u32_at(reader, start, length, position + 13)?;
                    if !(2..=129).contains(&units) {
                        return Err(invalid());
                    }
                    let data_end = position
                        .checked_add(17)
                        .and_then(|v| v.checked_add(units * 2))
                        .filter(|v| *v <= value_end)
                        .ok_or_else(invalid)?;
                    let padding = value_end - data_end;
                    if padding > 3 {
                        return Err(invalid());
                    }
                    reader.seek(SeekFrom::Start(
                        start
                            .checked_add((position + 17) as u64)
                            .ok_or_else(invalid)?,
                    ))?;
                    let mut bytes = vec![0; units * 2 + padding];
                    reader.read_exact(&mut bytes)?;
                    if bytes[units * 2..].iter().any(|v| *v != 0) {
                        return Err(invalid());
                    }
                    let chars: Vec<u16> = bytes[..units * 2]
                        .as_chunks::<2>()
                        .0
                        .iter()
                        .map(|pair| u16::from_le_bytes(*pair))
                        .collect();
                    if chars.last() != Some(&0) || chars[..chars.len() - 1].contains(&0) {
                        return Err(invalid());
                    }
                    let value =
                        String::from_utf16(&chars[..chars.len() - 1]).map_err(|_| invalid())?;
                    if value.chars().any(|c| c.is_control() || c.is_whitespace() || matches!(c, '\u{061c}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}' | '/' | '\\' | ':' | '%' | '@' | '"' | '<' | '>' | '|')) { return Err(invalid()); }
                    found = Some(ShortcutAppId(value));
                }
                position = value_end;
            }
            if !terminated {
                return Err(invalid());
            }
        }
        cursor = end;
    }
    Err(invalid())
}

#[cfg(test)]
pub(super) mod tests;
