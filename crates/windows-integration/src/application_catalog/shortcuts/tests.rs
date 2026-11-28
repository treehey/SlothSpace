use super::*;
use std::io::Cursor;

pub(super) fn put(bytes: &mut [u8], offset: usize, value: usize) {
    bytes[offset..offset + 4].copy_from_slice(&(value as u32).to_le_bytes());
}

pub(super) fn link(base: &str, suffix: &str, unicode: bool) -> Vec<u8> {
    let mut bytes = vec![0; HEADER_SIZE];
    put(&mut bytes, 0, HEADER_SIZE);
    bytes[4..20].copy_from_slice(&SHELL_LINK_CLSID);
    put(&mut bytes, 20, 2);
    let mut info = vec![0; if unicode { 0x24 } else { 0x1c }];
    let header_size = info.len();
    put(&mut info, 4, header_size);
    put(&mut info, 8, 1);
    put(&mut info, 12, header_size);
    info.extend_from_slice(&[0; 17]);
    put(&mut info, header_size, 17);
    put(&mut info, header_size + 4, 3);
    put(&mut info, header_size + 12, 16);
    // Valid ASCII fields coexist with Unicode fields; malformed Unicode must fail.
    for (offset, value) in [(16, "C:\\ansi\\fallback.exe"), (24, "")] {
        let start = info.len();
        put(&mut info, offset, start);
        info.extend_from_slice(value.as_bytes());
        info.push(0);
    }
    if unicode {
        for (offset, value) in [(28, base), (32, suffix)] {
            let start = info.len();
            put(&mut info, offset, start);
            info.extend(value.encode_utf16().chain([0]).flat_map(u16::to_le_bytes));
        }
    } else {
        // Replace fixture's fallback base and suffix for the legacy ASCII case.
        for (offset, value) in [(16, base), (24, suffix)] {
            let start = info.len();
            put(&mut info, offset, start);
            info.extend_from_slice(value.as_bytes());
            info.push(0);
        }
    }
    let size = info.len();
    put(&mut info, 0, size);
    bytes.extend(info);
    bytes
}

#[test]
fn cached_unicode_and_ascii_targets_append_literal_suffix() {
    for unicode in [false, true] {
        let bytes = link(r"C:\Fixture\", "tool.exe", unicode);
        assert_eq!(
            read_cached_target(&mut Cursor::new(bytes)).unwrap(),
            r"C:\Fixture\tool.exe"
        );
    }
    let bytes = link(r"C:\程序\工具.exe", "", true);
    assert_eq!(
        read_cached_target(&mut Cursor::new(bytes)).unwrap(),
        r"C:\程序\工具.exe"
    );
}

#[test]
fn rejects_nonliteral_network_environment_arguments_and_non_executables() {
    for target in [
        r"\\host\share\tool.exe",
        r"\\?\C:\tool.exe",
        r"C:\a\..\tool.exe",
        r"C:\a\tool.exe:ads",
        r"%TEMP%\tool.exe",
        r"C:\a\tool.cmd",
        r"C:\a\tool.exe --flag",
        r#""C:\a\tool.exe""#,
        "C:\\a\\tool\n.exe",
    ] {
        assert!(read_cached_target(&mut Cursor::new(link(target, "", true))).is_err());
    }
    // No ACP guessing for non-ASCII legacy strings.
    assert!(read_cached_target(&mut Cursor::new(link(r"C:\程序\tool.exe", "", false))).is_err());
}

#[test]
fn rejects_unsupported_flags_sizes_offsets_and_invalid_unicode_without_fallback() {
    for flag in [0, 0x102, 0x202, 0x1002, 0x800002, 0x2000002, 0x4000002] {
        let mut bytes = link(r"C:\fixture\tool.exe", "", true);
        put(&mut bytes, 20, flag);
        assert!(read_cached_target(&mut Cursor::new(bytes)).is_err());
    }
    for (offset, value) in [
        (0, 0x1b),
        (0, MAX_LINK_INFO_BYTES + 1),
        (4, 0x20),
        (4, 65535),
        (8, 3),
        (12, 0),
        (16, usize::MAX),
        (20, 8),
        (28, 1),
        (32, usize::MAX),
    ] {
        let mut bytes = link(r"C:\fixture\tool.exe", "", true);
        put(&mut bytes, HEADER_SIZE + offset, value);
        assert!(read_cached_target(&mut Cursor::new(bytes)).is_err());
    }
    let mut bytes = link(r"C:\fixture\tool.exe", "", true);
    let offset = HEADER_SIZE + u32_at(&bytes[HEADER_SIZE..], 28).unwrap();
    bytes[offset..offset + 2].copy_from_slice(&0xd800_u16.to_le_bytes());
    assert!(read_cached_target(&mut Cursor::new(bytes)).is_err());
}

#[test]
fn every_truncation_fails_and_sensitive_tail_is_never_read() {
    let bytes = link(r"C:\fixture\tool.exe", "", true);
    for end in 0..bytes.len() {
        assert!(read_cached_target(&mut Cursor::new(&bytes[..end])).is_err());
    }
    let boundary = bytes.len();
    let mut bytes = bytes;
    // A valid HasArguments tail must remain unread, as must icon/property-store data.
    put(&mut bytes, 20, 2 | 0x20 | 0x40 | 0x80);
    bytes.extend_from_slice(b"private arguments and icon/property data");
    let mut cursor = Cursor::new(bytes);
    assert!(read_cached_target(&mut cursor).is_ok());
    assert_eq!(cursor.position() as usize, boundary);
    let mut with_idlist = link(r"C:\fixture\tool.exe", "", true);
    put(&mut with_idlist, 20, 3);
    with_idlist.splice(HEADER_SIZE..HEADER_SIZE, [4, 0, 0xff, 0xff, 0, 0]);
    assert!(read_cached_target(&mut Cursor::new(with_idlist)).is_ok());
}

#[test]
fn pre_cancelled_source_does_not_begin_native_collection() {
    assert!(collect_start_menu(&AtomicBool::new(true)).is_empty());
}

#[cfg(windows)]
fn native_read(node: &fs_model::FileSystemNode) -> io::Result<String> {
    let cancelled = AtomicBool::new(false);
    let control = ReadControl::new(&cancelled, collection::CollectionLimits::default());
    crate::raw::read_shortcut_cached_target(
        node,
        &control,
        &mut ShortcutCollectionMetrics::default(),
    )
}

#[cfg(windows)]
fn canonical_temp_dir() -> std::path::PathBuf {
    let canonical = std::env::temp_dir().canonicalize().unwrap();
    match canonical.to_str().and_then(|s| s.strip_prefix(r"\\?\")) {
        Some(stripped) => std::path::PathBuf::from(stripped),
        None => canonical,
    }
}

#[cfg(windows)]
#[test]
fn native_owned_link_identity_read_is_non_mutating_and_rejects_replacement() {
    use fs_model::{FileIdentity, FileSystemNode, NodeId, NodeType, ScanState};
    let temp = canonical_temp_dir();
    let root = temp.join(format!(
        "slothspace-owned-shortcut-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir(&root).unwrap();
    std::fs::write(root.join(".slothspace-owned"), b"shortcut-native-test").unwrap();
    let path = root.join("测试.lnk");
    let mut before = link(r"C:\fixture\tool.exe", "", true);
    let property = super::app_id::tests::store("Fixture.Product!Main");
    before.extend_from_slice(&((property.len() + 8) as u32).to_le_bytes());
    before.extend_from_slice(&0xa0000009_u32.to_le_bytes());
    before.extend(property);
    before.extend([0; 4]);
    std::fs::write(&path, &before).unwrap();
    let metadata = crate::inspect_path(&path).unwrap();
    let mut node = FileSystemNode {
        id: NodeId(1),
        parent_id: None,
        path: path.clone(),
        name: "测试.lnk".into(),
        node_type: NodeType::File,
        logical_size: before.len() as u64,
        allocated_size: None,
        storage_flags: None,
        file_count: 1,
        directory_count: 0,
        modified_at: None,
        created_at: None,
        file_id: metadata.file_identity,
        hard_link_count: None,
        reparse_tag: None,
        extension: Some("lnk".into()),
        category: None,
        scan_state: ScanState::Complete,
    };
    assert_eq!(native_read(&node).unwrap(), r"C:\fixture\tool.exe");
    let cancelled = AtomicBool::new(false);
    let control = ReadControl::new(&cancelled, collection::CollectionLimits::default());
    let mut metrics = ShortcutCollectionMetrics::default();
    let observation = crate::raw::read_shortcut_contents(&node, &control, &mut metrics).unwrap();
    assert_eq!(
        observation.app_id.unwrap().unwrap().as_str(),
        "Fixture.Product!Main"
    );
    assert_eq!(observation.target.unwrap(), r"C:\fixture\tool.exe");
    assert_eq!(std::fs::read(&path).unwrap(), before);
    std::fs::rename(&path, root.join("old.lnk")).unwrap();
    std::fs::write(&path, &before).unwrap();
    assert!(native_read(&node).is_err());
    assert!(crate::raw::read_shortcut_contents(&node, &control, &mut metrics).is_err());
    node.file_id = Some(FileIdentity {
        volume_serial: 0,
        file_index: 0,
    });
    assert!(native_read(&node).is_err());
    node.file_id = None;
    assert!(native_read(&node).is_err());
    assert_eq!(
        std::fs::read(root.join(".slothspace-owned")).unwrap(),
        b"shortcut-native-test"
    );
    assert!(root.parent().is_some_and(|parent| parent == temp));
    assert!(root
        .file_name()
        .unwrap()
        .to_string_lossy()
        .starts_with("slothspace-owned-shortcut-"));
    std::fs::remove_dir_all(root).unwrap();
}

#[cfg(windows)]
#[test]
#[ignore = "explicit read-only Start Menu metadata sample; aggregate output only"]
fn native_start_menu_cached_target_smoke() {
    let started = std::time::Instant::now();
    let result = collect_start_menu(&AtomicBool::new(false));
    assert_eq!(result.len(), 2);
    assert!(result.iter().all(|scope| scope.targets.len() <= 5_000
        && scope.completeness == RegistrySourceCompleteness::Partial));
    assert!(result.iter().any(|scope| !scope.targets.is_empty()));
    for scope in &result {
        assert!(scope.metrics.content_bytes <= 8 * 1024 * 1024);
        assert!(scope.metrics.largest_read_request <= 4096);
        println!(
            "native source profile: source={}, targets={}, app_ids={}, same_handle_targets={}, issues={:?}, metrics={:?}",
            scope.scope.label(),
            scope.targets.len(),
            scope.app_ids.len(),
            scope.app_ids.iter().filter(|identity| identity.target_key.is_some()).count(),
            scope.issues,
            scope.metrics
        );
    }
    println!(
        "native cached Start Menu: scopes={}, targets={}, issues={}, elapsed_ms={}",
        result.len(),
        result
            .iter()
            .map(|scope| scope.targets.len())
            .sum::<usize>(),
        result
            .iter()
            .map(StartMenuObservation::issue_count)
            .sum::<u32>(),
        started.elapsed().as_millis()
    );
}
