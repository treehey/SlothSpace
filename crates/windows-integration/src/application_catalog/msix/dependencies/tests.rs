use super::*;

fn item(name: &str, flags: u32) -> RawDependency {
    RawDependency {
        family: format!("{name}_abcdefghjkmnp"),
        full: format!("{name}_1.2.3.4_x64__abcdefghjkmnp"),
        flags,
    }
}

#[test]
fn dependencies_preserve_shared_flags_and_degrade_invalid_duplicates() {
    let source = "Fixture.App_1.2.3.4_x64__abcdefghjkmnp";
    let result = collect_records(
        source,
        5,
        &AtomicBool::new(false),
        Instant::now(),
        |i| match i {
            0 => Ok(item("Fixture.Framework", 1)),
            1 => Ok(item("Fixture.Resource", 2)),
            2 => Ok(item("Fixture.Framework", 1)),
            3 => Ok(item("Fixture.App", 0)),
            _ => Ok(item("Fixture.Unknown", 0x8000_0000)),
        },
    );
    assert_eq!(result.state, DependencyState::Partial);
    assert_eq!(result.dependencies.len(), 3);
    assert!(result.dependencies[0].is_framework);
    assert!(result.dependencies[1].is_resource);
    assert!(result.dependencies[2].has_uninterpreted_flags);
    assert_eq!(result.issues.metadata, 3);
}

#[test]
fn cancellation_and_bounds_never_publish_cancelled_observations() {
    let cancelled = AtomicBool::new(false);
    let result = collect_records("source", 3, &cancelled, Instant::now(), |i| {
        if i == 1 {
            cancelled.store(true, Ordering::Relaxed);
        }
        Ok(item(&format!("Fixture.Dep{i}"), 0))
    });
    assert_eq!(result.state, DependencyState::Cancelled);
    assert!(result.dependencies.is_empty());
    let result = collect_records(
        "source",
        MAX_DEPENDENCIES + 1,
        &AtomicBool::new(false),
        Instant::now(),
        |i| Ok(item(&format!("Fixture.Dep{i}"), 0)),
    );
    assert_eq!(result.state, DependencyState::Partial);
    assert_eq!(result.visited, MAX_DEPENDENCIES);
    assert_eq!(result.issues.budget, 1);
    let result = collect_records(
        "source",
        1,
        &AtomicBool::new(false),
        Instant::now() - Duration::from_secs(4),
        |_| panic!("expired budget"),
    );
    assert_eq!(result.state, DependencyState::Partial);
    assert!(result.dependencies.is_empty());
}

#[test]
fn known_optional_and_static_flags_remain_explicit() {
    let result = collect_records("source", 1, &AtomicBool::new(false), Instant::now(), |_| {
        Ok(item("Fixture.Optional", 8 | 0x0008_0000))
    });
    assert_eq!(result.state, DependencyState::Ready);
    assert!(result.dependencies[0].is_optional);
    assert!(result.dependencies[0].is_static);
    assert!(!result.dependencies[0].has_uninterpreted_flags);
}

#[test]
fn contradictory_bundle_flags_cannot_be_treated_as_ordinary_dependencies() {
    let result = collect_records(
        "source",
        2,
        &AtomicBool::new(false),
        Instant::now(),
        |index| {
            let mut value = item("Fixture.Bundle", if index == 0 { 0 } else { 4 });
            if index == 0 {
                value.full = value.full.replace("_x64__", "_x64_~_");
            }
            Ok(value)
        },
    );
    assert_eq!(result.state, DependencyState::Partial);
    assert!(result.dependencies.is_empty());
    assert_eq!(result.issues.metadata, 2);
}

#[cfg(windows)]
#[test]
#[ignore = "explicit current-user package dependency metadata sample; aggregate output only"]
fn native_current_user_package_dependencies_smoke() {
    let packages = super::super::collect_current_user_packages(&AtomicBool::new(false));
    let mut attempted = 0;
    let mut ready = 0;
    let mut partial = 0;
    let mut unavailable = 0;
    let mut dependencies = 0;
    let mut frameworks = 0;
    let mut metadata_issues = 0;
    let mut budget_issues = 0;
    let mut uninterpreted = 0;
    let mut flags_union = 0_u32;
    for record in packages
        .records
        .iter()
        .filter(|r| r.eligible_for_install_mapping())
        .take(10)
    {
        let result = collect_package_dependencies(record, &AtomicBool::new(false));
        attempted += 1;
        dependencies += result.dependencies.len();
        frameworks += result
            .dependencies
            .iter()
            .filter(|d| d.is_framework)
            .count();
        metadata_issues += result.issues.metadata;
        budget_issues += result.issues.budget;
        uninterpreted += result
            .dependencies
            .iter()
            .filter(|d| d.has_uninterpreted_flags)
            .count();
        flags_union |= result
            .dependencies
            .iter()
            .fold(0, |acc, d| acc | d.uninterpreted_flags);
        match result.state {
            DependencyState::Ready => ready += 1,
            DependencyState::Partial => partial += 1,
            DependencyState::Unavailable => unavailable += 1,
            _ => panic!("unexpected state"),
        }
    }
    assert!(attempted > 0, "no eligible packages for this sample");
    println!("package dependency sample: packages={attempted}, ready={ready}, partial={partial}, unavailable={unavailable}, dependencies={dependencies}, frameworks={frameworks}, uninterpreted={uninterpreted}, flags_union={flags_union:#x}, metadata_issues={metadata_issues}, budget_issues={budget_issues}");
}
