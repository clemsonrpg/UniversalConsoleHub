<#
.SYNOPSIS
  Lock-protected, timed, unified build & deploy script for Universal Console Hub.
  Prevents concurrent CMake/Ninja/Cargo collisions across parallel subagents.

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File scripts/uch_build.ps1 -Target xenia -Config RelWithDebInfo
  powershell -ExecutionPolicy Bypass -File scripts/uch_build.ps1 -Target xenia -Config Release
  powershell -ExecutionPolicy Bypass -File scripts/uch_build.ps1 -Target rust -Config Release
  powershell -ExecutionPolicy Bypass -File scripts/uch_build.ps1 -Target frontend
  powershell -ExecutionPolicy Bypass -File scripts/uch_build.ps1 -Target xenia -Config RelWithDebInfo -DryRun
#>
param(
    [Parameter(Mandatory = $true)]
    [ValidateSet("xenia", "rust", "frontend", "rust-check")]
    [string]$Target,

    [ValidateSet("Release", "RelWithDebInfo", "Debug")]
    [string]$Config = "Release",

    [int]$LockTimeoutSec = 600,
    [switch]$Reconfigure,
    [switch]$SkipDeploy,
    [switch]$DeployDev,
    [switch]$DryRun
)

$ErrorActionPreference = "Stop"
$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
$LockFile = Join-Path $RepoRoot ".uch_build.lock"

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
            $meta = "pid=$PID target=$Target config=$Config started=$(Get-Date -Format o)"
            $bytes = [System.Text.Encoding]::UTF8.GetBytes($meta)
            $fs.Write($bytes, 0, $bytes.Length)
            $fs.Flush()
            return $fs
        } catch [System.IO.IOException] {
            if ((Get-Date) -gt $deadline) {
                $holder = if (Test-Path $Path) { Get-Content $Path -Raw -ErrorAction SilentlyContinue } else { "unknown" }
                throw "Timed out waiting ${TimeoutSec}s for build lock '$Path' (holder: $holder)"
            }
            # Clear stale lock if owning PID is no longer alive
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

function Resolve-VsBuildTools {
    $vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
    if (Test-Path $vswhere) {
        $found = & $vswhere -latest -products * -property installationPath
        if ($found -and (Test-Path $found)) { return $found }
    }
    foreach ($candidate in @(
        "C:\Program Files (x86)\Microsoft Visual Studio\18\BuildTools",
        "C:\Program Files\Microsoft Visual Studio\2022\Community",
        "C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools"
    )) {
        if (Test-Path $candidate) { return $candidate }
    }
    throw "Visual Studio BuildTools not found."
}

$sw = [System.Diagnostics.Stopwatch]::StartNew()
$lockHandle = $null
try {
    $lockHandle = Acquire-BuildLock -Path $LockFile -TimeoutSec $LockTimeoutSec
    Write-Host "[UCH-BUILD] Lock acquired ($LockFile) | target=$Target config=$Config dryRun=$DryRun"

    switch ($Target) {
        "xenia" {
            $vs = Resolve-VsBuildTools
            $vcvars = Join-Path $vs "VC\Auxiliary\Build\vcvars64.bat"
            $cmake = Join-Path $vs "Common7\IDE\CommonExtensions\Microsoft\CMake\CMake\bin\cmake.exe"
            $ninja = Join-Path $vs "Common7\IDE\CommonExtensions\Microsoft\CMake\Ninja"
            $buildDir = Join-Path $RepoRoot "emulators\xenia-guide-hud-src\build"
            $srcExe = Join-Path $buildDir "bin\Windows\$Config\xenia_canary.exe"
            $dstExe = Join-Path $RepoRoot "emulators\XENIA_GUIDE_HUD\xenia_canary.exe"

            if (-not (Test-Path $vcvars)) { throw "Missing vcvars64.bat at $vcvars" }
            if (-not (Test-Path $cmake))  { throw "Missing cmake.exe at $cmake" }
            if (-not (Test-Path $buildDir)) { throw "Missing Xenia build directory at $buildDir" }

            Write-Host "[UCH-BUILD] VS=$vs"
            if ($Reconfigure) {
                Write-Host "[UCH-BUILD] Command (reconfigure): cmake `"$buildDir`""
            }
            Write-Host "[UCH-BUILD] Command: cmake --build `"$buildDir`" --config $Config --target xenia-app"
            if ($DryRun) {
                $willDeploy = ((-not $SkipDeploy) -and (($Config -eq "Release") -or ($DeployDev -and $Config -eq "RelWithDebInfo")))
                $deployNote = if ($willDeploy) { $dstExe } else { "SKIPPED (output=$srcExe)" }
                Write-Host "[UCH-BUILD] DRY_RUN_OK target=xenia config=$Config reconfigure=$Reconfigure deploy=$deployNote"
                break
            }

            if ($Reconfigure) {
                cmd /c "`"$vcvars`" >nul && set PATH=$ninja;%PATH% && `"$cmake`" `"$buildDir`""
                if ($LASTEXITCODE -ne 0) { throw "Xenia CMake reconfigure failed with exit code $LASTEXITCODE" }
            }

            cmd /c "`"$vcvars`" >nul && set PATH=$ninja;%PATH% && `"$cmake`" --build `"$buildDir`" --config $Config --target xenia-app"
            if ($LASTEXITCODE -ne 0) { throw "Xenia CMake build failed with exit code $LASTEXITCODE" }

            $shouldDeployRelease = (-not $SkipDeploy) -and ($Config -eq "Release")
            $shouldDeployDev = (-not $SkipDeploy) -and $DeployDev -and ($Config -eq "RelWithDebInfo")
            if ($shouldDeployRelease -or $shouldDeployDev) {
                # Ensure no live xenia_canary.exe locks the destination binary
                $running = Get-Process -Name "xenia_canary" -ErrorAction SilentlyContinue
                if ($running) {
                    throw "Cannot deploy xenia_canary.exe while $($running.Count) xenia_canary process(es) are running."
                }
                Copy-Item -Force $srcExe $dstExe
                $sha = (Get-FileHash $dstExe -Algorithm SHA256).Hash
                if ($shouldDeployDev) {
                    Write-Host "[UCH-BUILD] DEPLOYED_DEV=$dstExe (RelWithDebInfo dev-fast; run -Config Release for distribution)"
                } else {
                    Write-Host "[UCH-BUILD] DEPLOYED=$dstExe"
                }
                Write-Host "[UCH-BUILD] DEPLOYED_SHA256=$sha"
            } elseif (Test-Path $srcExe) {
                $sha = (Get-FileHash $srcExe -Algorithm SHA256).Hash
                Write-Host "[UCH-BUILD] OUTPUT=$srcExe (deploy skipped; distribution Release binary untouched)"
                Write-Host "[UCH-BUILD] OUTPUT_SHA256=$sha"
            }
        }
        "rust" {
            if ($Config -eq "RelWithDebInfo") {
                throw "Config 'RelWithDebInfo' is only supported for -Target xenia (use Release or Debug for rust)."
            }
            $manifest = Join-Path $RepoRoot "src-tauri\Cargo.toml"
            $args = @("build", "--manifest-path", $manifest)
            if ($Config -eq "Release") {
                $args += @("--release", "--features", "custom-protocol")
            }
            Write-Host "[UCH-BUILD] Command: cargo $($args -join ' ')"
            if ($DryRun) {
                Write-Host "[UCH-BUILD] DRY_RUN_OK target=rust config=$Config"
                break
            }
            & cargo @args
            if ($LASTEXITCODE -ne 0) { throw "Cargo build failed with exit code $LASTEXITCODE" }
            $binSub = if ($Config -eq "Release") { "release" } else { "debug" }
            $exe = Join-Path $RepoRoot "src-tauri\target\$binSub\universal-console-hub.exe"
            if (Test-Path $exe) {
                Write-Host "[UCH-BUILD] RUST_BIN_SHA256=$((Get-FileHash $exe -Algorithm SHA256).Hash)"
            }
        }
        "rust-check" {
            $manifest = Join-Path $RepoRoot "src-tauri\Cargo.toml"
            Write-Host "[UCH-BUILD] Command: cargo clippy --manifest-path `"$manifest`" --all-targets -- -D warnings"
            if ($DryRun) {
                Write-Host "[UCH-BUILD] DRY_RUN_OK target=rust-check"
                break
            }
            & cargo clippy --manifest-path $manifest --all-targets -- -D warnings
            if ($LASTEXITCODE -ne 0) { throw "Cargo clippy failed with exit code $LASTEXITCODE" }
        }
        "frontend" {
            Write-Host "[UCH-BUILD] Command: npx tsc --noEmit && npm run build"
            if ($DryRun) {
                Write-Host "[UCH-BUILD] DRY_RUN_OK target=frontend"
                break
            }
            Push-Location $RepoRoot
            try {
                & npx tsc --noEmit
                if ($LASTEXITCODE -ne 0) { throw "tsc --noEmit failed with exit code $LASTEXITCODE" }
                & npm run build
                if ($LASTEXITCODE -ne 0) { throw "npm run build failed with exit code $LASTEXITCODE" }
            } finally {
                Pop-Location
            }
        }
    }

    $sw.Stop()
    Write-Host ("[UCH-BUILD] SUCCESS target={0} config={1} elapsed_s={2:N2}" -f $Target, $Config, $sw.Elapsed.TotalSeconds)
} finally {
    if ($lockHandle) {
        $lockHandle.Close()
        $lockHandle.Dispose()
    }
    if (Test-Path $LockFile) {
        Remove-Item -Force $LockFile -ErrorAction SilentlyContinue
    }
}
