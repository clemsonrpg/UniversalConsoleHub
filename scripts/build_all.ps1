<#
.SYNOPSIS
    Compila tudo no Universal Console Hub (Frontend + Hub Rust/Tauri + Xenia Canary opcional + Instalador opcional).
.DESCRIPTION
    Executa a pipeline completa de compilação em ordem segura, respeitando o lock de build (.uch_build.lock)
    e usando npm.cmd (compatível com PowerShell 5.1/7+ mesmo com ExecutionPolicy restrita):
      1. Verifica pré-requisitos (Node.js, npm, Rust/Cargo)
      2. Instala dependências Node (se node_modules não existir)
      3. Compila o Frontend (tsc --noEmit + Vite dist/)
      4. Compila o Universal Console Hub (Rust Release com --features custom-protocol)
      5. Compila e implanta o Xenia Canary (se emulators\xenia-guide-hud-src existir e -SkipXenia não for usado)
      6. Opcionalmente gera o instalador Windows NSIS (-BuildInstaller)
.EXAMPLE
    powershell -NoProfile -ExecutionPolicy Bypass -File scripts/build_all.ps1
.EXAMPLE
    powershell -NoProfile -ExecutionPolicy Bypass -File scripts/build_all.ps1 -Config RelWithDebInfo
.EXAMPLE
    powershell -NoProfile -ExecutionPolicy Bypass -File scripts/build_all.ps1 -SkipXenia -BuildInstaller
#>
[CmdletBinding()]
param(
    [ValidateSet("Release", "RelWithDebInfo")]
    [string]$Config = "Release",
    [switch]$SkipNpmInstall,
    [switch]$SkipXenia,
    [switch]$BuildInstaller,
    [switch]$DryRun
)

$ErrorActionPreference = "Stop"
$swTotal = [System.Diagnostics.Stopwatch]::StartNew()

$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
$UchBuildScript = Join-Path $PSScriptRoot "uch_build.ps1"
$InstallerScript = Join-Path $PSScriptRoot "build_windows_installer.ps1"
$XeniaSrcDir = Join-Path $RepoRoot "emulators\xenia-guide-hud-src"
$HubExe = Join-Path $RepoRoot "src-tauri\target\release\universal-console-hub.exe"
$XeniaExe = Join-Path $RepoRoot "emulators\XENIA_GUIDE_HUD\xenia_canary.exe"

function Write-Step($Msg) {
    Write-Host ""
    Write-Host "==================================================================" -ForegroundColor Cyan
    Write-Host " [BUILD-ALL] $Msg" -ForegroundColor Cyan
    Write-Host "==================================================================" -ForegroundColor Cyan
}

function Invoke-Checked($Label, [scriptblock]$Action) {
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    if ($DryRun) {
        Write-Host "[DRY-RUN] $Label" -ForegroundColor Yellow
        return
    }
    & $Action
    if ($LASTEXITCODE -ne 0) {
        throw "Falha na etapa '$Label' (exit code $LASTEXITCODE)"
    }
    $sw.Stop()
    Write-Host ("[OK] {0} ({1:F2}s)" -f $Label, $sw.Elapsed.TotalSeconds) -ForegroundColor Green
}

Push-Location $RepoRoot
try {
    Write-Step "1/5 — Verificando ferramentas (Node, npm, Cargo, Rustc)"
    foreach ($cmd in @("node", "npm.cmd", "cargo", "rustc")) {
        if (-not (Get-Command $cmd -ErrorAction SilentlyContinue)) {
            throw "Ferramenta obrigatória não encontrada no PATH: $cmd"
        }
    }
    Write-Host ("Node:  " + (node -v))
    Write-Host ("npm:   " + (npm.cmd -v))
    Write-Host ("Rust:  " + (rustc --version))
    Write-Host ("Cargo: " + (cargo --version))

    $hasXeniaSrc = Test-Path (Join-Path $XeniaSrcDir "CMakeLists.txt")
    $willBuildXenia = (-not $SkipXenia) -and $hasXeniaSrc
    if (-not $SkipXenia -and -not $hasXeniaSrc) {
        Write-Host "[AVISO] Código-fonte do Xenia não encontrado em '$XeniaSrcDir'. Pulando compilação do Xenia." -ForegroundColor Yellow
    }

    # 2. npm install (apenas se necessário)
    Write-Step "2/5 — Dependências Frontend (npm)"
    $nodeModules = Join-Path $RepoRoot "node_modules"
    if ($SkipNpmInstall -or (Test-Path $nodeModules)) {
        Write-Host "[SKIP] node_modules já existe (ou -SkipNpmInstall informado)."
    } else {
        Invoke-Checked "npm.cmd install" { npm.cmd install }
    }

    # 3. Frontend build (tsc + vite)
    Write-Step "3/5 — Compilando Frontend (TypeScript + Vite)"
    Invoke-Checked "npm.cmd run build" { npm.cmd run build }

    # 4. Rust / Tauri Release build
    Write-Step "4/5 — Compilando Universal Console Hub (Rust Release)"
    Invoke-Checked "uch_build.ps1 -Target rust -Config Release" {
        powershell -NoProfile -ExecutionPolicy Bypass -File $UchBuildScript -Target rust -Config Release
    }

    # 5. Xenia Canary build & deploy (opcional)
    if ($willBuildXenia) {
        Write-Step "5/5 — Compilando e implantando Xenia Canary ($Config)"
        Invoke-Checked "uch_build.ps1 -Target xenia -Config $Config -Deploy" {
            powershell -NoProfile -ExecutionPolicy Bypass -File $UchBuildScript -Target xenia -Config $Config -Deploy
        }
    } else {
        Write-Step "5/5 — Xenia Canary (pulado)"
        Write-Host "[INFO] Xenia não foi recompilado nesta execução."
    }

    # 6. Instalador Windows NSIS (opcional)
    if ($BuildInstaller) {
        Write-Step "Extra — Gerando Instalador Windows NSIS"
        Invoke-Checked "build_windows_installer.ps1 -SkipXenia" {
            powershell -NoProfile -ExecutionPolicy Bypass -File $InstallerScript -SkipXenia
        }
    }

    $swTotal.Stop()
    Write-Host ""
    Write-Host "==================================================================" -ForegroundColor Green
    Write-Host (" [BUILD-ALL] CONCLUÍDO COM SUCESSO em {0:F2}s" -f $swTotal.Elapsed.TotalSeconds) -ForegroundColor Green
    Write-Host "==================================================================" -ForegroundColor Green
    if (-not $DryRun) {
        if (Test-Path $HubExe) {
            $hHub = (Get-FileHash -Algorithm SHA256 $HubExe).Hash
            Write-Host "Hub Release:   $HubExe"
            Write-Host "  SHA-256:     $hHub"
        }
        if (Test-Path $XeniaExe) {
            $hXen = (Get-FileHash -Algorithm SHA256 $XeniaExe).Hash
            Write-Host "Xenia Canary:  $XeniaExe"
            Write-Host "  SHA-256:     $hXen"
        }
    }
}
finally {
    Pop-Location
}
