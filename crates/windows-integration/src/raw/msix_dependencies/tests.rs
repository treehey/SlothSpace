use super::*;

fn fixture() -> Vec<usize> {
    let family = "Fixture.Framework_abcdefghjkmnp";
    let full = "Fixture.Framework_1.2.3.4_x64__abcdefghjkmnp";
    let record_bytes = size_of::<PACKAGE_INFO>();
    let family_units: Vec<u16> = family.encode_utf16().chain([0]).collect();
    let full_units: Vec<u16> = full.encode_utf16().chain([0]).collect();
    let total = record_bytes + (family_units.len() + full_units.len()) * 2;
    let mut buffer = vec![0_usize; total.div_ceil(size_of::<usize>())];
    let base = buffer.as_mut_ptr().cast::<u8>();
    let family_offset = record_bytes;
    let full_offset = family_offset + family_units.len() * 2;
    // SAFETY: both strings and the POD structure are within the initialized owned buffer.
    unsafe {
        for (i, unit) in family_units.iter().chain(full_units.iter()).enumerate() {
            std::ptr::write_unaligned(base.add(record_bytes + i * 2).cast::<u16>(), *unit);
        }
        let info = PACKAGE_INFO {
            flags: 1,
            packageFamilyName: base.add(family_offset).cast(),
            packageFullName: base.add(full_offset).cast(),
            ..Default::default()
        };
        std::ptr::write_unaligned(base.cast::<PACKAGE_INFO>(), info);
    }
    buffer
}

fn bytes(buffer: &[usize]) -> &[u8] {
    // SAFETY: the initialized words are borrowed for their full byte length only.
    unsafe { std::slice::from_raw_parts(buffer.as_ptr().cast(), size_of_val(buffer)) }
}

#[test]
fn reads_only_bounded_identity_fields_and_rejects_bad_pointers() {
    let mut buffer = fixture();
    let record_size = size_of::<PACKAGE_INFO>();
    let result = parse_entry(bytes(&buffer), record_size, 0).unwrap();
    assert_eq!(result.family, "Fixture.Framework_abcdefghjkmnp");
    assert_eq!(result.full, "Fixture.Framework_1.2.3.4_x64__abcdefghjkmnp");
    assert_eq!(result.flags, 1);
    assert!(parse_entry(bytes(&buffer), record_size, 1).is_none());
    let base = buffer.as_mut_ptr().cast::<u8>();
    // SAFETY: the fixture starts with an initialized PACKAGE_INFO; pointer values are not dereferenced.
    let mut info = unsafe { read_unaligned(base.cast::<PACKAGE_INFO>()) };
    for address in [
        0_usize,
        1,
        base as usize,
        base as usize + record_size + 1,
        base as usize + size_of_val(buffer.as_slice()) + 2,
    ] {
        info.packageFamilyName = address as *mut u16;
        // SAFETY: the full POD structure fits in the owned buffer.
        unsafe {
            std::ptr::write_unaligned(base.cast::<PACKAGE_INFO>(), info);
        }
        assert!(parse_entry(bytes(&buffer), record_size, 0).is_none());
    }
}

#[test]
fn identity_reader_rejects_missing_terminator_invalid_utf16_and_excess_length() {
    let buffer = fixture();
    let raw = bytes(&buffer);
    let start = size_of::<PACKAGE_INFO>();
    let address = raw.as_ptr() as usize + start;
    assert!(read_identity(raw, start, address, 2).is_none());
    let invalid = [0x00_u8, 0xd8, 0x00, 0x00];
    assert!(read_identity(&invalid, 0, invalid.as_ptr() as usize, 2).is_none());
    let unterminated = [b'A', 0, b'B', 0];
    assert!(read_identity(&unterminated, 0, unterminated.as_ptr() as usize, 2).is_none());
}
