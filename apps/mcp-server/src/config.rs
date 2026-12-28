//! `slothspace-mcp` 启动配置与显式授权根白名单校验（ADR-009 D03）。

use std::path::{Component, Path, PathBuf};

use cleanup_proposal::sanitize_untrusted_text;
use fs_model::FileIdentity;

/// 允许在单次 MCP 会话中同时授权的最大根目录数量。
pub const MAX_AUTHORIZED_ROOTS: usize = 16;

/// 已通过 `no-follow` 句柄核验并锚定的只读授权根。
#[derive(Clone, Debug)]
pub struct AuthorizedRoot {
    /// 不透明根标识（如 `root-01`）。
    pub root_id: String,
    /// 启动核验时的原始本地路径（仅保留在 Rust 内部供只读扫描器使用）。
    pub raw_path: PathBuf,
    /// 通过无跟随句柄获取的规范最终路径。
    pub final_path: PathBuf,
    /// 锚定对象身份，用于防扫描前目录替换。
    pub file_identity: FileIdentity,
    /// 面向外部 Agent 的展示标签（启用 `--redact-paths` 时自动脱敏）。
    pub display_label: String,
}

/// MCP Server 运行时配置。
#[derive(Clone, Debug)]
pub struct McpServerConfig {
    /// 已显式授权并锚定的扫描根列表。
    pub roots: Vec<AuthorizedRoot>,
    /// 是否对用户主目录等敏感路径前缀做脱敏替换。
    pub redact_paths: bool,
    /// 可选本地 Draft Inbox 目录（`None` 表示关闭或不可用）。
    pub draft_inbox_dir: Option<PathBuf>,
    /// 是否显式禁用 Draft-only 草案提交工具（纯只读模式）。
    pub disable_draft_submit: bool,
}

/// CLI 解析结果。
#[derive(Clone, Debug)]
pub enum CliAction {
    /// 打印帮助文本后退出。
    PrintHelp,
    /// 打印版本号后退出。
    PrintVersion,
    /// 按给定原始参数启动服务。
    Run(RawCliOptions),
}

/// 尚未执行磁盘核验的原始 CLI 参数。
#[derive(Clone, Debug, Default)]
pub struct RawCliOptions {
    /// 用户显式传入的授权根路径列表。
    pub allow_roots: Vec<PathBuf>,
    /// 是否开启路径脱敏。
    pub redact_paths: bool,
    /// 可选覆盖 Draft Inbox 路径。
    pub draft_inbox_dir: Option<PathBuf>,
    /// 是否关闭 Draft-only 提交工具。
    pub disable_draft_submit: bool,
}

/// 解析命令行参数。
pub fn parse_cli_args<I, S>(args: I) -> Result<CliAction, String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut options = RawCliOptions::default();
    let mut iter = args.into_iter();
    while let Some(arg) = iter.next() {
        let value = arg.as_ref();
        match value {
            "-h" | "--help" => return Ok(CliAction::PrintHelp),
            "-V" | "--version" => return Ok(CliAction::PrintVersion),
            "--redact-paths" => options.redact_paths = true,
            "--disable-draft-submit" => options.disable_draft_submit = true,
            "--allow-root" => {
                let path = iter
                    .next()
                    .ok_or_else(|| "缺少 `--allow-root` 参数值。".to_string())?;
                options.allow_roots.push(PathBuf::from(path.as_ref()));
            }
            "--draft-inbox" => {
                let path = iter
                    .next()
                    .ok_or_else(|| "缺少 `--draft-inbox` 参数值。".to_string())?;
                options.draft_inbox_dir = Some(PathBuf::from(path.as_ref()));
            }
            other => {
                if let Some(rest) = other.strip_prefix("--allow-root=") {
                    options.allow_roots.push(PathBuf::from(rest));
                } else if let Some(rest) = other.strip_prefix("--draft-inbox=") {
                    options.draft_inbox_dir = Some(PathBuf::from(rest));
                } else {
                    return Err(format!("未知参数：{other}（请运行 `--help` 查看用法）。"));
                }
            }
        }
    }
    Ok(CliAction::Run(options))
}

/// 按安全不变量校验并锚定全部授权扫描根，生成运行配置。
pub fn resolve_config(options: RawCliOptions) -> Result<McpServerConfig, String> {
    if options.allow_roots.len() > MAX_AUTHORIZED_ROOTS {
        return Err(format!(
            "授权扫描根数量超出上限（最多 {MAX_AUTHORIZED_ROOTS} 个）。"
        ));
    }

    let mut roots = Vec::with_capacity(options.allow_roots.len());
    for (index, raw_path) in options.allow_roots.into_iter().enumerate() {
        let root = validate_and_anchor_root(index + 1, &raw_path, options.redact_paths)?;
        if roots
            .iter()
            .any(|existing: &AuthorizedRoot| existing.file_identity == root.file_identity)
        {
            continue;
        }
        roots.push(root);
    }

    let draft_inbox_dir = if options.disable_draft_submit {
        None
    } else if let Some(custom_dir) = options.draft_inbox_dir {
        Some(validate_draft_inbox_path(&custom_dir)?)
    } else {
        cleanup_proposal::LocalDraftInbox::default_user_dir()
    };

    Ok(McpServerConfig {
        roots,
        redact_paths: options.redact_paths,
        draft_inbox_dir,
        disable_draft_submit: options.disable_draft_submit,
    })
}

/// 对可选 `--draft-inbox` 路径执行严格的本地绝对路径词法校验（防相对路径、穿越与 UNC 泄露）。
pub fn validate_draft_inbox_path(path: &Path) -> Result<PathBuf, String> {
    let raw_text = path.to_string_lossy();
    if raw_text.is_empty()
        || raw_text.contains('\0')
        || raw_text.starts_with(r"\\?\")
        || raw_text.starts_with(r"\\.\")
        || raw_text.starts_with(r"\\")
        || !path.is_absolute()
    {
        return Err(format!(
            "拒绝不安全的 Draft Inbox 路径（仅允许本地绝对路径，禁止相对路径、UNC 与设备路径）：{}",
            sanitize_untrusted_text(&raw_text, 200)
        ));
    }
    if path
        .components()
        .any(|component| matches!(component, Component::ParentDir | Component::CurDir))
    {
        return Err("拒绝包含 `.` 或 `..` 路径穿越组件的 Draft Inbox 路径。".to_string());
    }
    Ok(path.to_path_buf())
}

/// 对单个启动授权根执行词法边界 + `no-follow` Win32 句柄核验。
pub fn validate_and_anchor_root(
    ordinal: usize,
    path: &Path,
    redact_paths: bool,
) -> Result<AuthorizedRoot, String> {
    let raw_text = path.to_string_lossy();
    if raw_text.is_empty()
        || raw_text.contains('\0')
        || raw_text.starts_with(r"\\?\")
        || raw_text.starts_with(r"\\.\")
        || raw_text.starts_with(r"\\")
        || !path.is_absolute()
    {
        return Err(format!(
            "拒绝不安全的授权根路径（仅允许本地绝对路径，禁止相对路径、UNC 与设备路径）：{}",
            sanitize_untrusted_text(&raw_text, 200)
        ));
    }
    if path
        .components()
        .any(|component| matches!(component, Component::ParentDir | Component::CurDir))
    {
        return Err("拒绝包含 `.` 或 `..` 路径穿越组件的授权根。".to_string());
    }

    let metadata = windows_integration::inspect_path(path).map_err(|error| {
        format!(
            "无法以只读无跟随方式核验授权根 `{}`：{error}",
            sanitize_untrusted_text(&raw_text, 200)
        )
    })?;
    if metadata.reparse_tag.is_some() {
        return Err("拒绝将符号链接、Junction 或其他重解析点设为授权扫描根。".to_string());
    }
    const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;
    if metadata.attributes & FILE_ATTRIBUTE_DIRECTORY == 0 {
        return Err("授权扫描根必须为已存在的本地目录。".to_string());
    }
    let file_identity = metadata
        .file_identity
        .ok_or_else(|| "无法读取授权扫描根的稳定对象身份（FileIdentity）。".to_string())?;

    let display_label = format_display_path(path, redact_paths);
    Ok(AuthorizedRoot {
        root_id: format!("root-{ordinal:02}"),
        raw_path: path.to_path_buf(),
        final_path: metadata.final_path,
        file_identity,
        display_label,
    })
}

/// 按需对输出路径执行用户目录前缀脱敏与不可信字符清洗。
pub fn format_display_path(path: &Path, redact: bool) -> String {
    let raw = strip_verbatim_prefix(&path.to_string_lossy()).to_string();
    let masked = if redact {
        redact_sensitive_prefixes(&raw)
    } else {
        raw
    };
    sanitize_untrusted_text(&masked, 4_096)
}

fn strip_verbatim_prefix(value: &str) -> &str {
    value.strip_prefix(r"\\?\").unwrap_or(value)
}

fn redact_sensitive_prefixes(value: &str) -> String {
    let replacements = [
        ("LOCALAPPDATA", "<LOCALAPPDATA>"),
        ("APPDATA", "<APPDATA>"),
        ("USERPROFILE", "<USER_PROFILE>"),
    ];
    let lower = value.to_lowercase();
    for (env_key, placeholder) in replacements {
        let Ok(prefix) = std::env::var(env_key) else {
            continue;
        };
        let trimmed = prefix.trim_end_matches(['\\', '/']);
        if trimmed.is_empty() {
            continue;
        }
        let prefix_lower = trimmed.to_lowercase();
        if lower == prefix_lower {
            return placeholder.to_string();
        }
        if lower.starts_with(&prefix_lower) {
            let suffix = &value[trimmed.len()..];
            if suffix.starts_with('\\') || suffix.starts_with('/') {
                return format!("{placeholder}{suffix}");
            }
        }
    }
    value.to_string()
}

/// 返回命令行帮助文本。
pub fn help_text() -> &'static str {
    "SlothSpace Local Safe MCP Server (stdio JSON-RPC 2.0, ADR-009)\n\
     \n\
     Usage:\n\
       slothspace-mcp --allow-root <LOCAL_DIR> [--allow-root <DIR2>] [OPTIONS]\n\
     \n\
     Options:\n\
       --allow-root <PATH>     Explicitly authorize a local directory for read-only scanning (repeatable, max 16)\n\
       --redact-paths          Mask USERPROFILE / APPDATA / LOCALAPPDATA prefixes in tool responses\n\
       --draft-inbox <DIR>     Override local Draft Inbox directory (Draft-only proposals for SlothSpace Desktop)\n\
       --disable-draft-submit  Disable Draft-only proposal submission (strictly read-only tool surface)\n\
       -h, --help              Show this help message\n\
       -V, --version           Show version\n\
     \n\
     Safety invariants:\n\
       - Zero destructive execution, Recycle Bin, uninstall, shell, elevation, or file-content reading tools.\n\
       - Draft proposals never touch user files; review and confirmation stay in SlothSpace Desktop.\n"
}
