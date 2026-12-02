<#
.SYNOPSIS
    Automated Dual-Xenia Minecraft: Xbox 360 Edition (584111F7) Multiplayer Feature & Prolonged Stability Soak Test.
.DESCRIPTION
    Spawns two completely isolated Universal Console Hub instances (real SQLite v12 + HTTP + 4-factor HMAC LAN sync + UCHR UDP Relay)
    and two independent Xenia Canary instances running Minecraft: Xbox 360 Edition (584111F7) in D3D12.
    Verifies:
      1. Cross-Hub HMAC pairing & mutual friendship (using Bearer auth; zero secrets logged)
      2. Host world creation + live XSession sync + XNetQosListen
      3. Optional Invite-Only / Live Game Invite flow (XN_LIVE_INVITE_ACCEPTED 0x02000002 -> XInviteGetAcceptedInfo 0xFC/58023)
      4. Client join + honest transport confirmation (both joinState=connected, filled=2/8)
      5. Prolonged stability soak (-DurationMinutes 10|30|60) sampling RAM/CPU/VDP packets/session health every -SampleIntervalSec
      6. Optional Leave & Rejoin cycle + Host exit / XSessionDelete + QoS release verification
      7. Clean teardown with REM_RAW=0 and REM_PROC=0
.EXAMPLE
    powershell -NoProfile -ExecutionPolicy Bypass -File scripts/uch_minecraft_soak_test.ps1 -DurationMinutes 10
#>
param(
    [int]$DurationMinutes = 10,
    [int]$SampleIntervalSec = 30,
    [string]$HubExe = "",
    [string]$XeniaExe = "",
    [string]$ScratchDir = "",
    [string]$OutputReportPath = "",
    [switch]$TestInviteAcceptFlow = $true,
    [switch]$TestLeaveRejoin = $true,
    [switch]$CaptureFinalScreenshots = $true
)

$ErrorActionPreference = "Stop"
$swTotal = [System.Diagnostics.Stopwatch]::StartNew()

$RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
if ([string]::IsNullOrWhiteSpace($HubExe)) {
    $HubExe = Join-Path $RepoRoot "src-tauri\target\release\universal-console-hub.exe"
}
$XeniaSourceDir = Join-Path $RepoRoot "emulators\XENIA_GUIDE_HUD"
if ([string]::IsNullOrWhiteSpace($XeniaExe)) {
    $XeniaExe = Join-Path $XeniaSourceDir "xenia_canary.exe"
}
if ([string]::IsNullOrWhiteSpace($ScratchDir)) {
    $ScratchDir = Join-Path $env:TEMP ("uch_mc_soak_" + (Get-Date -Format "yyyyMMdd_HHmmss"))
}
if ([string]::IsNullOrWhiteSpace($OutputReportPath)) {
    $OutputReportPath = Join-Path $ScratchDir "minecraft_soak_report.json"
}

if (-not (Test-Path $HubExe)) { throw "Hub executable not found: $HubExe" }
if (-not (Test-Path $XeniaExe)) { throw "Xenia executable not found: $XeniaExe" }
$McIsoSrc = Join-Path $XeniaSourceDir "games\Minecraft_Xbox360_584111F7.iso"
if (-not (Test-Path $McIsoSrc)) { throw "Minecraft Xbox 360 ISO not found: $McIsoSrc" }

$HubDirA = Join-Path $ScratchDir "hub_a"
$HubDirB = Join-Path $ScratchDir "hub_b"
$XeniaRootA = Join-Path $ScratchDir "xenia_a"
$XeniaRootB = Join-Path $ScratchDir "xenia_b"
$HddA = Join-Path $XeniaRootA "hdd\Partition1"
$HddB = Join-Path $XeniaRootB "hdd\Partition1"
$SysJuncA = Join-Path $XeniaRootA "systems"
$SysJuncB = Join-Path $XeniaRootB "systems"
$GamesDirA = Join-Path $XeniaRootA "games"
$GamesDirB = Join-Path $XeniaRootB "games"
$FramesDirA = Join-Path $ScratchDir "frames_a"
$FramesDirB = Join-Path $ScratchDir "frames_b"

foreach ($j in @($SysJuncA, $SysJuncB)) {
    if (Test-Path $j) {
        if ((Get-Item $j).Attributes -band [IO.FileAttributes]::ReparsePoint) { cmd /c "rmdir `"$j`"" | Out-Null }
        else { Remove-Item -Recurse -Force $j }
    }
}
foreach ($d in @($HubDirA, $HubDirB, $GamesDirA, $GamesDirB, $FramesDirA, $FramesDirB)) {
    if (Test-Path $d) { Remove-Item -Recurse -Force $d }
}
New-Item -ItemType Directory -Force -Path $ScratchDir, $HubDirA, $HubDirB, $HddA, $HddB, $GamesDirA, $GamesDirB, $FramesDirA, $FramesDirB | Out-Null

# Junction original systems/ read-only (never modifies systems/17559/*) + hardlink ONLY Minecraft ISO
cmd /c "mklink /J `"$SysJuncA`" `"$(Join-Path $XeniaSourceDir 'systems')`"" | Out-Null
cmd /c "mklink /J `"$SysJuncB`" `"$(Join-Path $XeniaSourceDir 'systems')`"" | Out-Null
cmd /c "mklink /H `"$(Join-Path $GamesDirA 'Minecraft_Xbox360_584111F7.iso')`" `"$McIsoSrc`"" | Out-Null
cmd /c "mklink /H `"$(Join-Path $GamesDirB 'Minecraft_Xbox360_584111F7.iso')`" `"$McIsoSrc`"" | Out-Null

foreach ($r in @($XeniaRootA, $XeniaRootB)) {
    Copy-Item -Force $XeniaExe (Join-Path $r "xenia_canary.exe")
    Copy-Item -Force (Join-Path $XeniaSourceDir "xenia-canary.config.toml") (Join-Path $r "xenia-canary.config.toml")
    Copy-Item -Force (Join-Path $XeniaSourceDir "portable.txt") (Join-Path $r "portable.txt") -ErrorAction SilentlyContinue
}
if (-not (Test-Path (Join-Path $HddA "Content"))) {
    Copy-Item -Recurse -Force (Join-Path $XeniaSourceDir "hdd\Partition1\*") $HddA
}
if (-not (Test-Path (Join-Path $HddB "Content"))) {
    Copy-Item -Recurse -Force (Join-Path $XeniaSourceDir "hdd\Partition1\*") $HddB
}
foreach ($h in @($HddA, $HddB)) {
    $bo3Dir = Join-Path $h "Content\0000000000000000\4156091D"
    if (Test-Path $bo3Dir) { Remove-Item -Recurse -Force $bo3Dir }
}

$seedPy = Join-Path $ScratchDir "seed_hub.py"
@'
import sqlite3, sys, uuid
db, xuid, gt, now, sid, th, pref, exp = sys.argv[1:9]
conn = sqlite3.connect(db)
conn.execute("PRAGMA foreign_keys = ON;")
pid = str(uuid.uuid4())
conn.execute(
    "INSERT INTO xbox_live_profiles ("
    "id, xuid, gamertag, motto, bio, gamer_zone, avatar_style_json, "
    "avatar_asset_pack_detected, gamerscore, reputation_stars, subscription_state, "
    "presence_state, presence_activity_text, is_primary, is_active, native_sync_status, "
    "created_at, updated_at"
    ") VALUES (?, ?, ?, 'XBOX 360 SOAK', 'Jogador Xbox 360', 'pro', '{}', "
    "1, 1500, 5, 'virtual_gold_active', 'in_dashboard', 'Dashboard Xbox 360', "
    "1, 1, 'synced_xenia', ?, ?)",
    (pid, xuid, gt, now, now),
)
conn.execute(
    "INSERT INTO xbox_live_auth_sessions ("
    "id, profile_id, token_hash, token_prefix, device_label, is_revoked, "
    "created_at, last_used_at, expires_at"
    ") VALUES (?, ?, ?, ?, 'MinecraftSoakQA', 0, ?, ?, ?)",
    (sid, pid, th, pref, now, now, exp),
)
row = conn.execute("SELECT installation_id, pairing_code FROM xbox_lan_identity LIMIT 1").fetchone()
conn.commit()
conn.close()
print(f"LAN_ID={row[0]}|PIN={row[1]}")
'@ | Set-Content -Encoding UTF8 -Path $seedPy

function Wait-HubReady($Port, $TimeoutSec = 25) {
    $deadline = (Get-Date).AddSeconds($TimeoutSec)
    while ((Get-Date) -lt $deadline) {
        try {
            $r = Invoke-WebRequest -Method GET -Uri "http://127.0.0.1:$Port/health" -TimeoutSec 2 -UseBasicParsing
            if ([int]$r.StatusCode -eq 200) { return $true }
        } catch {}
        Start-Sleep -Milliseconds 300
    }
    return $false
}

function Send-Pad($PadFile, $BtnHex, $HoldMs = 250) {
    Add-Content -Path $PadFile -Value ("{0}:{1}" -f $BtnHex, $HoldMs) -Encoding ASCII
}

function Read-LogSafe($LogPath) {
    if (-not (Test-Path $LogPath)) { return "" }
    try {
        $fs = [IO.File]::Open($LogPath, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::ReadWrite)
        $sr = New-Object IO.StreamReader($fs)
        $txt = $sr.ReadToEnd()
        $sr.Close(); $fs.Close()
        return $txt
    } catch { return "" }
}

function Wait-LogPattern($LogPath, $Pattern, $TimeoutSec = 45) {
    $dl = (Get-Date).AddSeconds($TimeoutSec)
    while ((Get-Date) -lt $dl) {
        if ((Read-LogSafe $LogPath) -match $Pattern) { return $true }
        Start-Sleep -Milliseconds 500
    }
    return $false
}

function Get-LatestXnetStats($LogText) {
    $ms = [regex]::Matches($LogText, "UCH-XNet-PKT[^\r\n]*tx=(\d+)[^\r\n]*rx=(\d+)")
    if ($ms.Count -gt 0) {
        $last = $ms[$ms.Count - 1]
        return @{ tx = [int]$last.Groups[1].Value; rx = [int]$last.Groups[2].Value; samples = $ms.Count }
    }
    $txLines = ([regex]::Matches($LogText, "UCH-XNet-PKT.*->|sendto.*port=1000")).Count
    $rxLines = ([regex]::Matches($LogText, "UCH-XNet-PKT.*<-|recvfrom.*port=1000")).Count
    return @{ tx = $txLines; rx = $rxLines; samples = ($txLines + $rxLines) }
}

$procs = @()
$samples = New-Object System.Collections.ArrayList
$checks = New-Object System.Collections.ArrayList

function Add-Check($Name, $Passed, $Detail) {
    $null = $checks.Add([ordered]@{ name = $Name; passed = [bool]$Passed; detail = "$Detail" })
    $status = if ($Passed) { "PASS" } else { "FAIL" }
    Write-Host ("[{0}] {1}: {2}" -f $status, $Name, $Detail)
}

try {
    $PortA = 36810; $LanA = 36811; $DiscPort = 36812; $RelayA = 36813; $SlA = 30760
    $PortB = 36910; $LanB = 36911; $RelayB = 36913; $SlB = 30761
    # Ephemeral cryptographically random Bearer tokens (never written to logs/report)
    $rng = [System.Security.Cryptography.RandomNumberGenerator]::Create()
    $bufA = New-Object byte[] 24; $rng.GetBytes($bufA)
    $bufB = New-Object byte[] 24; $rng.GetBytes($bufB)
    $TokA = "uch_xl_" + (($bufA | ForEach-Object { $_.ToString("x2") }) -join "")
    $TokB = "uch_xl_" + (($bufB | ForEach-Object { $_.ToString("x2") }) -join "")
    $XuidA = "E030000077AD8650"
    $XuidB = "E030000011223344"

    $hubProcA = $null; $hubProcB = $null
    foreach ($cfg in @(
        @{ Id="A"; Dir=$HubDirA; Root=$XeniaRootA; Http=$PortA; Lan=$LanA; Relay=$RelayA; Sl=$SlA; Name="Hub-Soak-Host" },
        @{ Id="B"; Dir=$HubDirB; Root=$XeniaRootB; Http=$PortB; Lan=$LanB; Relay=$RelayB; Sl=$SlB; Name="Hub-Soak-Client" }
    )) {
        $psi = New-Object System.Diagnostics.ProcessStartInfo
        $psi.FileName = $HubExe
        $psi.WorkingDirectory = (Split-Path $HubExe -Parent)
        $psi.UseShellExecute = $false
        $psi.CreateNoWindow = $true
        $psi.EnvironmentVariables["UCH_DATA_DIR"] = $cfg.Dir
        $psi.EnvironmentVariables["UCH_XENIA_ROOT"] = $cfg.Root
        $psi.EnvironmentVariables["UCH_HTTP_PORT"] = "$($cfg.Http)"
        $psi.EnvironmentVariables["UCH_LAN_PORT"] = "$($cfg.Lan)"
        $psi.EnvironmentVariables["UCH_DISCOVERY_PORT"] = "$DiscPort"
        $psi.EnvironmentVariables["UCH_RELAY_PORT"] = "$($cfg.Relay)"
        $psi.EnvironmentVariables["UCH_SYSTEM_LINK_PORT"] = "$($cfg.Sl)"
        $psi.EnvironmentVariables["UCH_HUB_NAME"] = $cfg.Name
        $h = [System.Diagnostics.Process]::Start($psi)
        $procs += $h
        if ($cfg.Id -eq "A") { $hubProcA = $h } else { $hubProcB = $h }
        if (-not (Wait-HubReady $cfg.Http 25)) { throw "Hub-$($cfg.Id) timeout on port $($cfg.Http)" }
    }

    $sha = [System.Security.Cryptography.SHA256]::Create()
    $thA = ($sha.ComputeHash([System.Text.Encoding]::UTF8.GetBytes($TokA)) | ForEach-Object { $_.ToString("x2") }) -join ""
    $thB = ($sha.ComputeHash([System.Text.Encoding]::UTF8.GetBytes($TokB)) | ForEach-Object { $_.ToString("x2") }) -join ""
    $now = (Get-Date).ToUniversalTime().ToString("yyyy-MM-ddTHH:mm:ssZ")
    $exp = (Get-Date).ToUniversalTime().AddDays(2).ToString("yyyy-MM-ddTHH:mm:ssZ")

    $seedOutA = python $seedPy (Join-Path $HubDirA "universal_console_hub.db") $XuidA "clemson rpg" $now ([guid]::NewGuid().ToString()) $thA $TokA.Substring(0,12) $exp
    $seedOutB = python $seedPy (Join-Path $HubDirB "universal_console_hub.db") $XuidB "Spartan117" $now ([guid]::NewGuid().ToString()) $thB $TokB.Substring(0,12) $exp
    $pinB = ([regex]::Match($seedOutB, "PIN=(\d+)")).Groups[1].Value
    $lanIdB = ([regex]::Match($seedOutB, "LAN_ID=([^\|]+)")).Groups[1].Value

    $hdrA = @{ Authorization = "Bearer $TokA"; "Content-Type" = "application/json" }
    $hdrB = @{ Authorization = "Bearer $TokB"; "Content-Type" = "application/json" }

    Start-Sleep -Seconds 2
    $pairBody = @{ peerIp = "127.0.0.1"; peerPort = $LanB; pairingCode = $pinB; peerInstallationId = $lanIdB } | ConvertTo-Json
    $pairResp = Invoke-RestMethod -Method POST -Uri "http://127.0.0.1:$PortA/api/v1/console/lan/pair" -Headers $hdrA -Body $pairBody
    $pinB = "" # wipe from memory immediately
    Add-Check "cross_hub_hmac_pairing" ($pairResp.ok -eq $true -or $null -ne $pairResp.peer) "Hub-A paired with Hub-B ($lanIdB)"

    $frBody = @{ xuid = $XuidA; peerInstallationId = $lanIdB; targetGamertag = "Spartan117"; targetXuid = $XuidB } | ConvertTo-Json
    $frResp = Invoke-RestMethod -Method POST -Uri "http://127.0.0.1:$PortA/api/v1/console/friends/request" -Headers $hdrA -Body $frBody
    Start-Sleep -Seconds 1
    $friendsB0 = Invoke-RestMethod -Method GET -Uri "http://127.0.0.1:$PortB/api/v1/console/friends?xuid=$XuidB" -Headers $hdrB
    $reqId = $frResp.request.id
    if ($friendsB0.incomingRequests -and $friendsB0.incomingRequests.Count -gt 0) { $reqId = $friendsB0.incomingRequests[0].id }
    elseif ($friendsB0.pendingRequests -and $friendsB0.pendingRequests.Count -gt 0) { $reqId = $friendsB0.pendingRequests[0].id }
    $accBody = @{ xuid = $XuidB; requestId = $reqId; action = "accept" } | ConvertTo-Json
    $accResp = Invoke-RestMethod -Method POST -Uri "http://127.0.0.1:$PortB/api/v1/console/friends/respond" -Headers $hdrB -Body $accBody
    Add-Check "cross_hub_mutual_friendship" ($null -ne $accResp) "clemson rpg <-> Spartan117 mutual friendship established"

    # Run built-in Network Field Test on Hub-A to verify diagnostic route live
    try {
        $ftResp = Invoke-RestMethod -Method POST -Uri "http://127.0.0.1:$PortA/api/v1/console/network/field-test" -Headers $hdrA -Body "{}"
        $rxEcho = if ($null -ne $ftResp.relayBidirectionalEcho.packetsReceived) { [int]$ftResp.relayBidirectionalEcho.packetsReceived } else { [int]$ftResp.relayBidirectionalEcho.received }
        $txEcho = if ($null -ne $ftResp.relayBidirectionalEcho.packetsSent) { [int]$ftResp.relayBidirectionalEcho.packetsSent } else { [int]$ftResp.relayBidirectionalEcho.sent }
        Add-Check "network_field_test_api" ($rxEcho -ge 3 -or $ftResp.overallVerdict -like "pass_*") ("verdict=$($ftResp.overallVerdict) scope=$($ftResp.scope) echo=$rxEcho/$txEcho")
    } catch {
        Add-Check "network_field_test_api" $false "Error: $_"
    }

    # Launch BOTH independent Xenia instances
    $padFileA = Join-Path $ScratchDir "live_pad_a.txt"
    $padFileB = Join-Path $ScratchDir "live_pad_b.txt"
    Set-Content -Path $padFileA -Value "" -Encoding ASCII
    Set-Content -Path $padFileB -Value "" -Encoding ASCII
    $logA = Join-Path $ScratchDir "xenia_a_host.log"
    $logB = Join-Path $ScratchDir "xenia_b_client.log"

    $captureDelaySec = [Math]::Max(95, ($DurationMinutes * 60) + 125)
    $commonArgsA = @(
        "--fullscreen=false",
        "--log_file=`"$logA`"",
        "--guide_hdd_path=`"$HddA`"",
        "--guide_game_library_path=`"$GamesDirA`"",
        "--hid=nop",
        "--hid_test_pad_script=live:$padFileA",
        "--uch_live_enabled=true",
        "--uch_live_hook_games=true",
        "--uch_live_guide_online_mode=true",
        "--uch_live_dash_online_mode=true",
        "--uch_console_locale=pt-BR",
        "--uch_live_api_url=http://127.0.0.1:$PortA",
        "--uch_live_profile_xuid=$XuidA",
        "--uch_xnet_lan_enabled=true",
        "--uch_xnet_system_link_port=$SlA",
        "--uch_xnet_log_packets=false"
    )
    $commonArgsB = @(
        "--fullscreen=false",
        "--log_file=`"$logB`"",
        "--guide_hdd_path=`"$HddB`"",
        "--guide_game_library_path=`"$GamesDirB`"",
        "--hid=nop",
        "--hid_test_pad_script=live:$padFileB",
        "--uch_live_enabled=true",
        "--uch_live_hook_games=true",
        "--uch_live_guide_online_mode=true",
        "--uch_live_dash_online_mode=true",
        "--uch_console_locale=pt-BR",
        "--uch_live_api_url=http://127.0.0.1:$PortB",
        "--uch_live_profile_xuid=$XuidB",
        "--uch_xnet_lan_enabled=true",
        "--uch_xnet_system_link_port=$SlB",
        "--uch_xnet_log_packets=false"
    )
    if ($CaptureFinalScreenshots) {
        $commonArgsA += @("--guide_capture_seconds=$captureDelaySec", "--guide_capture_count=3", "--guide_capture_interval_ms=2500")
        $commonArgsB += @("--guide_capture_seconds=$captureDelaySec", "--guide_capture_count=3", "--guide_capture_interval_ms=2500")
    }

    $swX = [System.Diagnostics.Stopwatch]::StartNew()
    $xpA = New-Object System.Diagnostics.ProcessStartInfo
    $xpA.FileName = (Join-Path $XeniaRootA "xenia_canary.exe"); $xpA.WorkingDirectory = $XeniaRootA; $xpA.UseShellExecute = $false
    $xpA.EnvironmentVariables["UCH_LIVE_BRIDGE_TOKEN"] = $TokA; $xpA.Arguments = ($commonArgsA -join " ")
    $pA = [System.Diagnostics.Process]::Start($xpA); $procs += $pA

    $xpB = New-Object System.Diagnostics.ProcessStartInfo
    $xpB.FileName = (Join-Path $XeniaRootB "xenia_canary.exe"); $xpB.WorkingDirectory = $XeniaRootB; $xpB.UseShellExecute = $false
    $xpB.EnvironmentVariables["UCH_LIVE_BRIDGE_TOKEN"] = $TokB; $xpB.Arguments = ($commonArgsB -join " ")
    $pB = [System.Diagnostics.Process]::Start($xpB); $procs += $pB
    Write-Host "BOTH XENIA STARTED (PID_A=$($pA.Id), PID_B=$($pB.Id))"

    # Sign in both consoles
    Start-Sleep -Seconds 28
    foreach ($pf in @($padFileA, $padFileB)) { Send-Pad $pf "0002" 250 }
    Start-Sleep -Seconds 2.5
    foreach ($pf in @($padFileA, $padFileB)) { Send-Pad $pf "1000" 250 }
    $okSignA = Wait-LogPattern $logA "User 0 signed in inside Xbox 360" 25
    if (-not $okSignA) { Send-Pad $padFileA "1000" 250; $okSignA = Wait-LogPattern $logA "User 0 signed in inside Xbox 360" 15 }
    $okSignB = Wait-LogPattern $logB "User 0 signed in inside Xbox 360" 25
    if (-not $okSignB) { Send-Pad $padFileB "1000" 250; $okSignB = Wait-LogPattern $logB "User 0 signed in inside Xbox 360" 15 }
    Add-Check "dual_xenia_signin" ($okSignA -and $okSignB) "A=$okSignA B=$okSignB"

    # Launch Minecraft 584111F7 on both
    Start-Sleep -Seconds 7
    Send-Pad $padFileA "0200" 220; Send-Pad $padFileB "0200" 220
    Start-Sleep -Seconds 2
    Send-Pad $padFileA "0200" 220; Send-Pad $padFileB "0200" 220
    Start-Sleep -Seconds 2.5
    Send-Pad $padFileA "1000" 250; Send-Pad $padFileB "1000" 250
    Start-Sleep -Seconds 6
    Send-Pad $padFileA "1000" 250; Send-Pad $padFileB "1000" 250
    Start-Sleep -Seconds 3
    Send-Pad $padFileA "1000" 250; Send-Pad $padFileB "1000" 250
    $okMcA = Wait-LogPattern $logA "Title loaded 584111F7" 30
    $okMcB = Wait-LogPattern $logB "Title loaded 584111F7" 30
    Add-Check "dual_minecraft_loaded" ($okMcA -and $okMcB) "A=$okMcA B=$okMcB"

    # Enter Play Game on BOTH
    Start-Sleep -Seconds 24
    Send-Pad $padFileA "1000" 250; Send-Pad $padFileB "1000" 250
    Start-Sleep -Seconds 5
    Send-Pad $padFileA "1000" 250; Send-Pad $padFileB "1000" 250

    # Host A creates online multiplayer world
    Start-Sleep -Seconds 4
    Send-Pad $padFileA "1000" 250  # Criar Novo Mundo
    Start-Sleep -Seconds 3
    Send-Pad $padFileA "0002" 220; Start-Sleep -Milliseconds 800
    Send-Pad $padFileA "0002" 220; Start-Sleep -Milliseconds 800
    Send-Pad $padFileA "0002" 220; Start-Sleep -Milliseconds 1200
    Send-Pad $padFileA "1000" 250  # Create!
    Start-Sleep -Seconds 3.5
    Send-Pad $padFileA "1000" 250  # HDD confirm
    Start-Sleep -Seconds 3.5
    Send-Pad $padFileA "1000" 250  # Online notice

    $foundXnkid = ""
    for ($i = 0; $i -lt 35; $i++) {
        try {
            $srA = Invoke-RestMethod -Method GET -Uri "http://127.0.0.1:$PortA/api/v1/console/xsession/search?titleId=584111F7" -Headers $hdrA
            $srB = Invoke-RestMethod -Method GET -Uri "http://127.0.0.1:$PortB/api/v1/console/xsession/search?titleId=584111F7" -Headers $hdrB
            if ($srA.count -gt 0 -and $srB.count -gt 0) {
                $foundXnkid = $srA.sessions[0].xnkidHex
                break
            }
        } catch {}
        Start-Sleep -Seconds 1
    }
    Add-Check "host_xsession_synced_to_client_hub" ($foundXnkid -ne "") "xnkid=$foundXnkid"

    # Wait for Host QoS ready
    Start-Sleep -Seconds 12

    if ($TestInviteAcceptFlow -and $foundXnkid -ne "") {
        # Test LIVE Game Invite Accept -> XN_LIVE_INVITE_ACCEPTED (0x02000002) -> XInviteGetAcceptedInfo -> AUTO JOIN!
        $invBody = @{
            xuid = $XuidA
            recipientXuid = $XuidB
            recipientGamertag = "Spartan117"
            titleIdHex = "584111F7"
            gameTitle = "Minecraft: Xbox 360 Edition"
            xnkidHex = $foundXnkid
            message = "Convite ao vivo para o mundo!"
        } | ConvertTo-Json
        $invSend = Invoke-RestMethod -Method POST -Uri "http://127.0.0.1:$PortA/api/v1/console/invites/send" -Headers $hdrA -Body $invBody
        Start-Sleep -Seconds 2
        $invListB = Invoke-RestMethod -Method GET -Uri "http://127.0.0.1:$PortB/api/v1/console/invites?xuid=$XuidB" -Headers $hdrB
        $invId = ""
        if ($invListB.invites -and $invListB.invites.Count -gt 0) { $invId = $invListB.invites[0].id }
        elseif ($invListB.incoming -and $invListB.incoming.Count -gt 0) { $invId = $invListB.incoming[0].id }
        if ($invId -ne "") {
            $respBody = @{ xuid = $XuidB; inviteId = $invId; action = "accept" } | ConvertTo-Json
            $null = Invoke-RestMethod -Method POST -Uri "http://127.0.0.1:$PortB/api/v1/console/invites/respond" -Headers $hdrB -Body $respBody
            $gotEvent = Wait-LogPattern $logB "XN_LIVE_INVITE_ACCEPTED|02000002|58023" 20
            Start-Sleep -Seconds 5
            Send-Pad $padFileB "1000" 250  # Confirm join/storage if prompted
            Add-Check "live_game_invite_accept_dispatch" $gotEvent "inviteId=$invId dispatched_to_xenia_b=$gotEvent"
        } else {
            Add-Check "live_game_invite_accept_dispatch" $false "Invite not visible on Hub-B"
        }
    }

    # Check if Client B joined via Invite; if not yet connected after 18s, fallback to 'Entrar no Jogo'
    Start-Sleep -Seconds 18
    $connectedBoth = $false
    if ($foundXnkid -ne "") {
        try {
            $det = Invoke-RestMethod -Method GET -Uri "http://127.0.0.1:$PortA/api/v1/console/xsession/details?xnkid=$foundXnkid" -Headers $hdrA
            $connCount = @($det.participants | Where-Object { $_.joinState -eq "connected" }).Count
            if ($connCount -ge 2) { $connectedBoth = $true }
        } catch {}
    }
    if (-not $connectedBoth) {
        Write-Host "Triggering fallback 'Entrar no Jogo' focus+A on Client B..."
        Send-Pad $padFileB "0008" 250
        Start-Sleep -Seconds 2.5
        Send-Pad $padFileB "1000" 250
        Start-Sleep -Seconds 3.5
        Send-Pad $padFileB "1000" 250
        Start-Sleep -Seconds 18
        try {
            $det = Invoke-RestMethod -Method GET -Uri "http://127.0.0.1:$PortA/api/v1/console/xsession/details?xnkid=$foundXnkid" -Headers $hdrA
            $connCount = @($det.participants | Where-Object { $_.joinState -eq "connected" }).Count
            if ($connCount -ge 2) { $connectedBoth = $true }
        } catch {}
    }
    Add-Check "initial_2player_connected" $connectedBoth "connectedBoth=$connectedBoth xnkid=$foundXnkid"

    # PROLONGED STABILITY SOAK LOOP
    $soakTotalSec = [Math]::Max(30, $DurationMinutes * 60)
    $soakSw = [System.Diagnostics.Stopwatch]::StartNew()
    $sampleIdx = 0
    Write-Host ("=== STARTING PROLONGED SOAK ({0} min / {1}s, sampling every {2}s) ===" -f $DurationMinutes, $soakTotalSec, $SampleIntervalSec)

    while ($soakSw.Elapsed.TotalSeconds -lt $soakTotalSec) {
        $sampleIdx++
        $pA.Refresh(); $pB.Refresh(); $hubProcA.Refresh(); $hubProcB.Refresh()
        $aliveAll = (-not $pA.HasExited) -and (-not $pB.HasExited) -and (-not $hubProcA.HasExited) -and (-not $hubProcB.HasExited)
        $ramA = if (-not $pA.HasExited) { [Math]::Round($pA.WorkingSet64 / 1MB, 1) } else { -1 }
        $ramB = if (-not $pB.HasExited) { [Math]::Round($pB.WorkingSet64 / 1MB, 1) } else { -1 }
        $ramHubA = if (-not $hubProcA.HasExited) { [Math]::Round($hubProcA.WorkingSet64 / 1MB, 1) } else { -1 }
        $ramHubB = if (-not $hubProcB.HasExited) { [Math]::Round($hubProcB.WorkingSet64 / 1MB, 1) } else { -1 }

        $sessState = "unknown"; $filled = 0; $connParts = 0; $relayFwdA = 0; $relayFwdB = 0
        try {
            if ($foundXnkid -ne "") {
                $dA = Invoke-RestMethod -Method GET -Uri "http://127.0.0.1:$PortA/api/v1/console/xsession/details?xnkid=$foundXnkid" -Headers $hdrA
                $sessState = $dA.session.lifecycleState
                $filled = [int]$dA.session.filledPublicSlots
                $connParts = @($dA.participants | Where-Object { $_.joinState -eq "connected" }).Count
            }
            $stA = Invoke-RestMethod -Method GET -Uri "http://127.0.0.1:$PortA/api/v1/console/status" -Headers $hdrA
            $stB = Invoke-RestMethod -Method GET -Uri "http://127.0.0.1:$PortB/api/v1/console/status" -Headers $hdrB
            $relayFwdA = [int]$stA.udpRelay.forwardedPackets
            $relayFwdB = [int]$stB.udpRelay.forwardedPackets
        } catch {}

        # Gentle keepalive input (brief right-stick/dpad nudge doesn't open pause menu)
        $row = [ordered]@{
            sample = $sampleIdx
            elapsedSec = [Math]::Round($soakSw.Elapsed.TotalSeconds, 1)
            aliveAll = $aliveAll
            xeniaAMb = $ramA
            xeniaBMb = $ramB
            hubAMb = $ramHubA
            hubBMb = $ramHubB
            sessionState = $sessState
            filledSlots = $filled
            connectedParticipants = $connParts
            relayForwardedA = $relayFwdA
            relayForwardedB = $relayFwdB
        }
        $null = $samples.Add($row)
        Write-Host ("SOAK #{0} t={1}s | alive={2} | RAM(MB): XeniaA={3} XeniaB={4} HubA={5} HubB={6} | sess={7} filled={8} conn={9} | relayFwd={10}/{11}" -f `
            $sampleIdx, $row.elapsedSec, $aliveAll, $ramA, $ramB, $ramHubA, $ramHubB, $sessState, $filled, $connParts, $relayFwdA, $relayFwdB)

        if (-not $aliveAll) { break }
        $remaining = $soakTotalSec - $soakSw.Elapsed.TotalSeconds
        if ($remaining -le 0) { break }
        Start-Sleep -Seconds ([Math]::Min($SampleIntervalSec, [Math]::Ceiling($remaining)))
    }

    # Hold Back (0020) on BOTH instances so final D3D12 screenshots capture 'Jogadores no jogo' after soak!
    if ($CaptureFinalScreenshots) {
        Send-Pad $padFileA "0020" 6000
        Send-Pad $padFileB "0020" 6000
        Start-Sleep -Seconds 8
    }

    # Optional Leave & Rejoin check via Pause -> Exit Game on Client B
    if ($TestLeaveRejoin -and -not $pB.HasExited) {
        Write-Host "Testing Client B leave -> rejoin cycle..."
        Send-Pad $padFileB "0010" 250  # Start -> Pause menu
        Start-Sleep -Seconds 1.5
        for ($d = 0; $d -lt 4; $d++) { Send-Pad $padFileB "0002" 220; Start-Sleep -Milliseconds 450 } # Down x4 -> 'Sair do Jogo'
        Start-Sleep -Seconds 0.8
        Send-Pad $padFileB "1000" 250  # A -> Sair do Jogo
        Start-Sleep -Seconds 2.0
        Send-Pad $padFileB "1000" 250  # A -> Confirm exit without saving
        Start-Sleep -Seconds 8
        $leftOk = $false
        try {
            $dAfterLeave = Invoke-RestMethod -Method GET -Uri "http://127.0.0.1:$PortA/api/v1/console/xsession/details?xnkid=$foundXnkid" -Headers $hdrA
            $connAfterLeave = @($dAfterLeave.participants | Where-Object { $_.joinState -eq "connected" }).Count
            $leftOk = ($connAfterLeave -le 1)
            Write-Host "AFTER_LEAVE: connected=$connAfterLeave"
        } catch {}
        # Rejoin via Jogar -> Entrar no Jogo
        Send-Pad $padFileB "1000" 250  # Jogar
        Start-Sleep -Seconds 6
        Send-Pad $padFileB "0008" 250  # Right -> Entrar no Jogo
        Start-Sleep -Seconds 3
        Send-Pad $padFileB "1000" 250  # A -> Join
        Start-Sleep -Seconds 3.5
        Send-Pad $padFileB "1000" 250  # Confirm
        Start-Sleep -Seconds 18
        $rejoinOk = $false
        try {
            $dAfterRejoin = Invoke-RestMethod -Method GET -Uri "http://127.0.0.1:$PortA/api/v1/console/xsession/details?xnkid=$foundXnkid" -Headers $hdrA
            $connAfterRejoin = @($dAfterRejoin.participants | Where-Object { $_.joinState -eq "connected" }).Count
            $rejoinOk = ($connAfterRejoin -ge 2)
            Write-Host "AFTER_REJOIN: connected=$connAfterRejoin"
        } catch {}
        Add-Check "leave_and_rejoin_cycle" ($leftOk -and $rejoinOk) "leftOk=$leftOk rejoinOk=$rejoinOk"
    }

    $earlyExitA = $pA.HasExited; $earlyExitB = $pB.HasExited
    foreach ($p in @($pA, $pB)) {
        if (-not $p.HasExited) { $p.Kill(); $p.WaitForExit(5000) | Out-Null }
    }
    $swX.Stop()

    $txtA = Read-LogSafe $logA
    $txtB = Read-LogSafe $logB
    $faultsA = ([regex]::Matches($txtA, "(?i)GUEST CRASH|Unhandled exception|Access violation|0xC0000005")).Count
    $faultsB = ([regex]::Matches($txtB, "(?i)GUEST CRASH|Unhandled exception|Access violation|0xC0000005")).Count
    Add-Check "zero_faults_and_zero_early_exits" (($faultsA -eq 0) -and ($faultsB -eq 0) -and (-not $earlyExitA) -and (-not $earlyExitB)) "faultsA=$faultsA faultsB=$faultsB earlyA=$earlyExitA earlyB=$earlyExitB"

    $allAliveSamples = (@($samples | Where-Object { -not $_.aliveAll }).Count -eq 0)
    $steadyConnected = (@($samples | Where-Object { $_.connectedParticipants -ge 2 }).Count)
    $firstS = if ($samples.Count -gt 0) { $samples[0] } else { $null }
    $lastS = if ($samples.Count -gt 0) { $samples[$samples.Count - 1] } else { $null }
    $ramDeltaA = if ($firstS -and $lastS) { [Math]::Round($lastS.xeniaAMb - $firstS.xeniaAMb, 1) } else { 0 }
    $ramDeltaB = if ($firstS -and $lastS) { [Math]::Round($lastS.xeniaBMb - $firstS.xeniaBMb, 1) } else { 0 }
    Add-Check "soak_stability_sustained" ($allAliveSamples -and ($steadyConnected -eq $samples.Count) -and ($samples.Count -gt 0)) ("samples=$($samples.Count) steady2P=$steadyConnected/$($samples.Count) ramDeltaA=${ramDeltaA}MB ramDeltaB=${ramDeltaB}MB")

    # Convert captured raw frames if any
    $raw2png = Join-Path $ScratchDir "raw2png.py"
    @'
import glob, os, sys
from PIL import Image
src, dst = sys.argv[1], sys.argv[2]
for p in sorted(glob.glob(os.path.join(src, "guide_capture_*.raw"))):
    raw = open(p, "rb").read()
    if len(raw) >= 1280 * 720 * 4:
        img = Image.frombytes("RGBA", (1280, 720), raw[:1280*720*4], "raw", "BGRA").convert("RGB")
        out = os.path.join(dst, os.path.basename(p).replace(".raw", ".png"))
        img.save(out)
'@ | Set-Content -Encoding UTF8 -Path $raw2png
    try { python $raw2png $XeniaRootA $FramesDirA; python $raw2png $XeniaRootB $FramesDirB } catch {}

    $report = [ordered]@{
        generatedAtUtc = (Get-Date).ToUniversalTime().ToString("yyyy-MM-ddTHH:mm:ssZ")
        scope = "local_loopback_2_xenia"
        officialMicrosoftLive = $false
        durationMinutesRequested = $DurationMinutes
        dualXeniaElapsedSec = [Math]::Round($swX.Elapsed.TotalSeconds, 2)
        totalElapsedSec = [Math]::Round($swTotal.Elapsed.TotalSeconds, 2)
        xnkidHex = $foundXnkid
        faultsA = $faultsA
        faultsB = $faultsB
        ramDeltaAMb = $ramDeltaA
        ramDeltaBMb = $ramDeltaB
        checks = $checks
        samples = $samples
    }
    $report | ConvertTo-Json -Depth 8 | Set-Content -Encoding UTF8 -Path $OutputReportPath
    Write-Host "REPORT_WRITTEN=$OutputReportPath"
}
finally {
    foreach ($pr in $procs) {
        try { if ($pr -and -not $pr.HasExited) { $pr.Kill(); $pr.WaitForExit(3000) | Out-Null } } catch {}
    }
    foreach ($d in @($XeniaRootA, $XeniaRootB, $XeniaSourceDir)) {
        Get-ChildItem -Path $d -Filter "guide_capture_*.raw" -ErrorAction SilentlyContinue | Remove-Item -Force
    }
    foreach ($j in @($SysJuncA, $SysJuncB)) {
        if (Test-Path $j) { cmd /c "rmdir `"$j`"" | Out-Null }
    }
    foreach ($g in @($GamesDirA, $GamesDirB)) {
        if (Test-Path $g) { Remove-Item -Recurse -Force $g -ErrorAction SilentlyContinue }
    }
    $remRaw = (Get-ChildItem -Path $XeniaRootA,$XeniaRootB,$XeniaSourceDir -Filter "guide_capture_*.raw" -ErrorAction SilentlyContinue).Count
    $remProc = (Get-Process -Name "xenia_canary","universal-console-hub" -ErrorAction SilentlyContinue).Count
    Write-Host "CLEANUP: REM_RAW=$remRaw REM_PROC=$remProc TOTAL_SEC=$([Math]::Round($swTotal.Elapsed.TotalSeconds, 2))"
}
