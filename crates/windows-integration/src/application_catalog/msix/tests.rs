use super::*;

#[test]
fn identity_pairs_are_bounded_case_insensitive_and_never_path_derived() {
    let family = "Fixture.App_abcdefghjkmnp";
    let full = "Fixture.App_1.2.3.4_x64__abcdefghjkmnp";
    assert_eq!(
        validated_family_key(family, full),
        Some(family.to_ascii_lowercase())
    );
    assert_eq!(
        validated_family_key(&family.to_ascii_uppercase(), full),
        Some(family.to_ascii_lowercase())
    );
    for (family, full) in [
        ("..\\escape_abcdefghjkmnp", full),
        ("Other.App_abcdefghjkmnp", full),
        ("Fixture.App_abcdefghi1234", full),
        (family, "Fixture.App_1.2.3_x64__abcdefghjkmnp"),
        (family, "Fixture.App_65536.2.3.4_x64__abcdefghjkmnp"),
        (family, "Fixture.App_1.2.3.4_unknown__abcdefghjkmnp"),
        (family, "Fixture.App_1.2.3.4_x64_..\\escape_abcdefghjkmnp"),
        (family, "Fixture.App_1.2.3.4_x64__0123456789abc"),
    ] {
        assert!(validated_family_key(family, full).is_none());
    }
}

#[test]
fn identity_rejects_windows_reserved_package_strings_without_excluding_valid_names() {
    let publisher = "abcdefghjkmnp";
    for name in [
        "CON",
        "con.file",
        "AUX",
        "COM1",
        "lpt9.data",
        "xn--fixture",
        "vendor.xn--code",
        "Vendor.",
        "...",
    ] {
        let family = format!("{name}_{publisher}");
        let full = format!("{name}_1.2.3.4_x64__{publisher}");
        assert!(
            validated_family_key(&family, &full).is_none(),
            "accepted invalid package name: {name}"
        );
    }
    let family = format!("Fixture.App_{publisher}");
    for resource in [
        "CON",
        "prn.test",
        "xn--resource",
        "lang.xn--test",
        "english.",
        "..",
    ] {
        let full = format!("Fixture.App_1.2.3.4_x64_{resource}_{publisher}");
        assert!(
            validated_family_key(&family, &full).is_none(),
            "accepted invalid resource: {resource}"
        );
    }
    for (name, resource) in [
        ("Vendor.console", ""),
        ("Console", ""),
        ("COM10", ""),
        ("Vendor.Fixture-2", "en-US"),
        ("Valid.Name", "~"),
    ] {
        let family = format!("{name}_{publisher}");
        let full = format!("{name}_1.2.3.4_x64_{resource}_{publisher}");
        assert!(
            validated_family_key(&family, &full).is_some(),
            "rejected valid synthetic identity"
        );
    }
}

#[test]
fn api_paths_are_literal_local_paths_without_search_or_expansion() {
    assert_eq!(
        package_path_key(r"C:\Program Files\WindowsApps\Fixture"),
        Some(r"c:\program files\windowsapps\fixture".into())
    );
    for path in [
        r"\\host\share\pkg",
        r"\\?\C:\pkg",
        r"%ProgramFiles%\pkg",
        r"C:\pkg\..\other",
        r"C:\pkg:stream",
        r#""C:\pkg" --argument"#,
        r"relative\pkg",
    ] {
        assert!(package_path_key(path).is_none());
    }
}

#[test]
fn user_data_candidate_requires_fixed_local_base_and_validated_package_pair() {
    let family = "Fixture.App_abcdefghjkmnp";
    let full = "Fixture.App_1.2.3.4_x64__abcdefghjkmnp";
    assert_eq!(
        user_data_root_candidate(r"C:\Users\fixture\AppData\Local\", family, full).as_deref(),
        Some(r"C:\Users\fixture\AppData\Local\Packages\Fixture.App_abcdefghjkmnp")
    );
    for base in [
        r"\\host\share\local",
        r"\\?\C:\fixture\local",
        r"C:\fixture\..\local",
        r"%LOCALAPPDATA%",
        r"C:\fixture\local:stream",
        r"relative\local",
    ] {
        assert!(user_data_root_candidate(base, family, full).is_none());
    }
    assert!(user_data_root_candidate(r"C:\fixture", "..\\escape", full).is_none());
    assert!(
        user_data_root_candidate(r"C:\fixture", family, "Other_1.2.3.4_x64__abcdefghjkmnp")
            .is_none()
    );
    let long_base = format!(r"C:\{}", "a".repeat(1000));
    assert!(user_data_root_candidate(&long_base, family, full).is_none());
}

#[test]
fn every_non_ordinary_flag_prevents_install_mapping() {
    let base = MsixPackageRecord {
        family_name: "Fixture.App_abcdefghjkmnp".into(),
        full_name: "Fixture.App_1.2.3.4_x64__abcdefghjkmnp".into(),
        display_name: "Fixture".into(),
        installed_path: Some(r"C:\fixture\package".into()),
        mutable_path: Some(r"C:\fixture\mods".into()),
        user_data_root_candidate: None,
        is_framework: false,
        is_resource: false,
        is_bundle: false,
        is_system: false,
        is_development: false,
    };
    assert!(base.eligible_for_install_mapping());
    let mut inconsistent_bundle = base.clone();
    inconsistent_bundle.full_name = "Fixture.App_1.2.3.4_x64_~_abcdefghjkmnp".into();
    assert!(!inconsistent_bundle.eligible_for_install_mapping());
    for flag in 0..5 {
        let mut record = base.clone();
        match flag {
            0 => record.is_framework = true,
            1 => record.is_resource = true,
            2 => record.is_bundle = true,
            3 => record.is_system = true,
            _ => record.is_development = true,
        }
        assert!(!record.eligible_for_install_mapping());
    }
    let cancelled = collect_current_user_packages(&AtomicBool::new(true));
    assert!(cancelled.records.is_empty());
    assert_eq!(cancelled.visited, 0);
    assert_eq!(
        cancelled.completeness,
        RegistrySourceCompleteness::Cancelled
    );
}

#[cfg(windows)]
#[test]
#[ignore = "explicit read-only current-user PackageManager sample; aggregate counts only"]
fn native_current_user_msix_smoke() {
    let started = std::time::Instant::now();
    let result = collect_current_user_packages(&AtomicBool::new(false));
    assert_ne!(result.completeness, RegistrySourceCompleteness::Unavailable);
    assert!(!result.records.is_empty());
    assert!(
        result.records.len() <= MAX_MSIX_PACKAGES && result.visited as usize <= MAX_MSIX_PACKAGES
    );
    assert!(result.records.iter().all(|record| validated_family_key(
        &record.family_name,
        &record.full_name
    )
    .is_some()));
    assert!(result
        .records
        .iter()
        .filter_map(|record| record
            .user_data_root_candidate
            .as_ref()
            .map(|candidate| (record, candidate)))
        .all(|(record, candidate)| {
            package_path_key(candidate).is_some()
                && candidate.ends_with(&format!("\\Packages\\{}", record.family_name))
        }));
    if result.issues.user_data == 0 {
        assert!(result
            .records
            .iter()
            .all(|record| record.user_data_root_candidate.is_some()));
    }
    println!("native current-user packages: visited={}, records={}, eligible={}, framework={}, resource={}, bundle={}, system={}, development={}, mutable_paths={}, user_data_candidates={}, issues={:?}, elapsed_ms={}", result.visited, result.records.len(), result.records.iter().filter(|r| r.eligible_for_install_mapping()).count(), result.records.iter().filter(|r| r.is_framework).count(), result.records.iter().filter(|r| r.is_resource).count(), result.records.iter().filter(|r| r.is_bundle).count(), result.records.iter().filter(|r| r.is_system).count(), result.records.iter().filter(|r| r.is_development).count(), result.records.iter().filter(|r| r.mutable_path.is_some()).count(), result.records.iter().filter(|r| r.user_data_root_candidate.is_some()).count(), result.issues, started.elapsed().as_millis());
}
