[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [ValidateSet("Create", "Destroy")]
    [string]$Action,

    [Parameter(Mandatory = $true)]
    [ValidatePattern("^[A-Z]$")]
    [string]$DriveLetter,

    [Parameter(Mandatory = $true)]
    [string]$VhdPath,

    [Parameter(Mandatory = $true)]
    [string]$StatePath,

    [Parameter(Mandatory = $false)]
    [string]$WorkspaceRoot = $PSScriptRoot
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

if ([string]::IsNullOrWhiteSpace($WorkspaceRoot)) {
    throw "WorkspaceRoot is required when this safety harness is invoked from an in-memory script block."
}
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

function Invoke-DiskPartScript {
    param([Parameter(Mandatory = $true)][string[]]$Lines)

    $scriptPath = Join-Path $workspaceTarget ("slothspace-m3-vhd-diskpart-" + [guid]::NewGuid().ToString("N") + ".txt")
    try {
        [System.IO.File]::WriteAllLines($scriptPath, $Lines, [System.Text.UTF8Encoding]::new($false))
        $output = & diskpart /s $scriptPath 2>&1
        if ($LASTEXITCODE -ne 0) {
            throw "DiskPart failed: $($output -join [Environment]::NewLine)"
        }
        return $output
    }
    finally {
        if (Test-Path -LiteralPath $scriptPath) {
            Remove-Item -LiteralPath $scriptPath -Force
        }
    }
}

$vhdFullPath = Resolve-OwnedTargetPath -Candidate $VhdPath -RequiredPrefix "slothspace-m3-vhd-"
$stateFullPath = Resolve-OwnedTargetPath -Candidate $StatePath -RequiredPrefix "slothspace-m3-vhd-state-"
$drive = $DriveLetter.ToUpperInvariant()

if ($Action -eq "Create") {
    if (Test-Path -LiteralPath $vhdFullPath) {
        throw "The requested VHDX already exists; this harness never overwrites an existing file."
    }
    if (Test-Path -LiteralPath $stateFullPath) {
        throw "The requested state file already exists; this harness never reuses an existing fixture."
    }
    if (Test-Path -LiteralPath ("${drive}:\")) {
        throw "Drive letter ${drive}: is already in use."
    }

    $nonce = [guid]::NewGuid().ToString("N")
    $fixtureRoot = "${drive}:\slothspace-m3-vhd-$nonce"
    $marker = "slothspace-m3-vhd-owned:$nonce"
    $vhdCreated = $false
    $vhdAttached = $false

    try {
        Invoke-DiskPartScript -Lines @(
            "create vdisk file=`"$vhdFullPath`" maximum=256 type=expandable",
            "select vdisk file=`"$vhdFullPath`"",
            "attach vdisk",
            "create partition primary",
            "format fs=exfat quick label=SlothM3",
            "assign letter=$drive"
        ) | Out-Null
        $vhdCreated = $true
        $vhdAttached = $true

        $volume = Get-Volume -DriveLetter $drive -ErrorAction Stop
        if ($volume.FileSystem -ne "exFAT") {
            throw "Disposable volume was not formatted as exFAT."
        }

        New-Item -ItemType Directory -Path $fixtureRoot -ErrorAction Stop | Out-Null
        # Rust reads the ownership marker byte-for-byte. Windows PowerShell's
        # `-Encoding utf8` adds a BOM, so write canonical UTF-8 explicitly.
        [System.IO.File]::WriteAllText(
            (Join-Path $fixtureRoot ".slothspace-test-owned"),
            $marker,
            [System.Text.UTF8Encoding]::new($false)
        )

        [ordered]@{
            schema = 1
            nonce = $nonce
            vhdPath = $vhdFullPath
            driveLetter = $drive
            fixtureRoot = $fixtureRoot
            marker = $marker
            createdUtc = [DateTime]::UtcNow.ToString("o")
        } | ConvertTo-Json | Set-Content -LiteralPath $stateFullPath -NoNewline -Encoding utf8

        Get-Content -Raw -LiteralPath $stateFullPath
    }
    catch {
        $originalError = $_.Exception
        $failureLog = "$stateFullPath.failure.log"
        [ordered]@{
            action = $Action
            vhdPath = $vhdFullPath
            driveLetter = $drive
            message = $originalError.Message
            timestampUtc = [DateTime]::UtcNow.ToString("o")
        } | ConvertTo-Json | Set-Content -LiteralPath $failureLog -NoNewline -Encoding utf8
        $attachedAfterFailure = $false
        if (Test-Path -LiteralPath $vhdFullPath) {
            $attachedAfterFailure = (Get-DiskImage -ImagePath $vhdFullPath -ErrorAction SilentlyContinue).Attached -eq $true
        }
        if ($vhdAttached -or $attachedAfterFailure) {
            Invoke-DiskPartScript -Lines @(
                "select vdisk file=`"$vhdFullPath`"",
                "detach vdisk"
            ) | Out-Null
        }
        if (($vhdCreated -or (Test-Path -LiteralPath $vhdFullPath)) -and (Test-Path -LiteralPath $vhdFullPath)) {
            Remove-Item -LiteralPath $vhdFullPath -Force
        }
        throw $originalError
    }
    exit 0
}

if (-not (Test-Path -LiteralPath $stateFullPath)) {
    throw "The fixture state file does not exist."
}
$state = Get-Content -Raw -LiteralPath $stateFullPath | ConvertFrom-Json
if ($state.schema -ne 1 -or $state.vhdPath -ne $vhdFullPath -or $state.driveLetter -ne $drive) {
    throw "Fixture state does not match the requested disposable VHDX."
}
if (-not $state.fixtureRoot.EndsWith(("slothspace-m3-vhd-" + $state.nonce), [System.StringComparison]::OrdinalIgnoreCase)) {
    throw "Fixture root ownership name is invalid."
}
if (Test-Path -LiteralPath $state.fixtureRoot) {
    $actualMarker = Get-Content -Raw -LiteralPath (Join-Path $state.fixtureRoot ".slothspace-test-owned")
    if ($actualMarker -ne $state.marker) {
        throw "Fixture ownership marker does not match; refusing teardown."
    }
}

Invoke-DiskPartScript -Lines @(
    "select vdisk file=`"$vhdFullPath`"",
    "detach vdisk"
) | Out-Null

if (-not (Test-Path -LiteralPath $vhdFullPath)) {
    throw "Disposable VHDX disappeared before verified teardown."
}
Remove-Item -LiteralPath $vhdFullPath -Force
Remove-Item -LiteralPath $stateFullPath -Force
Write-Output "Destroyed disposable SlothSpace M3 VHDX."
