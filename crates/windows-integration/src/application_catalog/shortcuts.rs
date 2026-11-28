//! Bounded Start Menu cached-target observations. No Shell resolution or execution.
//!
//! This is a restricted WP3 slice: IDList-only, advertised, environment, network and
//! unsupported links remain partial. Argument contents and unrelated properties are not read.

use std::io::{self, Read, Seek, SeekFrom};
use std::sync::atomic::{AtomicBool, Ordering};

use super::app_paths_registry::app_path_target_key;
use super::registry::RegistrySourceCompleteness;

/// Fixed Start Menu scopes; callers cannot supply a directory.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StartMenuScope {
    /// Current user's Start Menu.
    User,
    /// All-users Start Menu.
    Public,
}

impl StartMenuScope {
    /// Redaction-safe provenance, explicitly identifying the limited parser.
    pub fn label(self) -> &'static str {
        match self {
            Self::User => "start-menu-user-cached",
            Self::Public => "start-menu-public-cached",
        }
    }
}

/// Literal, untrusted cached target. Intentionally no Debug or serialization.
#[derive(Clone)]
pub struct CachedShortcutTarget {
    /// Rust-only literal target; never a command, installation root or renderer path.
    pub target_path: String,
}

/// Same-handle shortcut identity observation; paths and IDs remain Rust-only.
#[derive(Clone)]
pub struct ShortcutIdentityObservation {
    /// Untrusted application model identity, never an operation target.
    pub app_id: ShortcutAppId,
    /// Optional literal cached target from the same opened file, not proof of ownership.
    pub target_key: Option<String>,
}

/// Untrusted same-handle path hints; never Debug, serialized, executed, or used as authority.
#[derive(Clone, Default)]
pub struct ShortcutPathContext {
    /// Literal local working-directory comparison hint, if present and supported.
    pub working_directory_key: Option<String>,
    /// Literal local icon-location comparison hint, if present and supported.
    pub icon_location_key: Option<String>,
    /// The validated header declares StringData arguments; contents are never intentionally read.
    /// This is an untrusted flag, not a command or proof that arguments are safe.
    pub has_arguments: bool,
    /// Optional same-handle target hint, not proof of ownership.
    pub target_key: Option<String>,
}

/// Per-file results, kept independent because either field may be unavailable.
#[cfg(any(windows, test))]
pub(crate) struct ShortcutContents {
    pub(crate) target: io::Result<String>,
    pub(crate) app_id: io::Result<Option<ShortcutAppId>>,
    pub(crate) context: io::Result<ShortcutPathContext>,
}

/// Aggregate failure categories; never contain a filename, path or native error text.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ShortcutIssueCounts {
    /// Enumeration failed or returned an incomplete tree.
    pub enumeration: u32,
    /// A valid-looking format/target is outside the supported cached-target subset.
    pub unsupported: u32,
    /// Truncated or malformed cached data.
    pub malformed: u32,
    /// Opening, identity validation or content access failed.
    pub read_failed: u32,
    /// An entry, link, byte or cooperative time budget was reached.
    pub budget: u32,
    /// Explicit caller cancellation.
    pub cancelled: u32,
    /// The fixed source could not be discovered or is unsupported on this platform.
    pub unavailable: u32,
}

impl ShortcutIssueCounts {
    /// Saturating total for the existing renderer source-state counter.
    pub fn total(self) -> u32 {
        [
            self.enumeration,
            self.unsupported,
            self.malformed,
            self.read_failed,
            self.budget,
            self.cancelled,
            self.unavailable,
        ]
        .into_iter()
        .fold(0, u32::saturating_add)
    }
}

/// Path-free observations of work performed by one source collection.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ShortcutCollectionMetrics {
    /// Entries reported by the bounded scanner (not necessarily retained).
    pub entries_seen: u64,
    /// Most shortcut nodes retained for parsing.
    pub retained_links: usize,
    /// Files scheduled for content access.
    pub attempted_links: u64,
    /// Bytes actually returned by content reads, including unsuccessful parses.
    pub content_bytes: u64,
    /// Largest individual content-read request in bytes.
    pub largest_read_request: usize,
    /// Source-call workers still unwinding at enumeration completion.
    pub lingering_workers: u64,
}

/// Bounded source result; issue counts contain no shortcut names or paths.
#[derive(Clone)]
pub struct StartMenuObservation {
    /// Fixed source scope.
    pub scope: StartMenuScope,
    /// Eligible cached targets; duplicates do not imply distinct applications.
    pub targets: Vec<CachedShortcutTarget>,
    /// Raw current-generation identities, never renderer DTOs or cleanup authority.
    pub app_ids: Vec<ShortcutIdentityObservation>,
    /// Raw local path hints, Rust-only and not application identity or cleanup authority.
    pub contexts: Vec<ShortcutPathContext>,
    /// Rust-side categorized counts; no additional renderer protocol is introduced.
    pub issues: ShortcutIssueCounts,
    /// Rust-side resource observations, not performance guarantees.
    pub metrics: ShortcutCollectionMetrics,
    /// This limited parser always reports partial, even after complete enumeration.
    pub completeness: RegistrySourceCompleteness,
}

impl StartMenuObservation {
    /// Aggregate count derived from the categorized counts; not a unique-file count.
    pub fn issue_count(&self) -> u32 {
        self.issues.total()
    }
}

/// Read only the two fixed Windows Start Menu roots. No arbitrary path port is exposed.
pub fn collect_start_menu(cancelled: &AtomicBool) -> Vec<StartMenuObservation> {
    let mut result = Vec::with_capacity(2);
    for scope in [StartMenuScope::User, StartMenuScope::Public] {
        if cancelled.load(Ordering::Relaxed) {
            break;
        }
        #[cfg(windows)]
        let observed = collection::collect_scope(scope, cancelled);
        #[cfg(not(windows))]
        let observed = StartMenuObservation {
            scope,
            targets: vec![],
            app_ids: vec![],
            contexts: vec![],
            issues: ShortcutIssueCounts {
                unavailable: 1,
                ..Default::default()
            },
            metrics: ShortcutCollectionMetrics::default(),
            completeness: RegistrySourceCompleteness::Unavailable,
        };
        let stopped = observed.completeness == RegistrySourceCompleteness::Cancelled;
        result.push(observed);
        if stopped {
            break;
        }
    }
    result
}

#[cfg(any(windows, test))]
mod collection;
#[cfg(any(windows, test))]
mod context;
#[cfg(any(windows, test))]
pub(crate) use collection::{ControlledReader, ReadControl};
#[cfg(any(windows, test))]
pub(crate) use context::read_shortcut_context;

const HEADER_SIZE: usize = 0x4c;
const MAX_LINK_INFO_BYTES: usize = 64 * 1024;
const SHELL_LINK_CLSID: [u8; 16] = [1, 0x14, 2, 0, 0, 0, 0, 0, 0xc0, 0, 0, 0, 0, 0, 0, 0x46];

fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "unsupported or invalid cached shortcut target",
    )
}

fn unsupported() -> io::Error {
    io::Error::new(
        io::ErrorKind::Unsupported,
        "unsupported cached shortcut format or target",
    )
}

fn u32_at(bytes: &[u8], offset: usize) -> io::Result<usize> {
    Ok(u32::from_le_bytes(
        bytes
            .get(offset..offset.checked_add(4).ok_or_else(invalid)?)
            .ok_or_else(invalid)?
            .try_into()
            .map_err(|_| invalid())?,
    ) as usize)
}

/// Reads only header, IDList size and LinkInfo. Does not read StringData/ExtraData.
pub(crate) fn read_cached_target(reader: &mut (impl Read + Seek)) -> io::Result<String> {
    let mut header = [0; HEADER_SIZE];
    reader.read_exact(&mut header)?;
    if u32_at(&header, 0)? != HEADER_SIZE || header[4..20] != SHELL_LINK_CLSID {
        return Err(invalid());
    }
    let flags = u32_at(&header, 20)?;
    // ForceNoLinkInfo, environment/Darwin/alias/UNC preferences cannot be interpreted
    // as an ordinary local cached executable. No fallback to PIDL or StringData.
    if flags & 2 == 0 || flags & (0x100 | 0x200 | 0x1000 | 0x800000 | 0x2000000 | 0x4000000) != 0 {
        return Err(unsupported());
    }
    if flags & 1 != 0 {
        let mut size = [0; 2];
        reader.read_exact(&mut size)?;
        reader.seek(SeekFrom::Current(i64::from(u16::from_le_bytes(size))))?;
    }
    let mut size = [0; 4];
    reader.read_exact(&mut size)?;
    let size = u32::from_le_bytes(size) as usize;
    if !(0x1c..=MAX_LINK_INFO_BYTES).contains(&size) {
        return Err(invalid());
    }
    let mut info = vec![0; size];
    info[..4].copy_from_slice(&(size as u32).to_le_bytes());
    reader.read_exact(&mut info[4..])?;
    let header_size = u32_at(&info, 4)?;
    if !(header_size == 0x1c || header_size >= 0x24) || header_size > size {
        return Err(invalid());
    }
    if u32_at(&info, 8)? != 1 || u32_at(&info, 20)? != 0 {
        return Err(unsupported());
    }
    let volume = u32_at(&info, 12)?;
    for field in [12, 16, 24] {
        let offset = u32_at(&info, field)?;
        if offset < header_size || offset >= size {
            return Err(invalid());
        }
    }
    let volume_size = u32_at(&info, volume)?;
    if volume < header_size
        || volume_size < 16
        || volume.checked_add(volume_size).is_none_or(|end| end > size)
    {
        // DRIVE_FIXED only; no network/removable lookup.
        return Err(invalid());
    }
    if u32_at(&info, volume + 4)? != 3 {
        return Err(unsupported());
    }
    let string = |offset: usize, unicode: bool| -> io::Result<String> {
        if offset < header_size || offset >= size {
            return Err(invalid());
        }
        let tail = &info[offset..];
        if unicode {
            let mut units = Vec::new();
            for pair in tail.as_chunks::<2>().0.iter().take(1025) {
                let unit = u16::from_le_bytes([pair[0], pair[1]]);
                if unit == 0 {
                    return String::from_utf16(&units).map_err(|_| invalid());
                }
                units.push(unit);
            }
        } else if let Some(end) = tail.iter().take(1025).position(|b| *b == 0) {
            if tail[..end].is_ascii() {
                return String::from_utf8(tail[..end].to_vec()).map_err(|_| invalid());
            }
            return Err(unsupported());
        }
        Err(invalid())
    };
    // Unicode is authoritative. Malformed Unicode must never fall back to ANSI.
    let unicode = header_size >= 0x24;
    let base = string(u32_at(&info, if unicode { 28 } else { 16 })?, unicode)?;
    let suffix = string(u32_at(&info, if unicode { 32 } else { 24 })?, unicode)?;
    let target = format!("{base}{suffix}");
    if target.len() > 4096 || target.contains('"') {
        return Err(invalid());
    }
    app_path_target_key(&target).ok_or_else(unsupported)?;
    Ok(target)
}

#[cfg(test)]
mod tests;

#[cfg_attr(not(any(windows, test)), allow(dead_code))]
mod app_id;
#[cfg(windows)]
pub(crate) use app_id::read_shortcut_app_id;
pub use app_id::ShortcutAppId;
