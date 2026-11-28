# O2 安全审计报告

> **2026-10-31 撤回：以下 PASS 和性能推断已失效。** 同一目录可在枚举后被移到扫描根外，
> 再通过中间 junction 指回原位置，仍保留原文件身份；Windows 原生隔离夹具已复现旧 fast path
> 放行。当前代码恢复目录最终路径核验，并对活动枚举句柄限制重命名／删除共享；新的范围、测试与
> 剩余风险见 [后续修复记录](../M4B_SCAN_SCOPE_REMEDIATION.md)。下文仅保留历史审计过程。

**审查对象**: `crates/windows-integration/src/filesystem.rs` — `read_windows_directory()` 中的 O2 路径验证优化  
**变更摘要**: 对已在 `expected_directories` 中记录了 identity 的子目录，跳过 `GetFinalPathNameByHandleW` syscall，仅验证 `volume_serial` + `file_index` identity 匹配。  
**审计日期**: 2026-09-14  
**审计结论**: **PASS**

---

## 攻击面

本次变更只影响只读扫描路径（`read_windows_directory`），不涉及：

- 文件删除/移动/回收站操作
- cleanup-engine、Cleanup Basket
- 注册表读写
- 进程启动/卸载

**攻击面**：恶意或并发修改文件系统的攻击者试图让扫描跨越 `authorized_root` 边界进入保护路径。

---

## 逐项验证

### 1. Reparse Point 检查顺序（SAFETY.md §12）

```rust
// L279: open_directory_no_follow — 以 no-follow 方式打开，不跟随 symlink/Junction
let opened = crate::raw::open_directory_no_follow(directory)?;

// L282-290: reparse point 检查在 O2 fast path 之前执行
let tag = opened.attribute_tag()?;
if tag.attributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
    return Err(scope_issue(...));  // ← 在 expected_identity 检查之前
}
```

✅ **PASS**：reparse point 检查在 `expected_directories` 检查之前，O2 fast path 不绕过此检查。

### 2. TOCTOU 检测（SAFETY.md §13）

```rust
// O2: 对已知目录做 identity 对比
if expected.volume_serial != identity.volume_serial
    || Some(expected.file_index) != identity.file_index
{
    return Err(changed_issue(..., "directory identity changed after it was observed"));
}
```

**场景**：攻击者在 `remember_directory_identity`（枚举时记录）和 `open_directory_no_follow`（Worker 打开时）之间替换目录。

- 若替换目标在**同一 volume 不同路径**：`file_index` 会变化 → **检测到，返回 `changed_issue`** ✅
- 若替换目标是**同一物理文件（hard link）**：`file_index` 完全相同 → 扫描的是原始文件对象，符合预期 ✅
- 若替换为**同盘 Junction/符号链接**：`open_directory_no_follow` + `FILE_ATTRIBUTE_REPARSE_POINT` 检查在 identity 检查之前拦截 ✅

✅ **PASS**

### 3. 跨卷检查（SAFETY.md §11）

```rust
// Some 分支（已知目录）：验证 volume_serial 未跨卷
if identity.volume_serial != authorized.volume_serial {
    return Err(scope_issue(..., "directory resolved outside the authorized scan root"));
}
```

`remember_directory_identity` 写入时使用 `self.volume_serial`（来自父目录的 `volume_serial`），父目录在被打开时已验证与 `authorized.volume_serial` 相同。新扫描开始时 `expected_directories.clear()` 重置。

✅ **PASS**：expected_identity.volume_serial 一定等于 authorized.volume_serial，L325 是 defense-in-depth。

### 4. authorized root 自身的处理

`observe_windows_root` 对根目录：

1. 完整 `final_path()` 验证（L226-228）
2. 把根目录插入 `expected_directories`（L245-253）

之后对根目录调用 `read_windows_directory` 时走 `Some` 分支，跳过 `final_path`。根目录的 identity 在初始化时已通过 `final_path + path_is_within + validate_local_drive_type` 全套验证，跳过是安全的。

✅ **PASS**

### 5. `file_index = None` 的目录

`remember_directory_identity` 在 L422 做了 guard：

```rust
let Some(file_index) = entry.file_index else {
    return;  // 不插入 expected_directories
};
```

这些目录走 `None` 分支 → 完整路径验证。

✅ **PASS**

### 6. 并发安全

`expected_directories` 由 `Arc<Mutex<HashMap<...>>>` 保护，O2 的 `get().copied()` 操作在持锁期间完成，之后释放锁。后续的 identity 比较在锁外（使用已 copy 的值），是安全的：即使另一个 worker 同时 insert 新条目，already-copied 的 `expected_identity` 已经是快照值。

✅ **PASS**

---

## 测试验证

以下现有安全测试在 O2 变更后全部通过：

| 测试名称                                                                   | 覆盖场景                     | 结果    |
| -------------------------------------------------------------------------- | ---------------------------- | ------- |
| `swapped_directory_link_never_exposes_an_outside_sentinel`                 | 目录替换为 Junction 指向外部 | ✅ PASS |
| `swapped_intermediate_link_never_exposes_an_outside_sentinel`              | 中间路径组件被替换           | ✅ PASS |
| `an_ordinary_directory_replacement_is_reported_as_changed`                 | TOCTOU 普通目录替换          | ✅ PASS |
| `named_fixture_matrix_scans_pathological_without_following_reparse_points` | 各类 reparse point 场景      | ✅ PASS |
| `named_fixture_cancellation_is_terminal_and_read_only`                     | 取消不产生副作用             | ✅ PASS |
| `named_fixture_matrix_scans_small_medium_and_large_without_mutation`       | 正常扫描完整性               | ✅ PASS |

**完整运行结果**: `test result: ok. 34 passed; 0 failed; 4 ignored`

---

## 残余风险

| 风险                                     | 评估                                                                                                                                         | 状态      |
| ---------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------- | --------- |
| NTFS `file_index` 在卷内重用（极罕见）   | file_index 是 MFT record number，同一时刻不会被两个不同对象共享。删除后重用只在下次分配时，届时扫描 session 通常已重新开始。**实际风险极低** | 可接受    |
| exFAT 不提供稳定 file_index（返回 None） | 此类目录不进 expected_directories，走完整路径验证                                                                                            | 已覆盖 ✅ |
| SMB/网络卷 volume_serial 可能冲突        | `validate_local_root` 在 `observe_windows_root` 时拒绝网络驱动器                                                                             | 已覆盖 ✅ |

---

## 结论

**`PASS` 已撤回；以下为历史结论，不适用于当前代码或当前安全验收。**

O2 变更在保留以下所有安全属性的前提下跳过 `GetFinalPathNameByHandleW`：

- reparse point 检查在 identity 检查之前
- TOCTOU 检测（file_index mismatch → changed_issue）
- 跨卷检测（volume_serial 检查）
- 未知/无 file_index 目录走完整路径验证
- 所有现有安全测试通过

历史上的性能收益推断未经过本次修复后的对照验证，不再作为产品或安全结论。
