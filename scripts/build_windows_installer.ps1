<#
.SYNOPSIS
  Reproducible Windows installer preflight, legal compliance audit, Tauri NSIS/MSI
  packaging, and SHA-256 checksum manifest generator for Universal Console Hub.

.DESCRIPTION
  Validates before AND after bundling that:
    1. Version numbers are synchronized across package.json, src-tauri/Cargo.toml,
       and src-tauri/tauri.conf.json.
    2. Tauri capabilities (src-tauri/capabilities/*.json) remain strictly least-privilege.
    3. ZERO proprietary console firmware (systems/17559/*), BIOS, NAND, keys, ROMs,
       ISOs, XEX/GPD/BIN dumps, or copyrighted emulator binaries exist in dist/,
       src-tauri/ bundle inputs, tauri.conf.json resources/externalBin, or the
       installer bundle staging/output directory.
    4. Required Windows packaging tools (Node, npm.cmd, Rust/Cargo, tauri-cli,
       NSIS makensis.exe, WiX, WebView2, signtool.exe) are checked and reported
       honestly.
    5. Distribution artifacts are hashed into SHA256SUMS.txt + distribution-manifest.json.

  Acquires the shared `.uch_build.lock` mutex during build operations so it never
  collides with scripts/uch_build.ps1 or concurrent Cargo builds.

.PARAMETER BundleTarget
  Tauri Windows bundle target: "nsis" (default), "msi", or "all".

.PARAMETER DryRun
  Runs all preflight checks, toolchain detection, legal asset audits, and prints
  exact build commands without modifying dist/ or running tauri build.

.PARAMETER VerifyOnly
  Runs all preflight checks, legal asset audits, and verifies SHA-256 checksums
  of already-built distribution artifacts without invoking npm or tauri build.

.PARAMETER SkipXenia
  Skips optional inspection of the excluded local developer `emulators/` directory.
  (Note: Xenia and all third-party emulators are NEVER bundled into the installer.)

.PARAMETER OutputDir
  Optional directory where SHA256SUMS.txt and distribution-manifest.json will be
  written (defaults to `src-tauri\target\release\bundle`).

.PARAMETER LockTimeoutSec
  Maximum seconds to wait for `.uch_build.lock` (default: 600).

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File scripts/build_windows_installer.ps1 -DryRun
  powershell -ExecutionPolicy Bypass -File scripts/build_windows_installer.ps1 -VerifyOnly -SkipXenia
  powershell -ExecutionPolicy Bypass -File scripts/build_windows_installer.ps1 -BundleTarget nsis -SkipXenia
#>
[CmdletBinding()]
param(
    [ValidateSet("nsis", "msi", "all")]
    [string]$BundleTarget = "nsis",

    [switch]$DryRun,
    [switch]$VerifyOnly,
    [switch]$SkipXenia,

    [string]$OutputDir = "",
    [int]$LockTimeoutSec = 600
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
$SrcTauriDir = Join-Path $RepoRoot "src-tauri"
$DistDir = Join-Path $RepoRoot "dist"
$ReleaseDir = Join-Path $SrcTauriDir "target\release"
$BundleDir = Join-Path $ReleaseDir "bundle"
$LockFile = Join-Path $RepoRoot ".uch_build.lock"

if ([string]::IsNullOrWhiteSpace($OutputDir)) {
    $OutputDir = $BundleDir
}

# Forbidden extensions & path patterns inside installer inputs/staging/output.
$ForbiddenExtensions = @(
    ".iso", ".xiso", ".xex", ".gpd", ".bin", ".pup",
    ".rom", ".wad", ".wbfs", ".rvz", ".pkg", ".sfo",
    ".self", ".qcow2", ".xcp", ".xzp", ".xur", ".key", ".nand"
)

$ForbiddenEmulatorFileNames = @(
    "xenia_canary.exe", "xenia_edge.exe", "xenia.exe",
    "rpcs3.exe", "pcsx2.exe", "pcsx2-qt.exe",
    "dolphin.exe", "xemu.exe", "shadps4.exe"
)

$ForbiddenCapabilityPatterns = @(
    "shell:allow-execute",
    "shell:allow-spawn",
    "shell:allow-open",
    "shell:default",
    "fs:allow-read-all",
    "fs:allow-write-all",
    "fs:scope-**",
    "http:default"
)

function Get-JsonProp {
    param([object]$Obj, [string]$Name, [object]$Default = $null)
    if ($null -eq $Obj) { return $Default }
    $prop = $Obj.PSObject.Properties[$Name]
    if ($null -eq $prop -or $null -eq $prop.Value) { return $Default }
    return $prop.Value
}

function Write-Section {
    param([string]$Title)
    Write-Host ""
    Write-Host ("=== {0} ===" -f $Title) -ForegroundColor Cyan
}

function Write-Check {
    param(
        [ValidateSet("PASS", "WARN", "FAIL", "INFO")]
        [string]$Status,
        [string]$Label,
        [string]$Detail = ""
    )
    $color = switch ($Status) {
        "PASS" { "Green" }
        "WARN" { "Yellow" }
        "FAIL" { "Red" }
        default { "Gray" }
    }
    if ([string]::IsNullOrWhiteSpace($Detail)) {
        Write-Host ("[{0}] {1}" -f $Status, $Label) -ForegroundColor $color
    } else {
        Write-Host ("[{0}] {1}: {2}" -f $Status, $Label, $Detail) -ForegroundColor $color
    }
}

function Acquire-BuildLock {
    param([string]$Path, [int]$TimeoutSec)
    $deadline = (Get-Date).AddSeconds($TimeoutSec)
    while ($true) {
        try {
            $fs = [System.IO.File]::Open(
                $Path,
                [System.IO.FileMode]::CreateNew,
                [System.IO.FileAccess]::Write,
                [System.IO.FileShare]::None
            )
            $meta = "pid=$PID target=windows-installer bundle=$BundleTarget started=$(Get-Date -Format o)"
            $bytes = [System.Text.Encoding]::UTF8.GetBytes($meta)
            $fs.Write($bytes, 0, $bytes.Length)
            $fs.Flush()
            return $fs
        } catch [System.IO.IOException] {
            if ((Get-Date) -gt $deadline) {
                $holder = if (Test-Path $Path) { Get-Content $Path -Raw -ErrorAction SilentlyContinue } else { "unknown" }
                throw "Timed out waiting ${TimeoutSec}s for build lock '$Path' (holder: $holder)"
            }
            try {
                $raw = Get-Content $Path -Raw -ErrorAction SilentlyContinue
                if ($raw -match "pid=(\d+)") {
                    $ownerPid = [int]$Matches[1]
                    if (-not (Get-Process -Id $ownerPid -ErrorAction SilentlyContinue)) {
                        Remove-Item -Force $Path -ErrorAction SilentlyContinue
                        continue
                    }
                }
            } catch {}
            Start-Sleep -Seconds 2
        }
    }
}

function Resolve-ToolCommand {
    param([string[]]$Candidates)
    foreach ($name in $Candidates) {
        $cmd = Get-Command $name -ErrorAction SilentlyContinue
        if ($cmd) { return $cmd.Source }
    }
    return $null
}

function Find-NsisExecutable {
    $fromPath = Resolve-ToolCommand -Candidates @("makensis.exe", "makensis")
    if ($fromPath) { return $fromPath }
    $candidates = @(
        (Join-Path $env:LOCALAPPDATA "tauri\NSIS\makensis.exe"),
        (Join-Path $env:USERPROFILE ".tauri\NSIS\makensis.exe"),
        (Join-Path $SrcTauriDir "target\.tauri\NSIS\makensis.exe"),
        (Join-Path ${env:ProgramFiles(x86)} "NSIS\makensis.exe"),
        (Join-Path $env:ProgramFiles "NSIS\makensis.exe")
    )
    foreach ($c in $candidates) {
        if ($c -and (Test-Path $c)) { return $c }
    }
    return $null
}

function Find-WixExecutable {
    $fromPath = Resolve-ToolCommand -Candidates @("candle.exe", "wix.exe")
    if ($fromPath) { return $fromPath }
    $candidates = @(
        (Join-Path $env:LOCALAPPDATA "tauri\WixTools314\candle.exe"),
        (Join-Path $env:LOCALAPPDATA "tauri\WixTools\candle.exe"),
        (Join-Path $SrcTauriDir "target\.tauri\WixTools314\candle.exe"),
        (Join-Path ${env:ProgramFiles(x86)} "WiX Toolset v3.14\bin\candle.exe"),
        (Join-Path ${env:ProgramFiles(x86)} "WiX Toolset v3.11\bin\candle.exe")
    )
    foreach ($c in $candidates) {
        if ($c -and (Test-Path $c)) { return $c }
    }
    return $null
}

function Find-SigntoolExecutable {
    $fromPath = Resolve-ToolCommand -Candidates @("signtool.exe")
    if ($fromPath) { return $fromPath }
    $kitsRoot = Join-Path ${env:ProgramFiles(x86)} "Windows Kits\10\bin"
    if (Test-Path $kitsRoot) {
        $found = Get-ChildItem -Path $kitsRoot -Filter "signtool.exe" -Recurse -ErrorAction SilentlyContinue |
            Where-Object { $_.FullName -match "\\x64\\signtool\.exe$" } |
            Sort-Object FullName -Descending |
            Select-Object -First 1
        if ($found) { return $found.FullName }
    }
    return $null
}

function Get-WebView2Version {
    $keys = @(
        "HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}",
        "HKLM:\SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}",
        "HKCU:\Software\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"
    )
    foreach ($k in $keys) {
        $prop = Get-ItemProperty -Path $k -Name "pv" -ErrorAction SilentlyContinue
        if ($prop -and -not [string]::IsNullOrWhiteSpace($prop.pv)) {
            return $prop.pv
        }
    }
    return $null
}

function Scan-DirectoryForForbiddenAssets {
    param(
        [string]$RootPath,
        [string]$ScopeLabel,
        [string[]]$ExcludeDirNames = @()
    )

    $violations = New-Object System.Collections.Generic.List[string]
    if (-not (Test-Path $RootPath)) {
        return ,$violations
    }

    $normalizedRoot = (Resolve-Path $RootPath).Path
    $files = Get-ChildItem -Path $normalizedRoot -File -Recurse -ErrorAction SilentlyContinue
    foreach ($file in $files) {
        $rel = $file.FullName.Substring($normalizedRoot.Length).TrimStart('\', '/')
        $skip = $false
        foreach ($ex in $ExcludeDirNames) {
            if ($rel -match "(^|[\\/])$([regex]::Escape($ex))([\\/]|$)") {
                $skip = $true
                break
            }
        }
        if ($skip) { continue }

        $ext = $file.Extension.ToLowerInvariant()
        $nameLower = $file.Name.ToLowerInvariant()
        $relNorm = $rel.Replace('\', '/')

        if ($relNorm -match '(^|/)systems/\d+(/|$)') {
            $violations.Add("[$ScopeLabel] Proprietary Xbox system path detected: $relNorm")
            continue
        }
        if ($ForbiddenExtensions -contains $ext) {
            $violations.Add("[$ScopeLabel] Forbidden proprietary/media extension ($ext): $relNorm")
            continue
        }
        if ($ForbiddenEmulatorFileNames -contains $nameLower) {
            $violations.Add("[$ScopeLabel] Forbidden third-party emulator binary in bundle scope: $relNorm")
            continue
        }
    }
    return ,$violations
}

function Audit-LegalCompliance {
    param(
        [object]$TauriConf,
        [string]$StageLabel
    )

    $allViolations = New-Object System.Collections.Generic.List[string]

    # 1. Verify tauri.conf.json does not bundle resources or external emulator sidecars.
    if ($null -ne $TauriConf.bundle) {
        if ($TauriConf.bundle.PSObject.Properties.Name -contains "resources" -and $null -ne $TauriConf.bundle.resources) {
            $resCount = @($TauriConf.bundle.resources).Count
            if ($resCount -gt 0) {
                $resText = ($TauriConf.bundle.resources | ConvertTo-Json -Compress)
                if ($resText -match "17559|systems|emulator|xenia|rpcs3|\.iso|\.xex|\.gpd|\.bin|\.pup") {
                    $allViolations.Add("[tauri.conf.json] bundle.resources references forbidden content: $resText")
                }
            }
        }
        if ($TauriConf.bundle.PSObject.Properties.Name -contains "externalBin" -and $null -ne $TauriConf.bundle.externalBin) {
            $extBins = @($TauriConf.bundle.externalBin)
            if ($extBins.Count -gt 0) {
                $allViolations.Add("[tauri.conf.json] bundle.externalBin must NOT bundle third-party emulator binaries: $($extBins -join ', ')")
            }
        }
    }

    # 2. Scan dist/ (embedded into custom-protocol frontendDist).
    foreach ($v in (Scan-DirectoryForForbiddenAssets -RootPath $DistDir -ScopeLabel "dist")) {
        $allViolations.Add($v)
    }

    # 3. Scan src-tauri/ source & asset folders (excluding target/ and gen/).
    foreach ($v in (Scan-DirectoryForForbiddenAssets -RootPath $SrcTauriDir -ScopeLabel "src-tauri" -ExcludeDirNames @("target", "gen"))) {
        $allViolations.Add($v)
    }

    # 4. Scan installer bundle staging & output area (src-tauri/target/release/bundle/).
    foreach ($v in (Scan-DirectoryForForbiddenAssets -RootPath $BundleDir -ScopeLabel "bundle-staging")) {
        $allViolations.Add($v)
    }

    if ($allViolations.Count -gt 0) {
        Write-Check -Status "FAIL" -Label "Legal & Proprietary Asset Audit ($StageLabel)" -Detail "$($allViolations.Count) violation(s) found"
        foreach ($item in $allViolations) {
            Write-Host "  - $item" -ForegroundColor Red
        }
        throw "ABORTED: Forbidden proprietary firmware/ROM/BIOS/emulator files detected in installer scope."
    }

    Write-Check -Status "PASS" -Label "Legal & Proprietary Asset Audit ($StageLabel)" -Detail "0 proprietary firmware (systems/17559/*), ISO, XEX, GPD, BIN, or emulator binaries in dist/src-tauri/bundle"
}

function Audit-Capabilities {
    $capDir = Join-Path $SrcTauriDir "capabilities"
    if (-not (Test-Path $capDir)) {
        throw "Missing Tauri capabilities directory: $capDir"
    }
    $capFiles = @(Get-ChildItem -Path $capDir -Filter "*.json" -File)
    if ($capFiles.Count -eq 0) {
        throw "No capability JSON files found under $capDir"
    }

    $issues = New-Object System.Collections.Generic.List[string]
    $allPerms = New-Object System.Collections.Generic.List[string]

    foreach ($cf in $capFiles) {
        $json = Get-Content $cf.FullName -Raw | ConvertFrom-Json
        foreach ($perm in @($json.permissions)) {
            $permStr = if ($perm -is [string]) { $perm } else { ($perm | ConvertTo-Json -Compress) }
            $allPerms.Add("$($cf.Name):$permStr")
            foreach ($forbidden in $ForbiddenCapabilityPatterns) {
                if ($permStr -like "*$forbidden*") {
                    $issues.Add("$($cf.Name) grants forbidden broad permission '$permStr'")
                }
            }
        }
    }

    if ($issues.Count -gt 0) {
        Write-Check -Status "FAIL" -Label "Least-Privilege Capability Audit" -Detail ($issues -join "; ")
        throw "ABORTED: Tauri capability least-privilege check failed."
    }
    Write-Check -Status "PASS" -Label "Least-Privilege Capability Audit" -Detail "$($capFiles.Count) file(s), $($allPerms.Count) scoped permission(s), zero shell/wildcard-fs grants"
}

function Get-DistributionArtifacts {
    $artifacts = New-Object System.Collections.Generic.List[System.IO.FileInfo]

    $mainExe = Join-Path $ReleaseDir "universal-console-hub.exe"
    if (Test-Path $mainExe) {
        $artifacts.Add((Get-Item $mainExe))
    }

    foreach ($sub in @("nsis", "msi")) {
        $dir = Join-Path $BundleDir $sub
        if (Test-Path $dir) {
            $found = Get-ChildItem -Path $dir -File -ErrorAction SilentlyContinue |
                Where-Object { $_.Extension.ToLowerInvariant() -in @(".exe", ".msi", ".sig") } |
                Sort-Object Name
            foreach ($f in $found) {
                $artifacts.Add($f)
            }
        }
    }

    return ,$artifacts
}

function Write-ChecksumManifest {
    param(
        [System.IO.FileInfo[]]$Artifacts,
        [string]$Version,
        [string]$ProductName,
        [string]$Identifier,
        [string]$TargetDir
    )

    if (-not (Test-Path $TargetDir)) {
        New-Item -ItemType Directory -Path $TargetDir -Force | Out-Null
    }

    $sumsPath = Join-Path $TargetDir "SHA256SUMS.txt"
    $jsonPath = Join-Path $TargetDir "distribution-manifest.json"

    $sumLines = New-Object System.Collections.Generic.List[string]
    $manifestEntries = New-Object System.Collections.Generic.List[object]

    foreach ($file in $Artifacts) {
        $hash = (Get-FileHash -Path $file.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
        $relFromRelease = $file.FullName
        if ($file.FullName.StartsWith($ReleaseDir, [System.StringComparison]::OrdinalIgnoreCase)) {
            $relFromRelease = $file.FullName.Substring($ReleaseDir.Length).TrimStart('\', '/').Replace('\', '/')
        } else {
            $relFromRelease = $file.Name
        }

        $sigStatus = "NotChecked"
        if ($file.Extension.ToLowerInvariant() -in @(".exe", ".msi")) {
            try {
                $sig = Get-AuthenticodeSignature -FilePath $file.FullName -ErrorAction SilentlyContinue
                if ($sig) { $sigStatus = $sig.Status.ToString() }
            } catch {}
        }

        $sumLines.Add("$hash  $relFromRelease")
        $manifestEntries.Add([ordered]@{
            fileName             = $file.Name
            relativePath         = $relFromRelease
            sizeBytes            = $file.Length
            sha256               = $hash
            authenticodeStatus   = $sigStatus
            lastWriteTimeUtc     = $file.LastWriteTimeUtc.ToString("o")
        })
    }

    $utf8NoBom = New-Object System.Text.UTF8Encoding($false)
    [System.IO.File]::WriteAllLines($sumsPath, $sumLines, $utf8NoBom)

    $manifest = [ordered]@{
        schemaVersion           = 1
        generatedAtUtc          = (Get-Date).ToUniversalTime().ToString("o")
        productName             = $ProductName
        version                 = $Version
        identifier              = $Identifier
        bundleTarget            = $BundleTarget
        proprietaryAssetsBundled = $false
        thirdPartyEmulatorsBundled = $false
        artifacts               = $manifestEntries
    }
    $manifestJson = $manifest | ConvertTo-Json -Depth 6
    [System.IO.File]::WriteAllText($jsonPath, $manifestJson, $utf8NoBom)

    Write-Check -Status "PASS" -Label "SHA-256 Checksum Manifest" -Detail $sumsPath
    Write-Check -Status "PASS" -Label "Distribution JSON Manifest" -Detail $jsonPath
}

function Verify-ExistingManifest {
    param([string]$TargetDir)
    $sumsPath = Join-Path $TargetDir "SHA256SUMS.txt"
    if (-not (Test-Path $sumsPath)) {
        Write-Check -Status "INFO" -Label "Existing SHA256SUMS.txt" -Detail "Not generated yet at $sumsPath"
        return
    }

    $lines = @(Get-Content -Path $sumsPath | Where-Object { -not [string]::IsNullOrWhiteSpace($_) })
    $verified = 0
    $mismatches = 0
    foreach ($line in $lines) {
        if ($line -match '^([0-9a-fA-F]{64})\s+\*?(.+)$') {
            $expected = $Matches[1].ToLowerInvariant()
            $rel = $Matches[2].Trim()
            $candidate = Join-Path $ReleaseDir ($rel.Replace('/', '\'))
            if (-not (Test-Path $candidate)) {
                $candidate = Join-Path $TargetDir ($rel.Replace('/', '\'))
            }
            if (-not (Test-Path $candidate)) {
                Write-Check -Status "WARN" -Label "Manifest Entry Missing" -Detail $rel
                $mismatches++
                continue
            }
            $actual = (Get-FileHash -Path $candidate -Algorithm SHA256).Hash.ToLowerInvariant()
            if ($actual -eq $expected) {
                $verified++
                Write-Check -Status "PASS" -Label "SHA-256 Verified" -Detail "$rel ($actual)"
            } else {
                $mismatches++
                Write-Check -Status "FAIL" -Label "SHA-256 Mismatch" -Detail "$rel expected=$expected actual=$actual"
            }
        }
    }
    if ($mismatches -gt 0) {
        throw "SHA-256 verification failed ($mismatches mismatch/missing entries)."
    }
    Write-Check -Status "PASS" -Label "Manifest Integrity" -Detail "$verified/$($lines.Count) artifact hash(es) matched"
}

# =============================================================================
# MAIN EXECUTION
# =============================================================================
$sw = [System.Diagnostics.Stopwatch]::StartNew()
$modeLabel = if ($VerifyOnly) { "VERIFY-ONLY" } elseif ($DryRun) { "DRY-RUN" } else { "BUILD" }

Write-Host "==================================================================" -ForegroundColor Cyan
Write-Host " Universal Console Hub - Windows Installer Preflight & Packager" -ForegroundColor Cyan
Write-Host (" Mode: {0} | Target: {1} | SkipXenia: {2}" -f $modeLabel, $BundleTarget, [bool]$SkipXenia) -ForegroundColor Cyan
Write-Host "==================================================================" -ForegroundColor Cyan

# --- 1. Metadata & Version Synchronization ---
Write-Section "1. Metadata, Version Sync & Installer Configuration"

$pkgJsonPath = Join-Path $RepoRoot "package.json"
$cargoTomlPath = Join-Path $SrcTauriDir "Cargo.toml"
$tauriConfPath = Join-Path $SrcTauriDir "tauri.conf.json"

$pkgJson = Get-Content $pkgJsonPath -Raw | ConvertFrom-Json
$tauriConf = Get-Content $tauriConfPath -Raw | ConvertFrom-Json
$cargoRaw = Get-Content $cargoTomlPath -Raw
$cargoVersion = if ($cargoRaw -match '(?m)^version\s*=\s*"([^"]+)"') { $Matches[1] } else { "" }

if ($pkgJson.version -ne $cargoVersion -or $pkgJson.version -ne $tauriConf.version) {
    Write-Check -Status "FAIL" -Label "Version Sync" -Detail "package.json=$($pkgJson.version), Cargo.toml=$cargoVersion, tauri.conf.json=$($tauriConf.version)"
    throw "Version mismatch across package.json, src-tauri/Cargo.toml, and src-tauri/tauri.conf.json."
}
Write-Check -Status "PASS" -Label "Version Sync" -Detail "v$($tauriConf.version) (package.json == Cargo.toml == tauri.conf.json)"
Write-Check -Status "PASS" -Label "Identity" -Detail "productName='$($tauriConf.productName)' | identifier='$($tauriConf.identifier)'"

if (-not $tauriConf.bundle.active) {
    throw "src-tauri/tauri.conf.json has bundle.active = false"
}
$winCfg = Get-JsonProp $tauriConf.bundle "windows"
$nsisCfg = Get-JsonProp $winCfg "nsis"
if ($null -eq $winCfg -or $null -eq $nsisCfg) {
    Write-Check -Status "WARN" -Label "Windows NSIS Config" -Detail "bundle.windows.nsis block not configured in tauri.conf.json"
} else {
    $langsProp = Get-JsonProp $nsisCfg "languages"
    $langs = if ($langsProp) { (@($langsProp) -join ", ") } else { "English (default)" }
    Write-Check -Status "PASS" -Label "Windows NSIS Config" -Detail "installMode=$(Get-JsonProp $nsisCfg 'installMode' 'currentUser'), compression=$(Get-JsonProp $nsisCfg 'compression' 'lzma'), languages=[$langs], allowDowngrades=$(Get-JsonProp $winCfg 'allowDowngrades' $true)"
}

# Validate all icon paths exist
$iconPaths = New-Object System.Collections.Generic.List[string]
foreach ($ic in @(Get-JsonProp $tauriConf.bundle "icon" @())) { $iconPaths.Add([string]$ic) }
if ($null -ne $nsisCfg) {
    $instIcon = Get-JsonProp $nsisCfg "installerIcon"
    $uninstIcon = Get-JsonProp $nsisCfg "uninstallerIcon"
    if ($instIcon) { $iconPaths.Add([string]$instIcon) }
    if ($uninstIcon) { $iconPaths.Add([string]$uninstIcon) }
}
$missingIcons = @()
foreach ($relIcon in ($iconPaths | Select-Object -Unique)) {
    $fullIcon = Join-Path $SrcTauriDir ($relIcon.Replace('/', '\'))
    if (-not (Test-Path $fullIcon)) { $missingIcons += $relIcon }
}
if ($missingIcons.Count -gt 0) {
    Write-Check -Status "FAIL" -Label "Bundle Icons" -Detail "Missing icon(s): $($missingIcons -join ', ')"
    throw "Missing required icon files referenced by tauri.conf.json."
}
Write-Check -Status "PASS" -Label "Bundle Icons" -Detail "$($iconPaths.Count) icon reference(s) verified on disk"

# --- 2. Security & Legal Compliance Preflight ---
Write-Section "2. Security & Legal Compliance Preflight"
Audit-Capabilities
Audit-LegalCompliance -TauriConf $tauriConf -StageLabel "Pre-Build"

if (-not $SkipXenia) {
    $localXenia = Join-Path $RepoRoot "emulators\XENIA_GUIDE_HUD\xenia_canary.exe"
    if (Test-Path $localXenia) {
        Write-Check -Status "INFO" -Label "Local Dev Xenia Binary" -Detail "Detected outside installer scope at emulators\XENIA_GUIDE_HUD\xenia_canary.exe (strictly EXCLUDED from Windows installer)"
    } else {
        Write-Check -Status "INFO" -Label "Local Dev Xenia Binary" -Detail "Not present under emulators\ (strictly excluded from installer; users configure their own emulator at runtime)"
    }
} else {
    Write-Check -Status "INFO" -Label "Local Dev Xenia Check" -Detail "Skipped (-SkipXenia)"
}

# --- 3. Windows Packaging Toolchain Inspection ---
Write-Section "3. Windows Packaging Toolchain Check (Honest Local Detection)"

$nodeCmd = Resolve-ToolCommand -Candidates @("node.exe", "node")
$npmCmd = Resolve-ToolCommand -Candidates @("npm.cmd", "npm")
$npxCmd = Resolve-ToolCommand -Candidates @("npx.cmd", "npx")
$cargoCmd = Resolve-ToolCommand -Candidates @("cargo.exe", "cargo")
$rustcCmd = Resolve-ToolCommand -Candidates @("rustc.exe", "rustc")
$localTauriCmd = Join-Path $RepoRoot "node_modules\.bin\tauri.cmd"
$hasLocalTauriCli = Test-Path $localTauriCmd
$cargoTauriExe = Resolve-ToolCommand -Candidates @("cargo-tauri.exe", "cargo-tauri")
$nsisExe = Find-NsisExecutable
$wixExe = Find-WixExecutable
$signtoolExe = Find-SigntoolExecutable
$webview2Ver = Get-WebView2Version

if ($nodeCmd) { Write-Check -Status "PASS" -Label "Node.js" -Detail (& $nodeCmd --version) } else { Write-Check -Status "FAIL" -Label "Node.js" -Detail "Not found in PATH" }
if ($npmCmd)  { Write-Check -Status "PASS" -Label "npm" -Detail ("$(& $npmCmd --version) ($npmCmd)") } else { Write-Check -Status "FAIL" -Label "npm.cmd" -Detail "Not found in PATH" }
if ($rustcCmd){ Write-Check -Status "PASS" -Label "rustc" -Detail (& $rustcCmd --version) } else { Write-Check -Status "FAIL" -Label "rustc" -Detail "Not found in PATH" }
if ($cargoCmd){ Write-Check -Status "PASS" -Label "cargo" -Detail (& $cargoCmd --version) } else { Write-Check -Status "FAIL" -Label "cargo" -Detail "Not found in PATH" }

if ($hasLocalTauriCli) {
    $tauriVer = (& $localTauriCmd --version 2>&1) -join " "
    Write-Check -Status "PASS" -Label "tauri-cli (@tauri-apps/cli)" -Detail "$tauriVer ($localTauriCmd)"
} elseif ($cargoTauriExe) {
    $tauriVer = (& $cargoTauriExe --version 2>&1) -join " "
    Write-Check -Status "PASS" -Label "tauri-cli (cargo-tauri)" -Detail "$tauriVer ($cargoTauriExe)"
} else {
    Write-Check -Status "FAIL" -Label "tauri-cli" -Detail "Neither node_modules\.bin\tauri.cmd nor cargo-tauri is installed (run 'npm.cmd ci')"
}

if ($nsisExe) {
    Write-Check -Status "PASS" -Label "NSIS (makensis.exe)" -Detail $nsisExe
} else {
    Write-Check -Status "WARN" -Label "NSIS (makensis.exe)" -Detail "Not pre-installed locally (Tauri CLI downloads portable NSIS into %LOCALAPPDATA%\tauri\NSIS on first online 'tauri build --bundles nsis')"
}

if ($wixExe) {
    Write-Check -Status "PASS" -Label "WiX Toolset" -Detail $wixExe
} else {
    Write-Check -Status "INFO" -Label "WiX Toolset" -Detail "Not pre-installed locally (only required for MSI; Tauri CLI downloads portable WiX on first online MSI build)"
}

if ($webview2Ver) {
    Write-Check -Status "PASS" -Label "Edge WebView2 Runtime" -Detail "v$webview2Ver"
} else {
    Write-Check -Status "WARN" -Label "Edge WebView2 Runtime" -Detail "Not detected in registry (required at runtime on Windows)"
}

if ($signtoolExe) {
    $thumbprint = [string](Get-JsonProp $winCfg "certificateThumbprint" "")
    $hasCert = (-not [string]::IsNullOrWhiteSpace($env:TAURI_WINDOWS_SIGNING_CERTIFICATE)) -or
        (-not [string]::IsNullOrWhiteSpace($thumbprint))
    $signNote = if ($hasCert) { "Certificate configured ($signtoolExe)" } else { "Available ($signtoolExe) - unsigned build (SmartScreen warning expected without EV/OV code-signing cert)" }
    Write-Check -Status "INFO" -Label "Windows Code Signing" -Detail $signNote
} else {
    Write-Check -Status "INFO" -Label "Windows Code Signing" -Detail "signtool.exe not found (unsigned local installer build)"
}

# --- 4. Mode Branching: VerifyOnly / DryRun / Build ---
if ($VerifyOnly) {
    Write-Section "4. Verify-Only Artifact & Checksum Inspection"
    $existingArtifacts = Get-DistributionArtifacts
    if ($existingArtifacts.Count -eq 0) {
        Write-Check -Status "WARN" -Label "Distribution Binaries" -Detail "No compiled release binary or NSIS/MSI installer found under $ReleaseDir"
    } else {
        foreach ($art in $existingArtifacts) {
            $sha = (Get-FileHash -Path $art.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
            Write-Check -Status "PASS" -Label "Artifact Present" -Detail ("{0} ({1:N0} bytes) SHA256={2}" -f $art.Name, $art.Length, $sha)
        }
    }
    Verify-ExistingManifest -TargetDir $OutputDir
    $sw.Stop()
    Write-Host ("`n[UCH-INSTALLER] VERIFY_ONLY_OK elapsed_s={0:N2}" -f $sw.Elapsed.TotalSeconds) -ForegroundColor Green
    exit 0
}

$tauriBundleArgs = if ($BundleTarget -eq "all") {
    @("build", "--bundles", "nsis,msi")
} else {
    @("build", "--bundles", $BundleTarget)
}

if ($DryRun) {
    Write-Section "4. Dry-Run Execution Plan (No Files Modified)"
    Write-Host "  Step 1: Acquire shared build mutex '$LockFile'"
    Write-Host "  Step 2: `"$npmCmd`" run build"
    Write-Host "  Step 3: Re-audit dist/ for ZERO proprietary firmware/ROMs/BIOS/emulators"
    if ($hasLocalTauriCli) {
        Write-Host "  Step 4: `"$localTauriCmd`" $($tauriBundleArgs -join ' ')"
    } else {
        Write-Host "  Step 4: `"$npxCmd`" tauri $($tauriBundleArgs -join ' ')"
    }
    Write-Host "  Step 5: Re-audit src-tauri\target\release\bundle\ for ZERO proprietary assets"
    Write-Host "  Step 6: Generate SHA256SUMS.txt + distribution-manifest.json in '$OutputDir'"
    $sw.Stop()
    Write-Host ("`n[UCH-INSTALLER] DRY_RUN_OK target={0} version={1} elapsed_s={2:N2}" -f $BundleTarget, $tauriConf.version, $sw.Elapsed.TotalSeconds) -ForegroundColor Green
    exit 0
}

# Require core toolchain before attempting actual build
if (-not $nodeCmd -or -not $npmCmd -or -not $cargoCmd -or (-not $hasLocalTauriCli -and -not $cargoTauriExe)) {
    throw "Missing required build tools (Node.js, npm.cmd, Cargo, and tauri-cli are required for Windows installer build)."
}

Write-Section "4. Executing Lock-Protected Windows Installer Build"
$lockHandle = $null
try {
    $lockHandle = Acquire-BuildLock -Path $LockFile -TimeoutSec $LockTimeoutSec
    Write-Check -Status "PASS" -Label "Build Mutex" -Detail "Acquired $LockFile"

    Push-Location $RepoRoot
    try {
        Write-Host "[UCH-INSTALLER] Running frontend typecheck + production Vite bundle..." -ForegroundColor Cyan
        & $npmCmd run build
        if ($LASTEXITCODE -ne 0) {
            throw "Frontend build ('npm.cmd run build') failed with exit code $LASTEXITCODE"
        }
        Write-Check -Status "PASS" -Label "Frontend Build" -Detail "dist/ generated cleanly"

        Audit-LegalCompliance -TauriConf $tauriConf -StageLabel "Post-Frontend"

        Write-Host ("[UCH-INSTALLER] Running Tauri bundler: tauri {0}" -f ($tauriBundleArgs -join " ")) -ForegroundColor Cyan
        if ($hasLocalTauriCli) {
            & $localTauriCmd @tauriBundleArgs
        } else {
            & $cargoTauriExe @tauriBundleArgs
        }
        if ($LASTEXITCODE -ne 0) {
            throw "Tauri Windows bundle build failed with exit code $LASTEXITCODE"
        }
        Write-Check -Status "PASS" -Label "Tauri Bundle Build" -Detail "Completed ($BundleTarget)"
    } finally {
        Pop-Location
    }

    Write-Section "5. Post-Build Legal Audit & SHA-256 Manifest"
    Audit-LegalCompliance -TauriConf $tauriConf -StageLabel "Post-Bundle"

    $artifacts = Get-DistributionArtifacts
    if ($artifacts.Count -eq 0) {
        throw "Build succeeded, but no distribution artifacts were found under $ReleaseDir"
    }
    foreach ($art in $artifacts) {
        Write-Check -Status "PASS" -Label "Distribution Binary" -Detail ("{0} ({1:N0} bytes)" -f $art.FullName, $art.Length)
    }

    Write-ChecksumManifest `
        -Artifacts $artifacts `
        -Version $tauriConf.version `
        -ProductName $tauriConf.productName `
        -Identifier $tauriConf.identifier `
        -TargetDir $OutputDir

    $sw.Stop()
    Write-Host ("`n[UCH-INSTALLER] SUCCESS target={0} version={1} artifacts={2} elapsed_s={3:N2}" -f $BundleTarget, $tauriConf.version, $artifacts.Count, $sw.Elapsed.TotalSeconds) -ForegroundColor Green
} finally {
    if ($lockHandle) {
        $lockHandle.Close()
        $lockHandle.Dispose()
    }
    if (Test-Path $LockFile) {
        Remove-Item -Force $LockFile -ErrorAction SilentlyContinue
    }
}
