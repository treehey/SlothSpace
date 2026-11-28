# Build & Verification Scripts · 构建与隔离验证脚本

Automation scripts for repository governance, reproducible packaging, and isolated Windows filesystem/safety testing.

---

## Scripts

| Script                                                       | Purpose / 用途说明                                                                                                                                                                                                                                                                                                                                                                                              |
| :----------------------------------------------------------- | :-------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| [`check-repo-hygiene.mjs`](./check-repo-hygiene.mjs)         | Automated repository governance gate (`pnpm repo:check`): verifies Cargo/npm/Tauri version parity, read-only default feature boundary (`default = []`), Git tracked-file & host-path hygiene, and all relative Markdown/image links across multilingual docs.                                                                                                                                                   |
| [`build-portable.ps1`](./build-portable.ps1)                 | Enforces a clean tracked working tree, builds the default read-only `0.1.0 Preview` Tauri release (`SlothSpace.exe`), current-user NSIS installer (`SlothSpace_0.1.0_x64-setup.exe`), portable archive (`SlothSpace-0.1.0-portable-x64.zip` with `LICENSE`, `README-PREVIEW.txt`, `THIRD_PARTY_NOTICES.txt`, and `BUILD_MANIFEST.txt`), plus `BUILD_MANIFEST.txt` and `SHA256SUMS.txt` under `output/release/`. |
| [`m3-disposable-vhd.ps1`](./m3-disposable-vhd.ps1)           | Creates, mounts, tests, and tears down a disposable VHD volume for isolated M3 Recycle Bin verification without touching real user volumes.                                                                                                                                                                                                                                                                     |
| [`run-m3-acl-integration.ps1`](./run-m3-acl-integration.ps1) | Runs M3 access-denied / ACL boundary integration checks inside process-owned temporary directories.                                                                                                                                                                                                                                                                                                             |

---

## Safety Rule

Never modify scripts to touch real user folders, installed applications, or host registry keys outside isolated temporary roots or disposable VHD/VM environments (see [`CONTRIBUTING.md`](../CONTRIBUTING.md) and [`docs/SAFETY.md`](../docs/SAFETY.md)).
