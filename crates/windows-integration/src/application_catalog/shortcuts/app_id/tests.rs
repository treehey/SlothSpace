use super::*;

fn parse(bytes: &[u8]) -> io::Result<Option<ShortcutAppId>> {
    parse_property_store(&mut std::io::Cursor::new(bytes), 0, bytes.len())
}

pub(in crate::application_catalog::shortcuts) fn store(id: &str) -> Vec<u8> {
    let units: Vec<_> = id.encode_utf16().chain([0]).collect();
    let mut value = vec![0; 17];
    value[4..8].copy_from_slice(&5_u32.to_le_bytes());
    value[9..11].copy_from_slice(&31_u16.to_le_bytes());
    value[13..17].copy_from_slice(&(units.len() as u32).to_le_bytes());
    value.extend(units.into_iter().flat_map(u16::to_le_bytes));
    let length = value.len() as u32;
    value[0..4].copy_from_slice(&length.to_le_bytes());
    let mut storage = vec![0; 24];
    storage[4..8].copy_from_slice(&0x53505331_u32.to_le_bytes());
    storage[8..24].copy_from_slice(&APP_MODEL_FORMAT);
    storage.extend(value);
    storage.extend([0; 4]);
    let size = storage.len() as u32;
    storage[0..4].copy_from_slice(&size.to_le_bytes());
    storage.extend([0; 4]);
    storage
}

#[test]
fn only_expected_property_is_extracted_and_private_identity_remains_opaque() {
    let data = store("Fixture.Product!Main");
    assert_eq!(
        parse(&data).unwrap().unwrap().as_str(),
        "Fixture.Product!Main"
    );
    let mut unknown = data.clone();
    unknown[8] ^= 1;
    assert!(parse(&unknown).unwrap().is_none());
}

#[test]
fn unrelated_property_content_is_never_read() {
    use std::io::{Cursor, Read, Seek, SeekFrom};
    struct Traced {
        data: Cursor<Vec<u8>>,
        reads: Vec<std::ops::Range<u64>>,
    }
    impl Read for Traced {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            let start = self.data.position();
            let read = self.data.read(buffer)?;
            self.reads.push(start..start + read as u64);
            Ok(read)
        }
    }
    impl Seek for Traced {
        fn seek(&mut self, target: SeekFrom) -> io::Result<u64> {
            self.data.seek(target)
        }
    }
    let mut data = store("Fixture.Product!Main");
    let mut unrelated = vec![0; 13];
    unrelated[4..8].copy_from_slice(&6_u32.to_le_bytes());
    unrelated.extend(b"private-unrelated-property");
    let len = unrelated.len() as u32;
    unrelated[..4].copy_from_slice(&len.to_le_bytes());
    let old_size = u32::from_le_bytes(data[..4].try_into().unwrap());
    data.splice(24..24, unrelated);
    data[..4].copy_from_slice(&(old_size + len).to_le_bytes());
    let length = data.len();
    let mut reader = Traced {
        data: Cursor::new(data),
        reads: Vec::new(),
    };
    assert_eq!(
        parse_property_store(&mut reader, 0, length)
            .unwrap()
            .unwrap()
            .as_str(),
        "Fixture.Product!Main"
    );
    let private = 33..24 + u64::from(len);
    assert!(reader
        .reads
        .iter()
        .all(|read| read.end <= private.start || read.start >= private.end));
}

#[test]
fn shortcut_arguments_and_unrelated_blocks_are_skipped() {
    use std::io::{Cursor, Read, Seek, SeekFrom};
    struct Protected {
        file: Cursor<Vec<u8>>,
        private: Vec<std::ops::Range<u64>>,
    }
    impl Read for Protected {
        fn read(&mut self, output: &mut [u8]) -> io::Result<usize> {
            let start = self.file.position();
            let end = start + output.len() as u64;
            assert!(
                self.private
                    .iter()
                    .all(|range| end <= range.start || start >= range.end),
                "private data was read"
            );
            self.file.read(output)
        }
    }
    impl Seek for Protected {
        fn seek(&mut self, target: SeekFrom) -> io::Result<u64> {
            self.file.seek(target)
        }
    }
    let mut link = vec![0; super::super::HEADER_SIZE];
    link[..4].copy_from_slice(&(super::super::HEADER_SIZE as u32).to_le_bytes());
    link[4..20].copy_from_slice(&super::super::SHELL_LINK_CLSID);
    link[20..24].copy_from_slice(&(0x20_u32 | 0x80).to_le_bytes());
    let args: Vec<_> = "PRIVATE args"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    link.extend_from_slice(&((args.len() / 2) as u16).to_le_bytes());
    let args_start = link.len() as u64;
    link.extend(&args);
    let args_end = link.len() as u64;
    let other = b"PRIVATE unrelated block";
    link.extend_from_slice(&((other.len() + 8) as u32).to_le_bytes());
    link.extend_from_slice(&0xa0000001_u32.to_le_bytes());
    let block_start = link.len() as u64;
    link.extend(other);
    let block_end = link.len() as u64;
    let property = store("Fixture.Product!Main");
    link.extend_from_slice(&((property.len() + 8) as u32).to_le_bytes());
    link.extend_from_slice(&0xa0000009_u32.to_le_bytes());
    link.extend(property);
    link.extend([0; 4]);
    let mut reader = Protected {
        file: Cursor::new(link),
        private: vec![args_start..args_end, block_start..block_end],
    };
    assert_eq!(
        read_shortcut_app_id(&mut reader).unwrap().unwrap().as_str(),
        "Fixture.Product!Main"
    );
}

#[test]
fn shortcut_framing_rejects_truncation_and_duplicate_property_blocks() {
    let property = store("Fixture.Product!Main");
    let mut data = vec![0; super::super::HEADER_SIZE];
    data[..4].copy_from_slice(&(super::super::HEADER_SIZE as u32).to_le_bytes());
    data[4..20].copy_from_slice(&super::super::SHELL_LINK_CLSID);
    let block_size = (property.len() + 8) as u32;
    data.extend_from_slice(&block_size.to_le_bytes());
    data.extend_from_slice(&0xa0000009_u32.to_le_bytes());
    data.extend(&property);
    data.extend([0; 4]);
    for end in 0..data.len() {
        assert!(read_shortcut_app_id(&mut std::io::Cursor::new(&data[..end])).is_err());
    }
    let mut duplicate = data.clone();
    duplicate.truncate(data.len() - 4);
    duplicate.extend_from_slice(&data[super::super::HEADER_SIZE..]);
    assert!(read_shortcut_app_id(&mut std::io::Cursor::new(duplicate)).is_err());
    let mut oversized = data.clone();
    oversized[super::super::HEADER_SIZE..super::super::HEADER_SIZE + 4]
        .copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(read_shortcut_app_id(&mut std::io::Cursor::new(oversized)).is_err());
    let mut malformed_idlist = data.clone();
    malformed_idlist[20..24].copy_from_slice(&1_u32.to_le_bytes());
    malformed_idlist[super::super::HEADER_SIZE..super::super::HEADER_SIZE + 2]
        .copy_from_slice(&u16::MAX.to_le_bytes());
    assert!(read_shortcut_app_id(&mut std::io::Cursor::new(malformed_idlist)).is_err());
}

#[test]
fn truncated_oversized_ambiguous_and_sensitive_values_fail_closed() {
    let data = store("Fixture.Product!Main");
    for end in 0..data.len() {
        assert!(parse(&data[..end]).is_err());
    }
    assert!(parse(&vec![0; MAX_STORE + 1]).is_err());
    for name in [
        "",
        "a b",
        "C:\\private",
        "mail@example.com",
        "a\n",
        "x%y",
        "bad\u{202e}id",
        &"x".repeat(129),
    ] {
        assert!(parse(&store(name)).is_err());
    }
    let mut duplicated = data.clone();
    duplicated.truncate(data.len() - 4);
    duplicated.extend(&data);
    assert!(parse(&duplicated).is_err());
    let mut wrong_type = data.clone();
    wrong_type[24 + 9] = 30;
    assert!(parse(&wrong_type).is_err());
    let mut embedded = store("abcd");
    embedded[24 + 17 + 2..24 + 17 + 4].copy_from_slice(&[0, 0]);
    assert!(parse(&embedded).is_err());
}
