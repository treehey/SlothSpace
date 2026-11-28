use super::*;
use std::io::Cursor;

fn make_link(working: &str, icon: &str) -> (Vec<u8>, Vec<std::ops::Range<u64>>) {
    let mut bytes = vec![0; HEADER_SIZE];
    bytes[..4].copy_from_slice(&(HEADER_SIZE as u32).to_le_bytes());
    bytes[4..20].copy_from_slice(&SHELL_LINK_CLSID);
    bytes[20..24].copy_from_slice(&0xfc_u32.to_le_bytes());
    let mut private = Vec::new();
    for (value, protected) in [
        ("private name", true),
        ("private relative", true),
        (working, false),
        ("--private argument", true),
        (icon, false),
    ] {
        let units: Vec<u16> = value.encode_utf16().collect();
        bytes.extend((units.len() as u16).to_le_bytes());
        let start = bytes.len() as u64;
        bytes.extend(units.into_iter().flat_map(u16::to_le_bytes));
        if protected {
            private.push(start..bytes.len() as u64);
        }
    }
    (bytes, private)
}

#[test]
fn reads_only_working_and_icon_path_contents_and_skips_arguments() {
    struct Protected {
        file: Cursor<Vec<u8>>,
        private: Vec<std::ops::Range<u64>>,
    }
    impl Read for Protected {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            let start = self.file.position();
            let end = start + buffer.len() as u64;
            assert!(self
                .private
                .iter()
                .all(|range| end <= range.start || start >= range.end));
            self.file.read(buffer)
        }
    }
    impl Seek for Protected {
        fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
            self.file.seek(position)
        }
    }
    let (data, private) = make_link(r"C:\Fixture\工具", r"C:\Fixture\icon.dll");
    let mut source = Protected {
        file: Cursor::new(data),
        private,
    };
    let context = read_shortcut_context(&mut source).unwrap();
    assert_eq!(
        context.working_directory_key.as_deref(),
        Some(r"c:\fixture\工具")
    );
    assert_eq!(
        context.icon_location_key.as_deref(),
        Some(r"c:\fixture\icon.dll")
    );
    assert!(context.target_key.is_none());
    assert!(context.has_arguments);
}

#[test]
fn rejects_network_device_escape_ads_variables_and_truncated_strings() {
    for path in [
        r"\\host\share\path",
        r"\\?\C:\fixture\path",
        r"C:\fixture\..\private",
        r"C:\fixture\icon.dll:stream",
        r"%TEMP%\icon.dll",
        r"C:\fixture\tool.exe --arg",
        "",
    ] {
        let (data, _) = make_link(path, r"C:\fixture\icon.dll");
        assert!(
            read_shortcut_context(&mut Cursor::new(data)).is_err(),
            "accepted synthetic invalid path"
        );
    }
    let (data, _) = make_link(r"C:\fixture\work", r"C:\fixture\icon.dll");
    for end in 0..data.len() {
        assert!(
            read_shortcut_context(&mut Cursor::new(&data[..end])).is_err(),
            "accepted truncated input"
        );
    }
}

#[test]
fn rejects_oversized_and_invalid_unicode_path_without_guessing_ansi() {
    let long = format!(r"C:\fixture\{}", "x".repeat(MAX_PATH_UNITS));
    let (data, _) = make_link(&long, r"C:\fixture\icon.dll");
    assert!(read_shortcut_context(&mut Cursor::new(data)).is_err());
    let (mut data, _) = make_link(r"C:\fixture\work", r"C:\fixture\icon.dll");
    let marker = [b'C', 0, b':', 0, b'\\', 0];
    let start = data
        .windows(marker.len())
        .position(|window| window == marker)
        .unwrap();
    data[start..start + 2].copy_from_slice(&0xd800_u16.to_le_bytes());
    assert!(read_shortcut_context(&mut Cursor::new(data)).is_err());

    let mut ansi = vec![0; HEADER_SIZE];
    ansi[..4].copy_from_slice(&(HEADER_SIZE as u32).to_le_bytes());
    ansi[4..20].copy_from_slice(&SHELL_LINK_CLSID);
    ansi[20..24].copy_from_slice(&16_u32.to_le_bytes());
    let path = b"C:\\fixture\\work";
    ansi.extend((path.len() as u16).to_le_bytes());
    ansi.extend(path);
    assert_eq!(
        read_shortcut_context(&mut Cursor::new(&ansi))
            .unwrap()
            .working_directory_key
            .as_deref(),
        Some(r"c:\fixture\work")
    );
    *ansi.last_mut().unwrap() = 0xff;
    assert!(read_shortcut_context(&mut Cursor::new(ansi)).is_err());
}

#[test]
fn argument_only_presence_is_bounded_and_does_not_read_argument_bytes() {
    struct DenyPayload(Cursor<Vec<u8>>);
    impl Read for DenyPayload {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            let end = self.0.position() + buffer.len() as u64;
            assert!(
                end <= (HEADER_SIZE + 2) as u64,
                "argument payload must not be read"
            );
            self.0.read(buffer)
        }
    }
    impl Seek for DenyPayload {
        fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
            self.0.seek(position)
        }
    }
    let mut bytes = vec![0; HEADER_SIZE];
    bytes[..4].copy_from_slice(&(HEADER_SIZE as u32).to_le_bytes());
    bytes[4..20].copy_from_slice(&SHELL_LINK_CLSID);
    bytes[20..24].copy_from_slice(&0xa0_u32.to_le_bytes());
    let argument = "private-argument".encode_utf16().collect::<Vec<_>>();
    bytes.extend((argument.len() as u16).to_le_bytes());
    bytes.extend(argument.into_iter().flat_map(u16::to_le_bytes));
    let observed = read_shortcut_context(&mut DenyPayload(Cursor::new(bytes.clone()))).unwrap();
    assert!(observed.has_arguments);
    assert!(observed.working_directory_key.is_none() && observed.icon_location_key.is_none());
    assert!(read_shortcut_context(&mut Cursor::new(&bytes[..bytes.len() - 1])).is_err());
    bytes[20..24].copy_from_slice(&0x80_u32.to_le_bytes());
    assert!(
        !read_shortcut_context(&mut Cursor::new(bytes))
            .unwrap()
            .has_arguments
    );
}
