<#
.SYNOPSIS
  生成绑定精确源码提交的 SlothSpace 0.2.0 Preview 免安装 ZIP、NSIS 安装包、可选本地安全 MCP 二进制、BUILD_MANIFEST.txt 与 SHA256SUMS.txt。

.DESCRIPTION
  1. 默认校验已跟踪工作树必须干净（无未提交修改，防止产物与源码提交脱节；本地调试可传 -AllowDirty）。
  2. 默认使用 v0.2 Cargo features（`default = ["cleanup-basket"]`，不含任何 `experimental-*`）执行 Tauri NSIS 构建
     并构建独立零写本地 stdio MCP Server（`slothspace-mcp.exe`）；传入 `-ReadOnly` 可构建 `--no-default-features` 纯只读版本。
  3. 将 SlothSpace.exe、LICENSE、README-PREVIEW.txt、THIRD_PARTY_NOTICES.txt 与记录精确源码提交及工具链版本的
     BUILD_MANIFEST.txt 复制到 output/release/SlothSpace-<version>-portable-x64 并压缩为免安装 ZIP。
  4. 将 NSIS 安装包与独立 `slothspace-mcp.exe` 便携包复制到 output/release/，并写入完整 BUILD_MANIFEST.txt 与 SHA256SUMS.txt。

  脚本只在仓库 output/release/ 下写入；不会推送、上传或发布任何内容。
  传入 -SkipBuild 可复用已有的 target/release 产物（仅用于重新整理打包目录）。
#>
[CmdletBinding()]
param(
  [switch]$SkipBuild,
  [switch]$AllowDirty,
  [switch]$ReadOnly
)

$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
Set-Location $repo

$trackedDirty = (& git status --porcelain --untracked-files=no)
$isTrackedClean = [string]::IsNullOrWhiteSpace(($trackedDirty -join "`n"))
if ((-not $isTrackedClean) -and (-not $AllowDirty)) {
  throw "检测到已跟踪文件存在未提交改动，拒绝生成脱离精确提交的发行包。请先提交改动，或仅在本地调试时显式传入 -AllowDirty。"
}

$commitSha = (& git rev-parse HEAD).Trim()
$branchName = (& git rev-parse --abbrev-ref HEAD).Trim()
$rustcVersion = (& rustc --version).Trim()
$cargoVersion = (& cargo --version).Trim()
$nodeVersion = (& node --version).Trim()
$pnpmVersion = (& pnpm.cmd --version).Trim()
$buildUtc = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')

$conf = Get-Content (Join-Path $repo 'apps/desktop/src-tauri/tauri.conf.json') -Raw | ConvertFrom-Json
$version = $conf.version
$name = "SlothSpace-$version-portable-x64"
$installerName = "SlothSpace_${version}_x64-setup.exe"
$releaseRoot = Join-Path $repo 'output/release'
$stage = Join-Path $releaseRoot $name
$zipPath = Join-Path $releaseRoot "$name.zip"
$installerOut = Join-Path $releaseRoot $installerName
$manifestOut = Join-Path $releaseRoot 'BUILD_MANIFEST.txt'

$variantLabel = if ($ReadOnly) { 'Preview, Read-Only' } else { 'Preview, Safe Cleanup Basket' }
$featuresLabel = if ($ReadOnly) {
  '--no-default-features (read-only analysis only; cleanup-basket and experimental-* disabled)'
} else {
  'default = ["cleanup-basket"] (Recycle Bin Cleanup Basket enabled; experimental-* disabled)'
}
$mcpZipName = "SlothSpace-$version-mcp-x64.zip"
$mcpStage = Join-Path $releaseRoot "SlothSpace-$version-mcp-x64"
$mcpZipPath = Join-Path $releaseRoot $mcpZipName

if (-not $SkipBuild) {
  if ($ReadOnly) {
    & pnpm.cmd --filter '@slothspace/desktop' exec tauri build --no-default-features --bundles nsis --config src-tauri/tauri.preview-installer.conf.json
  } else {
    & pnpm.cmd --filter '@slothspace/desktop' exec tauri build --bundles nsis --config src-tauri/tauri.preview-installer.conf.json
  }
  if ($LASTEXITCODE -ne 0) { throw "tauri build 失败，退出码 $LASTEXITCODE" }

  & cargo build --release -p slothspace-mcp
  if ($LASTEXITCODE -ne 0) { throw "slothspace-mcp release build 失败，退出码 $LASTEXITCODE" }
}

$exe = Join-Path $repo 'target/release/SlothSpace.exe'
$mcpExe = Join-Path $repo 'target/release/slothspace-mcp.exe'
$builtInstaller = Join-Path $repo "target/release/bundle/nsis/$installerName"
if (-not (Test-Path $exe)) { throw "未找到 $exe" }
if (-not (Test-Path $mcpExe)) { throw "未找到 $mcpExe" }
if (-not (Test-Path $builtInstaller)) { throw "未找到 $builtInstaller" }

if (Test-Path $stage) { Remove-Item $stage -Recurse -Force }
if (Test-Path $mcpStage) { Remove-Item $mcpStage -Recurse -Force }
if (Test-Path $zipPath) { Remove-Item $zipPath -Force }
if (Test-Path $mcpZipPath) { Remove-Item $mcpZipPath -Force }
if (Test-Path $installerOut) { Remove-Item $installerOut -Force }
if (Test-Path $manifestOut) { Remove-Item $manifestOut -Force }
New-Item -ItemType Directory -Path $stage -Force | Out-Null
New-Item -ItemType Directory -Path $mcpStage -Force | Out-Null

$stagedExe = Join-Path $stage 'SlothSpace.exe'
Copy-Item $exe $stagedExe
Copy-Item (Join-Path $repo 'LICENSE') (Join-Path $stage 'LICENSE')
Copy-Item (Join-Path $repo 'docs/release/README-PREVIEW.txt') (Join-Path $stage 'README-PREVIEW.txt')
Copy-Item (Join-Path $repo 'docs/release/THIRD_PARTY_NOTICES.txt') (Join-Path $stage 'THIRD_PARTY_NOTICES.txt')

$stagedMcpExe = Join-Path $mcpStage 'slothspace-mcp.exe'
Copy-Item $mcpExe $stagedMcpExe
Copy-Item (Join-Path $repo 'LICENSE') (Join-Path $mcpStage 'LICENSE')
Copy-Item (Join-Path $repo 'apps/mcp-server/README.md') (Join-Path $mcpStage 'README.md')
Copy-Item (Join-Path $repo 'docs/release/THIRD_PARTY_NOTICES.txt') (Join-Path $mcpStage 'THIRD_PARTY_NOTICES.txt')

$exeHash = (Get-FileHash -Algorithm SHA256 -Path $stagedExe).Hash.ToLowerInvariant()
$exeBytes = (Get-Item $stagedExe).Length
$mcpExeHash = (Get-FileHash -Algorithm SHA256 -Path $stagedMcpExe).Hash.ToLowerInvariant()
$mcpExeBytes = (Get-Item $stagedMcpExe).Length

$stageManifestLines = @(
  "SlothSpace Release Build Provenance Manifest"
  "============================================"
  "Product-Version: $version ($variantLabel)"
  "Source-Commit: $commitSha"
  "Source-Branch: $branchName"
  "Tracked-Tree-Clean: $($isTrackedClean.ToString().ToLowerInvariant())"
  "Build-Timestamp-UTC: $buildUtc"
  "Target-Platform: x86_64-pc-windows-msvc"
  "Cargo-Features: $featuresLabel"
  "Authenticode-Signing: unsigned (verify SHA-256 via SHA256SUMS.txt)"
  "Rustc: $rustcVersion"
  "Cargo: $cargoVersion"
  "Node: $nodeVersion"
  "Pnpm: $pnpmVersion"
  ""
  "Executable Checksums:"
  "  $exeHash  SlothSpace.exe ($exeBytes bytes)"
  "  $mcpExeHash  slothspace-mcp.exe ($mcpExeBytes bytes) [Local Safe stdio MCP, Zero-Write]"
)
$stageManifestLines | Set-Content -Path (Join-Path $stage 'BUILD_MANIFEST.txt') -Encoding ascii
$stageManifestLines | Set-Content -Path (Join-Path $mcpStage 'BUILD_MANIFEST.txt') -Encoding ascii

Copy-Item $builtInstaller $installerOut
Compress-Archive -Path (Join-Path $stage '*') -DestinationPath $zipPath -CompressionLevel Optimal
Compress-Archive -Path (Join-Path $mcpStage '*') -DestinationPath $mcpZipPath -CompressionLevel Optimal

$zipHash = (Get-FileHash -Algorithm SHA256 -Path $zipPath).Hash.ToLowerInvariant()
$zipBytes = (Get-Item $zipPath).Length
$mcpZipHash = (Get-FileHash -Algorithm SHA256 -Path $mcpZipPath).Hash.ToLowerInvariant()
$mcpZipBytes = (Get-Item $mcpZipPath).Length
$instHash = (Get-FileHash -Algorithm SHA256 -Path $installerOut).Hash.ToLowerInvariant()
$instBytes = (Get-Item $installerOut).Length

$sumLines = @(
  "$exeHash  SlothSpace.exe"
  "$mcpExeHash  slothspace-mcp.exe"
  "$zipHash  $(Split-Path -Leaf $zipPath)"
  "$mcpZipHash  $(Split-Path -Leaf $mcpZipPath)"
  "$instHash  $(Split-Path -Leaf $installerOut)"
)
$sumPath = Join-Path $releaseRoot 'SHA256SUMS.txt'
$sumLines | Set-Content -Path $sumPath -Encoding ascii

$fullManifestLines = $stageManifestLines + @(
  ""
  "Release Distribution Artifacts:"
  "  $zipHash  $(Split-Path -Leaf $zipPath) ($zipBytes bytes) [Primary Verified Portable Preview]"
  "  $mcpZipHash  $(Split-Path -Leaf $mcpZipPath) ($mcpZipBytes bytes) [Optional Local Safe stdio MCP Server]"
  "  $instHash  $(Split-Path -Leaf $installerOut) ($instBytes bytes) [Current-User NSIS, Pending Isolated-VM Install/Uninstall Check]"
)
$fullManifestLines | Set-Content -Path $manifestOut -Encoding ascii

Write-Host "源码提交: $commitSha (clean=$isTrackedClean)"
Write-Host "便携包:   $zipPath"
Write-Host "安装包:   $installerOut"
Write-Host "溯源清单: $manifestOut"
Write-Host "哈希清单: $sumPath"
$sumLines | ForEach-Object { Write-Host $_ }
