//! Windows 应用 Catalog adapter 集合（M4B WP2–WP4）。
//!
//! 各子模块通过抽象 reader/adapter trait 与真实 Windows API 解耦，
//! 便于 fixture 测试且不依赖 Win32 类型在领域层渗透。

pub mod app_paths;
pub mod app_paths_registry;
pub mod msix;
pub mod packages;
pub mod process_snapshot;
pub mod processes;
pub mod registry;
pub mod scan_binding;
pub mod shortcuts;
pub mod signature_probe;
pub mod signatures;
pub mod winget;
