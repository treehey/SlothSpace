//! Read-only, scan-node identity revalidation for future application rule matching.
//!
//! The caller must obtain the nodes and root anchor from one completed, current scan, authorize
//! the root independently, and discard results on a generation change.
//! A match is a momentary observation, not a classification or permission to mutate anything.

use std::path::Path;

use crate::filesystem::ScanRootAnchor;
use fs_model::{FileSystemNode, NodeId};
use scan_core::CancellationToken;

/// Outcome deliberately contains neither paths nor native errors.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScanBindingResult {
    /// The requested node and every supplied ancestor matched at observation time.
    Observed(NodeId),
    /// The supplied node chain is malformed, incomplete, or too deep.
    InvalidChain,
    /// An identity, type, final path, or hard-link constraint changed or was ambiguous.
    ChangedOrAmbiguous,
    /// Metadata could not be read without following the final component.
    Unavailable,
    /// Cancellation was observed; no observation is returned.
    Cancelled,
    /// The cooperative time budget was exceeded; no observation is returned.
    BudgetExceeded,
    /// Another binding is still running, including an OS call that has not returned.
    Busy,
    /// This adapter requires Windows.
    Unsupported,
}

/// Check a root-to-leaf chain against the handle-derived anchor of a completed scan.
///
/// The caller must still bind the chain and anchor to the current scan generation and authorize
/// the rule root independently. This is a read-only, transient observation, not ownership or
/// authority to modify files.
pub fn observe_anchored_scan_binding(
    chain: &[FileSystemNode],
    anchor: &ScanRootAnchor,
    cancellation: &CancellationToken,
) -> ScanBindingResult {
    if cancellation.is_cancelled() {
        return ScanBindingResult::Cancelled;
    }
    let Some(root) = chain.first().filter(|node| anchor.matches_root(node)) else {
        return ScanBindingResult::InvalidChain;
    };
    let Some(expected_root) = anchor.expected_final_path(root) else {
        return ScanBindingResult::InvalidChain;
    };
    #[cfg(windows)]
    {
        windows::observe(
            chain,
            &expected_root,
            Some(&anchor.root_handle),
            &|| cancellation.is_cancelled(),
            |_| {},
        )
    }
    #[cfg(not(windows))]
    {
        let _ = expected_root;
        ScanBindingResult::Unsupported
    }
}

/// Check a root-to-leaf chain of current scan nodes against the live filesystem.
///
/// `expected_root_final_path` must be a trusted final path captured for the same root during
/// the completed scan; obtaining/authorizing that value is the caller's responsibility. The
/// chain must be selected from that scan, not constructed from renderer-provided paths. No
/// generation or token-root provenance can be established by this function. Holds up to 64
/// read-attribute handles and rechecks them, but cannot guarantee that rename is prevented. Native
/// calls cannot be preempted by the cooperative three-second budget or cancellation.
#[cfg(test)]
pub(crate) fn observe_scan_binding(
    chain: &[FileSystemNode],
    expected_root_final_path: &Path,
    cancellation: &CancellationToken,
) -> ScanBindingResult {
    #[cfg(windows)]
    {
        windows::observe(
            chain,
            expected_root_final_path,
            None,
            &|| cancellation.is_cancelled(),
            |_| {},
        )
    }
    #[cfg(not(windows))]
    {
        let _ = (chain, expected_root_final_path, cancellation);
        ScanBindingResult::Unsupported
    }
}

/// Probe one direct child while the scanned parent chain is pinned and revalidated.
///
/// The caller must select the chain and anchor from the same current completed scan. This result
/// is transient, exposes no path, and never grants ownership or permission to mutate anything.
pub fn probe_anchored_child(
    chain: &[FileSystemNode],
    anchor: &ScanRootAnchor,
    child: &Path,
    cancelled: &std::sync::atomic::AtomicBool,
) -> super::registry::RegistryLocationProbe {
    use super::registry::RegistryLocationProbe;
    use std::sync::atomic::Ordering;
    if cancelled.load(Ordering::Relaxed) {
        return RegistryLocationProbe::Indeterminate;
    }
    let Some(root) = chain.first().filter(|node| anchor.matches_root(node)) else {
        return RegistryLocationProbe::Indeterminate;
    };
    let Some(parent) = chain
        .last()
        .filter(|node| node.node_type == fs_model::NodeType::Directory)
    else {
        return RegistryLocationProbe::Indeterminate;
    };
    let Some(name) = child.file_name() else {
        return RegistryLocationProbe::Indeterminate;
    };
    if parent.path.join(name) != child {
        return RegistryLocationProbe::Indeterminate;
    }
    let Some(expected_root) = anchor.expected_final_path(root) else {
        return RegistryLocationProbe::Indeterminate;
    };
    #[cfg(windows)]
    {
        let outcome = std::cell::Cell::new(RegistryLocationProbe::Indeterminate);
        let state = windows::observe(
            chain,
            &expected_root,
            Some(&anchor.root_handle),
            &|| cancelled.load(Ordering::Relaxed),
            |parent_handle| {
                outcome.set(parent_handle.probe_child(name));
            },
        );
        if state == ScanBindingResult::Observed(parent.id) {
            outcome.get()
        } else {
            RegistryLocationProbe::Indeterminate
        }
    }
    #[cfg(not(windows))]
    {
        let _ = expected_root;
        RegistryLocationProbe::Indeterminate
    }
}

#[cfg(all(test, windows))]
pub(crate) fn with_pinned_chain_for_test(
    chain: &[FileSystemNode],
    anchor: &ScanRootAnchor,
    callback: impl FnOnce(),
) -> ScanBindingResult {
    let Some(root) = chain.first().filter(|node| anchor.matches_root(node)) else {
        return ScanBindingResult::InvalidChain;
    };
    let Some(expected) = anchor.expected_final_path(root) else {
        return ScanBindingResult::InvalidChain;
    };
    windows::observe(
        chain,
        &expected,
        Some(&anchor.root_handle),
        &|| false,
        |_| callback(),
    )
}

#[cfg(windows)]
mod windows {
    use std::collections::HashSet;
    use std::path::{Component, Path, PathBuf, Prefix};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};

    use fs_model::{FileSystemNode, NodeType, ScanState};
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT,
    };

    use super::ScanBindingResult as Result;
    use crate::filesystem::{path_is_within, supported_local_drive_type};

    const MAX_CHAIN: usize = 64;
    const BUDGET: Duration = Duration::from_secs(3);
    static IN_FLIGHT: AtomicBool = AtomicBool::new(false);

    struct Slot;

    impl Drop for Slot {
        fn drop(&mut self) {
            IN_FLIGHT.store(false, Ordering::Release);
        }
    }

    fn checkpoint(cancel: &dyn Fn() -> bool, started: Instant) -> std::result::Result<(), Result> {
        if cancel() {
            Err(Result::Cancelled)
        } else if started.elapsed() >= BUDGET {
            Err(Result::BudgetExceeded)
        } else {
            Ok(())
        }
    }

    fn local_absolute_path(path: &Path) -> bool {
        let mut components = path.components();
        matches!(components.next(), Some(Component::Prefix(prefix)) if matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_)))
            && matches!(components.next(), Some(Component::RootDir))
            && components.all(|part| matches!(part, Component::Normal(_)))
    }

    fn valid_chain(chain: &[FileSystemNode], root: &Path) -> bool {
        if chain.is_empty()
            || chain.len() > MAX_CHAIN
            || !local_absolute_path(root)
            || !local_absolute_path(&chain[0].path)
        {
            return false;
        }
        let mut ids = HashSet::with_capacity(chain.len());
        for (index, node) in chain.iter().enumerate() {
            if !ids.insert(node.id)
                || !node.path.is_absolute()
                || node.file_id.is_none()
                || node.reparse_tag.is_some()
                || node.scan_state != ScanState::Complete
                || node.node_type == NodeType::ReparsePoint
                || (index + 1 < chain.len() && node.node_type != NodeType::Directory)
            {
                return false;
            }
            if index > 0 {
                let parent = &chain[index - 1];
                let mut components = Path::new(&node.name).components();
                if !matches!(components.next(), Some(Component::Normal(_)))
                    || components.next().is_some()
                    || node.parent_id != Some(parent.id)
                    || parent.path.join(&node.name) != node.path
                {
                    return false;
                }
            }
        }
        chain[0].node_type == NodeType::Directory && chain[0].parent_id.is_none()
    }

    fn same_path(left: &Path, right: &Path) -> bool {
        path_is_within(left, right) && path_is_within(right, left)
    }

    pub(super) fn observe(
        chain: &[FileSystemNode],
        expected_root: &Path,
        root_handle: Option<&crate::raw::RawOpenedPath>,
        cancel: &dyn Fn() -> bool,
        on_pinned: impl FnOnce(&crate::raw::RawOpenedPath),
    ) -> Result {
        let started = Instant::now();
        if let Err(result) = checkpoint(cancel, started) {
            return result;
        }
        if !valid_chain(chain, expected_root) {
            return Result::InvalidChain;
        }
        if IN_FLIGHT
            .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
            .is_err()
        {
            return Result::Busy;
        }
        let _slot = Slot;
        for path in [chain[0].path.as_path(), expected_root] {
            match crate::raw::drive_type(path) {
                Ok(kind) if supported_local_drive_type(kind) => {}
                Ok(_) => return Result::InvalidChain,
                Err(_) => return Result::Unavailable,
            }
            if let Err(result) = checkpoint(cancel, started) {
                return result;
            }
        }
        let mut handles: Vec<crate::raw::RawOpenedPath> = Vec::with_capacity(chain.len());
        let mut expected = PathBuf::from(expected_root);
        for (index, node) in chain.iter().enumerate() {
            if let Err(result) = checkpoint(cancel, started) {
                return result;
            }
            if index > 0 {
                expected.push(&node.name);
            }
            let handle = if let Some(root) = root_handle {
                if index == 0 {
                    root.clone()
                } else {
                    match handles
                        .last()
                        .expect("parent handle")
                        .open_relative_child(std::ffi::OsStr::new(&node.name))
                    {
                        Ok(Some(handle)) => handle,
                        _ => return Result::Unavailable,
                    }
                }
            } else {
                match crate::raw::open_metadata_pinned_no_follow(&node.path) {
                    Ok(handle) => handle,
                    Err(_) => return Result::Unavailable,
                }
            };
            let (Ok(tag), Ok(identity), Ok(final_path)) = (
                handle.attribute_tag(),
                handle.file_identity(),
                handle.final_path(),
            ) else {
                return Result::Unavailable;
            };
            let is_dir = tag.attributes & FILE_ATTRIBUTE_DIRECTORY != 0;
            let Some(scanned_identity) = node.file_id else {
                return Result::InvalidChain;
            };
            if tag.attributes & FILE_ATTRIBUTE_REPARSE_POINT != 0
                || is_dir != (node.node_type == NodeType::Directory)
                || identity.volume_serial != scanned_identity.volume_serial
                || identity.file_index != Some(scanned_identity.file_index)
                || (!is_dir && identity.hard_link_count != Some(1))
                || !same_path(&expected, &final_path)
            {
                return Result::ChangedOrAmbiguous;
            }
            handles.push(handle);
        }
        // Recheck the same live handles after opening the complete chain. This detects changes
        // visible at checkpoints, but does not promise immunity to all filesystem/filter races.
        let mut on_pinned = Some(on_pinned);
        for pass in 0..2 {
            expected = PathBuf::from(expected_root);
            for (index, (node, handle)) in chain.iter().zip(&handles).enumerate() {
                if let Err(result) = checkpoint(cancel, started) {
                    return result;
                }
                if index > 0 {
                    expected.push(&node.name);
                }
                let (Ok(tag), Ok(identity), Ok(path)) = (
                    handle.attribute_tag(),
                    handle.file_identity(),
                    handle.final_path(),
                ) else {
                    return Result::Unavailable;
                };
                let is_dir = tag.attributes & FILE_ATTRIBUTE_DIRECTORY != 0;
                let scanned = node.file_id.expect("validated identity");
                if tag.attributes & FILE_ATTRIBUTE_REPARSE_POINT != 0
                    || is_dir != (node.node_type == NodeType::Directory)
                    || identity.volume_serial != scanned.volume_serial
                    || identity.file_index != Some(scanned.file_index)
                    || (!is_dir && identity.hard_link_count != Some(1))
                    || !same_path(&expected, &path)
                {
                    return Result::ChangedOrAmbiguous;
                }
            }
            if pass == 0 {
                on_pinned.take().expect("one pinned callback")(
                    handles.last().expect("validated chain"),
                );
            }
        }
        if let Err(result) = checkpoint(cancel, started) {
            return result;
        }
        Result::Observed(chain.last().expect("validated nonempty chain").id)
    }
}
