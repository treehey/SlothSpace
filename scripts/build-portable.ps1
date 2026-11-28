<#
.SYNOPSIS
  生成绑定精确源码提交的 SlothSpace 0.1.0 Preview 免安装 ZIP、NSIS 安装包、BUILD_MANIFEST.txt 与 SHA256SUMS.txt（默认只读构建）。

.DESCRIPTION
  1. 默认校验已跟踪工作树必须干净（无未提交修改，防止产物与源码提交脱节；本地调试可传 -AllowDirty）。
  2. 以默认 Cargo features（`default = []`，不含 cleanup-basket 与任何 experimental-*）执行 Tauri NSIS 构建，
     生成 target/release/SlothSpace.exe 与 target/release/bundle/nsis/SlothSpace_<version>_x64-setup.exe。
  3. 将 SlothSpace.exe、LICENSE、README-PREVIEW.txt、THIRD_PARTY_NOTICES.txt 与记录精确源码提交及工具链版本的
     BUILD_MANIFEST.txt 复制到 output/release/SlothSpace-<version>-portable-x64 并压缩为免安装 ZIP。
  4. 将 NSIS 安装包复制到 output/release/，并为 exe、免安装 ZIP 与安装包写入完整 BUILD_MANIFEST.txt 与 SHA256SUMS.txt。

  脚本只在仓库 output/release/ 下写入；不会推送、上传或发布任何内容。
  传入 -SkipBuild 可复用已有的 target/release 产物（仅用于重新整理打包目录）。
#>
[CmdletBinding()]
param(
  [switch]$SkipBuild,
  [switch]$AllowDirty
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

if (-not $SkipBuild) {
  & pnpm.cmd --filter '@slothspace/desktop' exec tauri build --bundles nsis --config src-tauri/tauri.preview-installer.conf.json
  if ($LASTEXITCODE -ne 0) { throw "tauri build 失败，退出码 $LASTEXITCODE" }
}

$exe = Join-Path $repo 'target/release/SlothSpace.exe'
$builtInstaller = Join-Path $repo "target/release/bundle/nsis/$installerName"
if (-not (Test-Path $exe)) { throw "未找到 $exe" }
if (-not (Test-Path $builtInstaller)) { throw "未找到 $builtInstaller" }

if (Test-Path $stage) { Remove-Item $stage -Recurse -Force }
if (Test-Path $zipPath) { Remove-Item $zipPath -Force }
if (Test-Path $installerOut) { Remove-Item $installerOut -Force }
if (Test-Path $manifestOut) { Remove-Item $manifestOut -Force }
New-Item -ItemType Directory -Path $stage -Force | Out-Null

$stagedExe = Join-Path $stage 'SlothSpace.exe'
Copy-Item $exe $stagedExe
Copy-Item (Join-Path $repo 'LICENSE') (Join-Path $stage 'LICENSE')
Copy-Item (Join-Path $repo 'docs/release/README-PREVIEW.txt') (Join-Path $stage 'README-PREVIEW.txt')
Copy-Item (Join-Path $repo 'docs/release/THIRD_PARTY_NOTICES.txt') (Join-Path $stage 'THIRD_PARTY_NOTICES.txt')

$exeHash = (Get-FileHash -Algorithm SHA256 -Path $stagedExe).Hash.ToLowerInvariant()
$exeBytes = (Get-Item $stagedExe).Length

$stageManifestLines = @(
  "SlothSpace Release Build Provenance Manifest"
  "============================================"
  "Product-Version: $version (Preview, Read-Only)"
  "Source-Commit: $commitSha"
  "Source-Branch: $branchName"
  "Tracked-Tree-Clean: $($isTrackedClean.ToString().ToLowerInvariant())"
  "Build-Timestamp-UTC: $buildUtc"
  "Target-Platform: x86_64-pc-windows-msvc"
  "Cargo-Features: default = [] (cleanup-basket and experimental-* disabled)"
  "Authenticode-Signing: unsigned (verify SHA-256 via SHA256SUMS.txt)"
  "Rustc: $rustcVersion"
  "Cargo: $cargoVersion"
  "Node: $nodeVersion"
  "Pnpm: $pnpmVersion"
  ""
  "Executable Checksum:"
  "  $exeHash  SlothSpace.exe ($exeBytes bytes)"
)
$stageManifestLines | Set-Content -Path (Join-Path $stage 'BUILD_MANIFEST.txt') -Encoding ascii

Copy-Item $builtInstaller $installerOut
Compress-Archive -Path (Join-Path $stage '*') -DestinationPath $zipPath -CompressionLevel Optimal

$zipHash = (Get-FileHash -Algorithm SHA256 -Path $zipPath).Hash.ToLowerInvariant()
$zipBytes = (Get-Item $zipPath).Length
$instHash = (Get-FileHash -Algorithm SHA256 -Path $installerOut).Hash.ToLowerInvariant()
$instBytes = (Get-Item $installerOut).Length

$sumLines = @(
  "$exeHash  SlothSpace.exe"
  "$zipHash  $(Split-Path -Leaf $zipPath)"
  "$instHash  $(Split-Path -Leaf $installerOut)"
)
$sumPath = Join-Path $releaseRoot 'SHA256SUMS.txt'
$sumLines | Set-Content -Path $sumPath -Encoding ascii

$fullManifestLines = $stageManifestLines + @(
  ""
  "Release Distribution Artifacts:"
  "  $zipHash  $(Split-Path -Leaf $zipPath) ($zipBytes bytes) [Primary Verified Portable Preview]"
  "  $instHash  $(Split-Path -Leaf $installerOut) ($instBytes bytes) [Current-User NSIS, Pending Isolated-VM Install/Uninstall Check]"
)
$fullManifestLines | Set-Content -Path $manifestOut -Encoding ascii

Write-Host "源码提交: $commitSha (clean=$isTrackedClean)"
Write-Host "便携包:   $zipPath"
Write-Host "安装包:   $installerOut"
Write-Host "溯源清单: $manifestOut"
Write-Host "哈希清单: $sumPath"
$sumLines | ForEach-Object { Write-Host $_ }
