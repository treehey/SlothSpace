use super::*;

const FAMILY: &str = "Fixture.App_abcdefghjkmnp";

fn record() -> MsixPackageRecord {
    MsixPackageRecord {
        family_name: FAMILY.into(),
        full_name: "Fixture.App_1.2.3.4_x64__abcdefghjkmnp".into(),
        display_name: "Fixture".into(),
        installed_path: None,
        mutable_path: None,
        user_data_root_candidate: None,
        is_framework: false,
        is_resource: false,
        is_bundle: false,
        is_system: false,
        is_development: false,
    }
}

#[test]
fn app_ids_are_family_bound_bounded_and_distinct() {
    let cases = [
        format!("{FAMILY}!Main"),
        format!("{FAMILY}!Secondary.App"),
        format!("{FAMILY}!MAIN"),
        "Other.App_abcdefghjkmnp!Main".into(),
        format!("{FAMILY}!CON"),
        format!("{FAMILY}!1Invalid"),
        format!("{FAMILY}!Main --arg"),
    ];
    let result = collect_entries(
        FAMILY,
        cases.len() as u32,
        &AtomicBool::new(false),
        Instant::now(),
        |i| Ok(cases[i as usize].clone()),
    );
    assert_eq!(result.state, AppEntryState::Partial);
    assert_eq!(result.entries.len(), 2);
    assert_eq!(result.issues.metadata, 5);
    assert_eq!(result.entries[0].as_str(), format!("{FAMILY}!Main"));
}

#[test]
fn cancellation_budget_and_native_slot_fail_closed() {
    let cancelled = AtomicBool::new(false);
    let result = collect_entries(FAMILY, 3, &cancelled, Instant::now(), |i| {
        if i == 1 {
            cancelled.store(true, Ordering::Relaxed);
        }
        Ok(format!("{FAMILY}!App{i}"))
    });
    assert_eq!(result.state, AppEntryState::Cancelled);
    assert!(result.entries.is_empty());
    let result = collect_entries(FAMILY, 1000, &AtomicBool::new(false), Instant::now(), |i| {
        Ok(format!("{FAMILY}!App{i}"))
    });
    assert_eq!(result.state, AppEntryState::Partial);
    assert_eq!(result.visited, 100);
    assert_eq!(result.issues.budget, 1);
    let result = collect_entries(
        FAMILY,
        1,
        &AtomicBool::new(false),
        Instant::now() - Duration::from_secs(4),
        |_| panic!("expired budget must not read"),
    );
    assert_eq!(result.state, AppEntryState::Partial);
    assert!(result.entries.is_empty());
    let guard = ActiveGuard::acquire().expect("test slot");
    assert_eq!(
        collect_package_app_entries(&record(), &AtomicBool::new(false)).state,
        AppEntryState::Busy
    );
    assert_eq!(
        super::super::dependencies::collect_package_dependencies(
            &record(),
            &AtomicBool::new(false)
        )
        .state,
        super::super::dependencies::DependencyState::Busy
    );
    drop(guard);
    assert!(ActiveGuard::acquire().is_some());
}

#[test]
fn package_identity_must_still_match_original_observation() {
    let record = record();
    assert!(same_package_identity(
        &record,
        &record.family_name.to_ascii_uppercase(),
        &record.full_name.to_ascii_uppercase()
    ));
    assert!(!same_package_identity(
        &record,
        "Other.App_abcdefghjkmnp",
        &record.full_name
    ));
    assert!(!same_package_identity(
        &record,
        &record.family_name,
        "Fixture.App_2.0.0.0_x64__abcdefghjkmnp"
    ));
    let mut system = record.clone();
    system.is_system = true;
    assert!(!same_package_identity(
        &system,
        &record.family_name,
        &record.full_name
    ));
}

#[test]
fn missing_entry_is_partial_without_discarding_valid_siblings() {
    let result = collect_entries(FAMILY, 3, &AtomicBool::new(false), Instant::now(), |i| {
        if i == 1 {
            Err(())
        } else {
            Ok(format!("{FAMILY}!App{i}"))
        }
    });
    assert_eq!(result.state, AppEntryState::Partial);
    assert_eq!(result.entries.len(), 2);
    assert_eq!(result.visited, 3);
    assert_eq!(result.issues.metadata, 1);
    let empty = collect_entries(FAMILY, 0, &AtomicBool::new(false), Instant::now(), |_| {
        panic!("zero entries must not read")
    });
    assert_eq!(empty.state, AppEntryState::Ready);
    assert!(empty.entries.is_empty());
}

#[cfg(windows)]
#[test]
#[ignore = "explicit read-only package app-entry sample; aggregate counts only"]
fn native_current_user_package_app_entries_smoke() {
    let packages = super::super::collect_current_user_packages(&AtomicBool::new(false));
    let mut attempted = 0;
    let mut ready = 0;
    let mut partial = 0;
    let mut unavailable = 0;
    let mut entries = 0;
    for record in packages
        .records
        .iter()
        .filter(|r| r.eligible_for_install_mapping())
        .take(10)
    {
        let result = collect_package_app_entries(record, &AtomicBool::new(false));
        attempted += 1;
        entries += result.entries.len();
        match result.state {
            AppEntryState::Ready => ready += 1,
            AppEntryState::Partial => partial += 1,
            AppEntryState::Unavailable => unavailable += 1,
            _ => panic!("unexpected on-demand state"),
        }
    }
    assert!(
        attempted > 0,
        "no eligible current-user packages for this sample"
    );
    println!("package app-entry sample: packages={attempted}, ready={ready}, partial={partial}, unavailable={unavailable}, entries={entries}");
}
