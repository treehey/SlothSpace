[CmdletBinding()]
param(
    [Parameter(Mandatory = $false)]
    [string]$WorkspaceRoot = (Join-Path $PSScriptRoot "..")
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

$workspaceRoot = (Resolve-Path $WorkspaceRoot).Path.TrimEnd("\")
$workspaceTarget = (Join-Path $workspaceRoot "target").TrimEnd("\") + "\"

function Resolve-OwnedTargetPath {
    param(
        [Parameter(Mandatory = $true)]
        [string]$Candidate,
        [Parameter(Mandatory = $true)]
        [string]$RequiredPrefix
    )

    $fullPath = [System.IO.Path]::GetFullPath($Candidate)
    if (-not $fullPath.StartsWith($workspaceTarget, [System.StringComparison]::OrdinalIgnoreCase)) {
        throw "Refusing a path outside the repository target directory."
    }
    if (-not ([System.IO.Path]::GetFileName($fullPath).StartsWith($RequiredPrefix, [System.StringComparison]::OrdinalIgnoreCase))) {
        throw "Refusing a path without the required SlothSpace ownership prefix."
    }
    return $fullPath
}

$cargoCmd = Get-Command cargo.exe -ErrorAction SilentlyContinue
$cargoCandidates = @()
if ($cargoCmd -and $cargoCmd.Source) {
    $cargoCandidates += $cargoCmd.Source
}
if ($env:CARGO_HOME) {
    $cargoCandidates += (Join-Path $env:CARGO_HOME 'bin\cargo.exe')
}
if ($env:USERPROFILE) {
    $cargoCandidates += (Join-Path $env:USERPROFILE '.cargo\bin\cargo.exe')
    $cargoCandidates += (Join-Path $env:USERPROFILE '.rustup\toolchains\stable-x86_64-pc-windows-msvc\bin\cargo.exe')
}
$cargo = $cargoCandidates | Where-Object { $_ -and (Test-Path -LiteralPath $_) } | Select-Object -First 1
if (-not $cargo) {
    throw "Cargo was not found in PATH or standard Windows toolchain locations."
}

$token = [guid]::NewGuid().ToString("N")
$aclRoot = Resolve-OwnedTargetPath -Candidate (Join-Path $workspaceTarget "slothspace-m3-acl-$token") -RequiredPrefix "slothspace-m3-acl-"
$marker = "slothspace-m3-acl-owned:$token"
$aclTarget = Join-Path $aclRoot "slothspace-m3-acl-denied-target.txt"
$readyPath = Join-Path $aclRoot ".slothspace-m3-acl-ready-$token"
$armedPath = Join-Path $aclRoot ".slothspace-m3-acl-armed-$token"
$currentUser = [System.Security.Principal.WindowsIdentity]::GetCurrent().Name
$process = $null
$stdoutTask = $null
$stderrTask = $null
$fixtureCreated = $false
$denyApplied = $false

try {
    New-Item -ItemType Directory -Path $aclRoot -ErrorAction Stop | Out-Null
    [System.IO.File]::WriteAllText(
        (Join-Path $aclRoot ".slothspace-test-owned"),
        $marker,
        [System.Text.UTF8Encoding]::new($false)
    )
    $fixtureCreated = $true
    [System.IO.File]::WriteAllText(
        $aclTarget,
        "SlothSpace M3 ACL-denied disposable fixture",
        [System.Text.UTF8Encoding]::new($false)
    )

    $startInfo = [System.Diagnostics.ProcessStartInfo]::new()
    $startInfo.FileName = $cargo
    $startInfo.Arguments = "test -p windows-integration recycle::tests::reviewed_process_owned_acl_denied_target_fails_closed_before_the_shell_call -- --ignored --nocapture"
    $startInfo.WorkingDirectory = $workspaceRoot
    $startInfo.UseShellExecute = $false
    $startInfo.CreateNoWindow = $true
    $startInfo.RedirectStandardOutput = $true
    $startInfo.RedirectStandardError = $true
    $startInfo.EnvironmentVariables["SLOTHSPACE_M3_ACL_ROOT"] = $aclRoot
    $startInfo.EnvironmentVariables["SLOTHSPACE_M3_ACL_MARKER"] = $marker
    $startInfo.EnvironmentVariables["SLOTHSPACE_M3_ACL_TOKEN"] = $token
    $process = [System.Diagnostics.Process]::new()
    $process.StartInfo = $startInfo
    if (-not $process.Start()) {
        throw "Failed to start the ACL integration test process."
    }
    $stdoutTask = $process.StandardOutput.ReadToEndAsync()
    $stderrTask = $process.StandardError.ReadToEndAsync()

    $deadline = [DateTime]::UtcNow.AddSeconds(10)
    while (-not (Test-Path -LiteralPath $readyPath)) {
        if ($process.HasExited) {
            throw "The ACL integration test exited before requesting coordination."
        }
        if ([DateTime]::UtcNow -ge $deadline) {
            throw "The ACL integration test did not request coordination in time."
        }
        Start-Sleep -Milliseconds 25
    }
    if ([System.IO.File]::ReadAllText($readyPath, [System.Text.UTF8Encoding]::new($false)) -ne $token) {
        throw "The ACL integration ready marker did not match this run."
    }

    $denyOutput = & icacls $aclTarget /deny "${currentUser}:(D)" 2>&1
    if ($LASTEXITCODE -ne 0) {
        throw "Failed to apply the disposable DELETE-denied ACL: $($denyOutput -join [Environment]::NewLine)"
    }
    $denyApplied = $true
    [System.IO.File]::WriteAllText($armedPath, $token, [System.Text.UTF8Encoding]::new($false))

    if (-not $process.WaitForExit(10000)) {
        throw "The ACL integration test did not finish in time."
    }
    $stdout = $stdoutTask.GetAwaiter().GetResult()
    $stderr = $stderrTask.GetAwaiter().GetResult()
    if ($process.ExitCode -ne 0) {
        throw "The ACL integration test failed with exit code $($process.ExitCode).`n$stdout`n$stderr"
    }
    [ordered]@{ exitCode = $process.ExitCode; stdout = $stdout; stderr = $stderr } | ConvertTo-Json
}
finally {
    if ($process -and -not $process.HasExited) {
        $process.Kill()
        $process.WaitForExit()
    }
    if ($denyApplied -and (Test-Path -LiteralPath $aclTarget)) {
        $removeOutput = & icacls $aclTarget /remove:d $currentUser 2>&1
        if ($LASTEXITCODE -ne 0) {
            throw "Failed to remove the disposable DELETE-denied ACL: $($removeOutput -join [Environment]::NewLine)"
        }
    }
    foreach ($path in @($readyPath, $armedPath)) {
        if (Test-Path -LiteralPath $path) {
            Remove-Item -LiteralPath $path -Force
        }
    }
    if ($fixtureCreated) {
        $markerPath = Join-Path $aclRoot ".slothspace-test-owned"
        if ([System.IO.File]::ReadAllText($markerPath, [System.Text.UTF8Encoding]::new($false)) -ne $marker) {
            throw "ACL fixture marker does not match; refusing teardown."
        }
        Remove-Item -LiteralPath $aclRoot -Recurse -Force
    }
}
