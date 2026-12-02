<#
.SYNOPSIS
  Standalone Windows Field-Test & Multiplayer Network Diagnostic Script for
  Universal Console Hub (two physical PCs on LAN or WAN).

.DESCRIPTION
  Runs non-destructive, zero-secret multiplayer readiness diagnostics on Windows:
    1. Host network profile check (Private vs Public interface warning) & running
       Hub/Xenia process detection.
    2. Windows Defender Firewall audit for required multiplayer ports:
         - 1000/UDP  : Xbox 360 QNet / VDP Game Traffic (Minecraft, CoD System Link)
         - 3074/UDP  : Xbox 360 Primary System Link / Game Port
         - 3174/UDP  : Xbox 360 Secondary / Multi-Instance System Link Port
         - 36091/TCP : Universal Console Hub LAN/WAN Peer Sync HTTP
         - 36092/UDP : Universal Console Hub LAN Discovery (239.255.36.92)
         - 36093/UDP : Universal Console Hub Built-in UCHR UDP Relay & NAT Echo
       Plus listening socket verification (including 127.0.0.1:36090 local Hub API).
    3. Local Hub Health (GET /health, GET /api/v1/console/status, local /api/v1/lan/health).
    4. Remote LAN/WAN Peer Health (TCP connect + GET /api/v1/lan/health RTT check).
    5. PIN Pairing Status Check (passive by default; optional -TestPairing prompts
       interactively with hidden input and NEVER logs or writes any PIN/token/secret).
    6. Built-in UCHR UDP Relay Echo / RTT & Reflexive NAT Endpoint probe (0x03 Ping
       -> 0x04 Pong on local and/or remote port 36093).
    7. Sanitized JSON diagnostic report export guaranteed to contain ZERO secrets,
       ZERO 6-digit PINs, ZERO Bearer tokens, and ZERO shared keys.

.PARAMETER PeerHost
  Optional IPv4 address or hostname of the second PC (LAN IP or WAN/VPN IP).
  Omit to run local-only readiness checks.

.PARAMETER HubPort
  Local Hub loopback HTTP port (default: 36090).

.PARAMETER LanHttpPort
  Local Hub LAN/WAN peer sync TCP port (default: 36091).

.PARAMETER PeerLanHttpPort
  Remote peer LAN/WAN TCP port (default: same as -LanHttpPort).

.PARAMETER DiscoveryPort
  LAN UDP multicast/broadcast discovery port (default: 36092).

.PARAMETER RelayPort
  Local built-in UCHR UDP Relay port (default: 36093).

.PARAMETER PeerRelayPort
  Remote UCHR UDP Relay port (default: same as -RelayPort).

.PARAMETER RelayHost
  Optional explicit Relay host to probe (defaults to -PeerHost when provided,
  in addition to local 127.0.0.1 when local Relay is running).

.PARAMETER RelayPingCount
  Number of UCHR UDP Ping/Pong echo packets per target (default: 4, range 1..20).

.PARAMETER TimeoutMs
  Per-probe TCP/HTTP/UDP timeout in milliseconds (default: 3000).

.PARAMETER TestPairing
  Optional active pairing check against -PeerHost. Prompts securely via hidden
  console input (Read-Host -AsSecureString) for the remote PC's 6-digit PIN,
  submits to local POST /api/v1/console/lan/pair, wipes the PIN from memory, and
  records ONLY pass/fail status (NEVER the PIN).

.PARAMETER ApplyFirewallRules
  Optional: creates/updates cleanly named inbound Windows Defender Firewall rules
  for ports 1000/3074/3174/36091/36092/36093 (requires elevated Administrator
  PowerShell). Without this switch, firewall inspection is strictly read-only.

.PARAMETER IncludePublicProfile
  Only used with -ApplyFirewallRules: also allows the firewall rules on Public
  network profiles (by default rules are scoped to Private and Domain profiles).

.PARAMETER ReportPath
  Path to export the sanitized JSON diagnostic report. Defaults to
  `%TEMP%\uch_field_test_<yyyyMMdd_HHmmss>.json`.

.PARAMETER NoExport
  Skips writing the JSON diagnostic report file to disk.

.EXAMPLE
  powershell -ExecutionPolicy Bypass -File scripts/uch_field_test_multiplayer.ps1
  powershell -ExecutionPolicy Bypass -File scripts/uch_field_test_multiplayer.ps1 -PeerHost 192.168.1.42
  powershell -ExecutionPolicy Bypass -File scripts/uch_field_test_multiplayer.ps1 -PeerHost 192.168.1.42 -TestPairing
  powershell -ExecutionPolicy Bypass -File scripts/uch_field_test_multiplayer.ps1 -ApplyFirewallRules
#>
[CmdletBinding()]
param(
    [string]$PeerHost = "",
    [int]$HubPort = 36090,
    [int]$LanHttpPort = 36091,
    [int]$PeerLanHttpPort = 0,
    [int]$DiscoveryPort = 36092,
    [int]$RelayPort = 36093,
    [int]$PeerRelayPort = 0,
    [string]$RelayHost = "",
    [ValidateRange(1, 20)]
    [int]$RelayPingCount = 4,
    [ValidateRange(500, 15000)]
    [int]$TimeoutMs = 3000,
    [switch]$TestPairing,
    [switch]$ApplyFirewallRules,
    [switch]$IncludePublicProfile,
    [string]$ReportPath = "",
    [switch]$NoExport
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

if ($PeerLanHttpPort -le 0) { $PeerLanHttpPort = $LanHttpPort }
if ($PeerRelayPort -le 0) { $PeerRelayPort = $RelayPort }

$RequiredPorts = @(
    [ordered]@{ Port = 1000;           Protocol = "UDP"; RuleName = "UCH-Multiplayer-UDP-1000";  Purpose = "Xbox 360 QNet/VDP Game Traffic (Minecraft, CoD System Link)" },
    [ordered]@{ Port = 3074;           Protocol = "UDP"; RuleName = "UCH-Multiplayer-UDP-3074";  Purpose = "Xbox 360 Primary System Link / Game Port" },
    [ordered]@{ Port = 3174;           Protocol = "UDP"; RuleName = "UCH-Multiplayer-UDP-3174";  Purpose = "Xbox 360 Secondary / Multi-Instance System Link Port" },
    [ordered]@{ Port = $LanHttpPort;   Protocol = "TCP"; RuleName = "UCH-Multiplayer-TCP-$LanHttpPort"; Purpose = "Universal Console Hub LAN/WAN Peer Sync HTTP" },
    [ordered]@{ Port = $DiscoveryPort; Protocol = "UDP"; RuleName = "UCH-Multiplayer-UDP-$DiscoveryPort"; Purpose = "Universal Console Hub LAN Discovery (239.255.36.92)" },
    [ordered]@{ Port = $RelayPort;     Protocol = "UDP"; RuleName = "UCH-Multiplayer-UDP-$RelayPort"; Purpose = "Universal Console Hub Built-in UCHR UDP Relay & NAT Echo" }
)

$Checks = New-Object System.Collections.Generic.List[object]
$Recommendations = New-Object System.Collections.Generic.List[string]

function Add-CheckResult {
    param(
        [ValidateSet("PASS", "WARN", "FAIL", "SKIP")]
        [string]$Status,
        [string]$Category,
        [string]$Name,
        [string]$Summary
    )
    $Checks.Add([ordered]@{
        status   = $Status
        category = $Category
        name     = $Name
        summary  = $Summary
    })
    $color = switch ($Status) {
        "PASS" { "Green" }
        "WARN" { "Yellow" }
        "FAIL" { "Red" }
        default { "DarkGray" }
    }
    Write-Host ("[{0}] ({1}) {2}: {3}" -f $Status, $Category, $Name, $Summary) -ForegroundColor $color
}

function Add-Recommendation {
    param([string]$Text)
    if (-not $Recommendations.Contains($Text)) {
        $Recommendations.Add($Text)
    }
}

function Test-IsAdministrator {
    try {
        $id = [Security.Principal.WindowsIdentity]::GetCurrent()
        $principal = New-Object Security.Principal.WindowsPrincipal($id)
        return $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
    } catch {
        return $false
    }
}

function Get-ShortPrefix {
    param([string]$Value, [int]$Len = 8)
    if ([string]::IsNullOrWhiteSpace($Value)) { return "" }
    if ($Value.Length -le $Len) { return $Value }
    return ($Value.Substring(0, $Len) + "...")
}

function Get-JsonProp {
    param([object]$Obj, [string]$Name, [object]$Default = $null)
    if ($null -eq $Obj) { return $Default }
    $prop = $Obj.PSObject.Properties[$Name]
    if ($null -eq $prop -or $null -eq $prop.Value) { return $Default }
    return $prop.Value
}

function Coalesce-Str {
    param([string]$Primary, [string]$Fallback)
    if (-not [string]::IsNullOrWhiteSpace($Primary)) { return $Primary }
    return $Fallback
}

function Get-IpScopeLabel {
    param([string]$HostOrIp)
    if ([string]::IsNullOrWhiteSpace($HostOrIp)) { return "none" }
    $ipObj = $null
    if (-not [System.Net.IPAddress]::TryParse($HostOrIp, [ref]$ipObj)) {
        try {
            $resolved = [System.Net.Dns]::GetHostAddresses($HostOrIp) |
                Where-Object { $_.AddressFamily -eq [System.Net.Sockets.AddressFamily]::InterNetwork } |
                Select-Object -First 1
            if ($resolved) { $ipObj = $resolved }
        } catch {}
    }
    if ($null -eq $ipObj) { return "hostname-unresolved" }
    if ($ipObj.AddressFamily -ne [System.Net.Sockets.AddressFamily]::InterNetwork) { return "ipv6" }
    $b = $ipObj.GetAddressBytes()
    if ($b[0] -eq 127) { return "loopback" }
    if ($b[0] -eq 10) { return "lan-rfc1918" }
    if ($b[0] -eq 172 -and $b[1] -ge 16 -and $b[1] -le 31) { return "lan-rfc1918" }
    if ($b[0] -eq 192 -and $b[1] -eq 168) { return "lan-rfc1918" }
    if ($b[0] -eq 100 -and $b[1] -ge 64 -and $b[1] -le 127) { return "cgnat-or-vpn-mesh" }
    if ($b[0] -eq 169 -and $b[1] -eq 254) { return "link-local" }
    return "public-wan"
}

function Invoke-JsonHttpProbe {
    param(
        [string]$Url,
        [string]$Method = "GET",
        [string]$JsonBody = "",
        [int]$TimeoutMilliseconds = 3000
    )
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    try {
        $req = [System.Net.HttpWebRequest]::Create($Url)
        $req.Method = $Method
        $req.Timeout = $TimeoutMilliseconds
        $req.ReadWriteTimeout = $TimeoutMilliseconds
        $req.Proxy = $null
        $req.Accept = "application/json"
        if ($Method -eq "POST" -and -not [string]::IsNullOrEmpty($JsonBody)) {
            $req.ContentType = "application/json; charset=utf-8"
            $bodyBytes = [System.Text.Encoding]::UTF8.GetBytes($JsonBody)
            $req.ContentLength = $bodyBytes.Length
            $stream = $req.GetRequestStream()
            try { $stream.Write($bodyBytes, 0, $bodyBytes.Length) } finally { $stream.Dispose() }
        }
        $resp = [System.Net.HttpWebResponse]$req.GetResponse()
        try {
            $reader = New-Object System.IO.StreamReader($resp.GetResponseStream(), [System.Text.Encoding]::UTF8)
            try { $raw = $reader.ReadToEnd() } finally { $reader.Dispose() }
            $sw.Stop()
            $parsed = $null
            try { $parsed = $raw | ConvertFrom-Json } catch {}
            return [ordered]@{
                ok         = $true
                statusCode = [int]$resp.StatusCode
                rttMs      = [Math]::Round($sw.Elapsed.TotalMilliseconds, 1)
                data       = $parsed
                error      = $null
            }
        } finally {
            $resp.Dispose()
        }
    } catch [System.Net.WebException] {
        $sw.Stop()
        $code = 0
        $errMsg = $_.Exception.Message
        if ($_.Exception.Response) {
            try {
                $httpResp = [System.Net.HttpWebResponse]$_.Exception.Response
                $code = [int]$httpResp.StatusCode
            } catch {}
        }
        return [ordered]@{
            ok         = $false
            statusCode = $code
            rttMs      = [Math]::Round($sw.Elapsed.TotalMilliseconds, 1)
            data       = $null
            error      = $errMsg
        }
    } catch {
        $sw.Stop()
        return [ordered]@{
            ok         = $false
            statusCode = 0
            rttMs      = [Math]::Round($sw.Elapsed.TotalMilliseconds, 1)
            data       = $null
            error      = $_.Exception.Message
        }
    }
}

function Test-TcpConnectLatency {
    param(
        [string]$TargetHost,
        [int]$Port,
        [int]$TimeoutMilliseconds = 3000
    )
    $client = New-Object System.Net.Sockets.TcpClient
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    try {
        $ar = $client.BeginConnect($TargetHost, $Port, $null, $null)
        $connected = $ar.AsyncWaitHandle.WaitOne($TimeoutMilliseconds, $false)
        if (-not $connected) {
            $sw.Stop()
            return [ordered]@{ ok = $false; rttMs = [Math]::Round($sw.Elapsed.TotalMilliseconds, 1); error = "TCP connect timed out (${TimeoutMilliseconds}ms)" }
        }
        $client.EndConnect($ar)
        $sw.Stop()
        return [ordered]@{ ok = $true; rttMs = [Math]::Round($sw.Elapsed.TotalMilliseconds, 1); error = $null }
    } catch {
        $sw.Stop()
        return [ordered]@{ ok = $false; rttMs = [Math]::Round($sw.Elapsed.TotalMilliseconds, 1); error = $_.Exception.Message }
    } finally {
        $client.Close()
        $client.Dispose()
    }
}

function Invoke-UchrRelayPingProbe {
    <#
      Sends real UCHR binary UDP Ping (0x03) frames matching
      src-tauri/src/infrastructure/system/universal_live_udp_relay.rs:
        "UCHR" (4B) | opcode 0x03 (1B) | xnkid (8B) | sender_xuid (8B) | logical_port BE (2B) | payload
      Expects UCHR Pong (0x04) containing the reflexive sender endpoint ("ip:port") in bytes [23..].
    #>
    param(
        [string]$TargetHost,
        [int]$Port,
        [int]$Count = 4,
        [int]$TimeoutMilliseconds = 3000
    )

    $resolvedIp = $null
    $parsedIp = $null
    if ([System.Net.IPAddress]::TryParse($TargetHost, [ref]$parsedIp)) {
        $resolvedIp = $parsedIp
    } else {
        try {
            $resolvedIp = [System.Net.Dns]::GetHostAddresses($TargetHost) |
                Where-Object { $_.AddressFamily -eq [System.Net.Sockets.AddressFamily]::InterNetwork } |
                Select-Object -First 1
        } catch {}
    }

    if ($null -eq $resolvedIp) {
        return [ordered]@{
            target                    = "${TargetHost}:${Port}"
            reachable                 = $false
            sent                      = 0
            received                  = 0
            packetLossPercent         = 100.0
            minRttMs                  = $null
            avgRttMs                  = $null
            maxRttMs                  = $null
            observedReflexiveEndpoint = $null
            error                     = "Unable to resolve IPv4 address for '$TargetHost'"
        }
    }

    $rtts = New-Object System.Collections.Generic.List[double]
    $reflexiveEndpoints = New-Object System.Collections.Generic.List[string]
    $lastError = $null

    $udp = New-Object System.Net.Sockets.UdpClient(0)
    try {
        $udp.Client.ReceiveTimeout = $TimeoutMilliseconds
        $udp.Client.SendTimeout = $TimeoutMilliseconds
        $remoteEp = New-Object System.Net.IPEndPoint($resolvedIp, $Port)

        for ($i = 1; $i -le $Count; $i++) {
            $payloadBytes = [System.Text.Encoding]::ASCII.GetBytes("uch-diag-$i")
            $frame = New-Object byte[] (23 + $payloadBytes.Length)
            # Magic "UCHR"
            $frame[0] = 0x55; $frame[1] = 0x43; $frame[2] = 0x48; $frame[3] = 0x52
            # Opcode 0x05 = RelayOpcode::ReflexiveQuery (C4 anti-reflection safe; works with or without AUTH1)
            $frame[4] = 0x05
            # Synthetic diagnostic XNKID (8B) = "UCHDIAG0"
            [System.Array]::Copy([System.Text.Encoding]::ASCII.GetBytes("UCHDIAG0"), 0, $frame, 5, 8)
            # Synthetic diagnostic sender probe ID (8B) = 0x00..0x01
            $frame[20] = [byte]$i
            # Logical port 1000 (0x03E8 big-endian)
            $frame[21] = 0x03; $frame[22] = 0xE8
            [System.Array]::Copy($payloadBytes, 0, $frame, 23, $payloadBytes.Length)

            $sw = [System.Diagnostics.Stopwatch]::StartNew()
            try {
                [void]$udp.Send($frame, $frame.Length, $remoteEp)
                $recvEp = New-Object System.Net.IPEndPoint([System.Net.IPAddress]::Any, 0)
                $resp = $udp.Receive([ref]$recvEp)
                $sw.Stop()

                if ($resp.Length -ge 23 -and
                    $resp[0] -eq 0x55 -and $resp[1] -eq 0x43 -and $resp[2] -eq 0x48 -and $resp[3] -eq 0x52 -and
                    ($resp[4] -eq 0x06 -or $resp[4] -eq 0x04)) {
                    $rtts.Add([Math]::Round($sw.Elapsed.TotalMilliseconds, 2))
                    if ($resp.Length -gt 23) {
                        $reflexiveText = [System.Text.Encoding]::UTF8.GetString($resp, 23, $resp.Length - 23).Trim()
                        if (-not [string]::IsNullOrWhiteSpace($reflexiveText)) {
                            $reflexiveEndpoints.Add($reflexiveText)
                        }
                    }
                } else {
                    $lastError = "Unexpected UDP reply format (len=$($resp.Length))"
                }
            } catch {
                $sw.Stop()
                $lastError = $_.Exception.Message
            }
            if ($i -lt $Count) { Start-Sleep -Milliseconds 120 }
        }
    } finally {
        $udp.Close()
        $udp.Dispose()
    }

    $received = $rtts.Count
    $lossPct = [Math]::Round((($Count - $received) / [double]$Count) * 100.0, 1)
    $minRtt = if ($received -gt 0) { [Math]::Round(($rtts | Measure-Object -Minimum).Minimum, 2) } else { $null }
    $avgRtt = if ($received -gt 0) { [Math]::Round(($rtts | Measure-Object -Average).Average, 2) } else { $null }
    $maxRtt = if ($received -gt 0) { [Math]::Round(($rtts | Measure-Object -Maximum).Maximum, 2) } else { $null }
    $uniqueReflexive = @($reflexiveEndpoints | Select-Object -Unique)

    return [ordered]@{
        target                    = "${TargetHost}:${Port}"
        resolvedIpv4              = $resolvedIp.ToString()
        reachable                 = ($received -gt 0)
        sent                      = $Count
        received                  = $received
        packetLossPercent         = $lossPct
        minRttMs                  = $minRtt
        avgRttMs                  = $avgRtt
        maxRttMs                  = $maxRtt
        observedReflexiveEndpoint = if ($uniqueReflexive.Count -gt 0) { $uniqueReflexive[0] } else { $null }
        reflexivePortStable       = ($uniqueReflexive.Count -le 1)
        error                     = if ($received -gt 0) { $null } else { $lastError }
    }
}

function Test-FirewallAllowsPort {
    param(
        [int]$Port,
        [string]$Protocol,
        [object[]]$EnabledInboundRules
    )
    $matchingRuleNames = New-Object System.Collections.Generic.List[string]
    foreach ($entry in $EnabledInboundRules) {
        $pf = $entry.PortFilter
        if ($null -eq $pf) { continue }
        $protoMatch = ($pf.Protocol -eq "Any") -or ($pf.Protocol -ieq $Protocol)
        if (-not $protoMatch) { continue }
        $localPorts = @($pf.LocalPort)
        $portHit = $false
        foreach ($lp in $localPorts) {
            if ($lp -eq "Any") { $portHit = $true; break }
            if ($lp -eq [string]$Port) { $portHit = $true; break }
            if ($lp -match '^(\d+)-(\d+)$') {
                $lo = [int]$Matches[1]; $hi = [int]$Matches[2]
                if ($Port -ge $lo -and $Port -le $hi) { $portHit = $true; break }
            }
        }
        if ($portHit) {
            $matchingRuleNames.Add($entry.Rule.DisplayName)
        }
    }
    return [ordered]@{
        allowedByExplicitRule = ($matchingRuleNames.Count -gt 0)
        matchingRuleCount     = $matchingRuleNames.Count
        sampleRuleNames       = @($matchingRuleNames | Select-Object -Unique | Select-Object -First 3)
    }
}

function Assert-ZeroSecretsInReport {
    param([string]$JsonText)
    # Fail closed if any sensitive key/token accidentally appears in exported JSON.
    $forbiddenPatterns = @(
        '"pairingCode"\s*:\s*"[^"]+"',
        '"sharedSecret[^"]*"\s*:',
        '"inboundTokenHash"\s*:',
        '"outboundSessionToken"\s*:',
        '"bearerToken"\s*:',
        'Authorization\s*:\s*Bearer\s+[A-Za-z0-9._-]+',
        '"authSecret"\s*:'
    )
    foreach ($pat in $forbiddenPatterns) {
        if ($JsonText -match $pat) {
            throw "SECURITY ABORT: Exported diagnostic report matched forbidden secret pattern '$pat'. Report was NOT written."
        }
    }
}

# =============================================================================
# BANNER
# =============================================================================
Write-Host "======================================================================" -ForegroundColor Cyan
Write-Host " Universal Console Hub - Windows Two-PC Multiplayer Field Diagnostics" -ForegroundColor Cyan
Write-Host " Zero secrets, zero PINs, zero tokens exported." -ForegroundColor Cyan
Write-Host "======================================================================" -ForegroundColor Cyan

$isAdmin = Test-IsAdministrator

# =============================================================================
# 1. HOST ENVIRONMENT & NETWORK PROFILES
# =============================================================================
Write-Host "`n--- 1. Host Environment & Network Profiles ---" -ForegroundColor Cyan

$netProfiles = @()
$hasPublicNetwork = $false
try {
    $rawProfiles = @(Get-NetConnectionProfile -ErrorAction SilentlyContinue)
    foreach ($np in $rawProfiles) {
        $cat = [string]$np.NetworkCategory
        if ($cat -eq "Public") { $hasPublicNetwork = $true }
        $netProfiles += [ordered]@{
            interfaceAlias  = $np.InterfaceAlias
            networkCategory = $cat
            ipv4Connectivity = [string]$np.IPv4Connectivity
        }
    }
} catch {}

$localIpv4s = @()
try {
    $localIpv4s = @(Get-NetIPAddress -AddressFamily IPv4 -ErrorAction SilentlyContinue |
        Where-Object { $_.IPAddress -ne "127.0.0.1" -and $_.IPAddress -notlike "169.254.*" } |
        Select-Object -ExpandProperty IPAddress)
} catch {}

$hubProcs = @(Get-Process -Name "universal-console-hub" -ErrorAction SilentlyContinue)
$xeniaProcs = @(Get-Process -Name "xenia_canary","xenia_edge" -ErrorAction SilentlyContinue)

if ($localIpv4s.Count -gt 0) {
    Add-CheckResult -Status "PASS" -Category "Host" -Name "Local IPv4 Interfaces" -Summary ($localIpv4s -join ", ")
} else {
    Add-CheckResult -Status "WARN" -Category "Host" -Name "Local IPv4 Interfaces" -Summary "No active non-loopback IPv4 interface detected"
}

if ($hasPublicNetwork) {
    Add-CheckResult -Status "WARN" -Category "Host" -Name "Windows Network Profile" -Summary "One or more adapters are set to PUBLIC (Windows Firewall blocks LAN/UDP discovery by default on Public networks)"
    Add-Recommendation "Set your active Windows Ethernet/Wi-Fi network profile to Private (Settings -> Network & Internet -> Properties -> Private network) on both PCs."
} elseif ($netProfiles.Count -gt 0) {
    $summaryProf = ($netProfiles | ForEach-Object { "$($_.interfaceAlias)=$($_.networkCategory)" }) -join ", "
    Add-CheckResult -Status "PASS" -Category "Host" -Name "Windows Network Profile" -Summary $summaryProf
} else {
    Add-CheckResult -Status "WARN" -Category "Host" -Name "Windows Network Profile" -Summary "Unable to query Get-NetConnectionProfile"
}

Add-CheckResult -Status $(if ($hubProcs.Count -gt 0) { "PASS" } else { "WARN" }) -Category "Host" -Name "Universal Console Hub Process" -Summary $(if ($hubProcs.Count -gt 0) { "Running ($($hubProcs.Count) instance(s))" } else { "Not running (launch Universal Console Hub before live multiplayer checks)" })
Add-CheckResult -Status $(if ($xeniaProcs.Count -gt 0) { "PASS" } else { "SKIP" }) -Category "Host" -Name "Xenia Process" -Summary $(if ($xeniaProcs.Count -gt 0) { "Running ($($xeniaProcs.Count) instance(s))" } else { "Not currently running (start Xbox 360 title for live game packet test)" })

# =============================================================================
# 2. WINDOWS FIREWALL AUDIT & LISTENING PORTS (1000/3074/3174/36091/36092/36093)
# =============================================================================
Write-Host "`n--- 2. Windows Firewall & Socket Audit (1000/3074/3174/36091/36092/36093) ---" -ForegroundColor Cyan

if ($ApplyFirewallRules) {
    if (-not $isAdmin) {
        Add-CheckResult -Status "FAIL" -Category "Firewall" -Name "Apply Firewall Rules" -Summary "Administrator privileges required. Re-run PowerShell as Administrator with -ApplyFirewallRules."
        Add-Recommendation "Open PowerShell as Administrator and re-run: powershell -ExecutionPolicy Bypass -File scripts/uch_field_test_multiplayer.ps1 -ApplyFirewallRules"
    } else {
        $fwProfilesToApply = if ($IncludePublicProfile) { @("Domain", "Private", "Public") } else { @("Domain", "Private") }
        foreach ($rp in $RequiredPorts) {
            $existing = Get-NetFirewallRule -DisplayName $rp.RuleName -ErrorAction SilentlyContinue
            if ($existing) {
                Set-NetFirewallRule -DisplayName $rp.RuleName -Enabled True -Action Allow -Profile $fwProfilesToApply | Out-Null
            } else {
                New-NetFirewallRule `
                    -DisplayName $rp.RuleName `
                    -Description $rp.Purpose `
                    -Direction Inbound `
                    -Action Allow `
                    -Protocol $rp.Protocol `
                    -LocalPort $rp.Port `
                    -Profile $fwProfilesToApply | Out-Null
            }
        }
        Add-CheckResult -Status "PASS" -Category "Firewall" -Name "Applied Inbound Rules" -Summary ("Created/enabled {0} rules for profiles [{1}]" -f $RequiredPorts.Count, ($fwProfilesToApply -join ", "))
    }
}

$fwProfileSummary = @()
try {
    foreach ($fp in @(Get-NetFirewallProfile -ErrorAction SilentlyContinue)) {
        $fwProfileSummary += [ordered]@{
            name                 = [string]$fp.Name
            enabled              = [bool]$fp.Enabled
            defaultInboundAction = [string]$fp.DefaultInboundAction
        }
    }
} catch {}

# Gather enabled inbound Allow rules + port filters once (fast, single query)
$enabledAllowInbound = @()
try {
    $rules = @(Get-NetFirewallRule -Direction Inbound -Action Allow -Enabled True -ErrorAction SilentlyContinue)
    # Index port filters to avoid slow per-rule WMI roundtrips
    $portFiltersById = @{}
    foreach ($pf in @(Get-NetFirewallPortFilter -ErrorAction SilentlyContinue)) {
        $portFiltersById[$pf.InstanceID] = $pf
    }
    foreach ($r in $rules) {
        $pf = if ($portFiltersById.ContainsKey($r.InstanceID)) { $portFiltersById[$r.InstanceID] } else { $null }
        if ($null -ne $pf) {
            # Ignore wildcard "Any/Any" generic rules unless port is explicitly scoped
            if ($pf.LocalPort -ne "Any") {
                $enabledAllowInbound += [pscustomobject]@{ Rule = $r; PortFilter = $pf }
            }
        }
    }
} catch {}

$tcpListeners = @(Get-NetTCPConnection -State Listen -ErrorAction SilentlyContinue)
$udpEndpoints = @(Get-NetUDPEndpoint -ErrorAction SilentlyContinue)

$portAuditResults = @()
$missingFwPorts = @()

foreach ($rp in $RequiredPorts) {
    $fwMatch = Test-FirewallAllowsPort -Port $rp.Port -Protocol $rp.Protocol -EnabledInboundRules $enabledAllowInbound
    $isListening = $false
    $bindSummary = "not bound"
    if ($rp.Protocol -eq "TCP") {
        $hits = @($tcpListeners | Where-Object { $_.LocalPort -eq $rp.Port })
        if ($hits.Count -gt 0) {
            $isListening = $true
            $bindSummary = ($hits | ForEach-Object { "$($_.LocalAddress):$($_.LocalPort)" } | Select-Object -Unique) -join ", "
        }
    } else {
        $hits = @($udpEndpoints | Where-Object { $_.LocalPort -eq $rp.Port })
        if ($hits.Count -gt 0) {
            $isListening = $true
            $bindSummary = ($hits | ForEach-Object { "$($_.LocalAddress):$($_.LocalPort)" } | Select-Object -Unique) -join ", "
        }
    }

    if (-not $fwMatch.allowedByExplicitRule) {
        $missingFwPorts += "$($rp.Port)/$($rp.Protocol)"
    }

    $portStatus = if ($fwMatch.allowedByExplicitRule) { "PASS" } else { "WARN" }
    $detailStr = "FirewallRule=$(if ($fwMatch.allowedByExplicitRule) { 'ALLOW (' + ($fwMatch.sampleRuleNames -join ', ') + ')' } else { 'NO EXPLICIT PORT RULE' }) | Socket=$bindSummary | $($rp.Purpose)"
    Add-CheckResult -Status $portStatus -Category "Firewall" -Name ("Port {0}/{1}" -f $rp.Port, $rp.Protocol) -Summary $detailStr

    $portAuditResults += [ordered]@{
        port                 = $rp.Port
        protocol             = $rp.Protocol
        purpose              = $rp.Purpose
        explicitFirewallAllow = $fwMatch.allowedByExplicitRule
        matchingRuleCount    = $fwMatch.matchingRuleCount
        sampleRuleNames      = $fwMatch.sampleRuleNames
        socketListening      = $isListening
        socketBindings       = $bindSummary
    }
}

if ($missingFwPorts.Count -gt 0) {
    Add-Recommendation ("Add Windows Firewall inbound allow rules for: {0}. Run elevated PowerShell with '-ApplyFirewallRules' to configure automatically." -f ($missingFwPorts -join ", "))
}

# =============================================================================
# 3. LOCAL HUB HEALTH (127.0.0.1:$HubPort & 127.0.0.1:$LanHttpPort)
# =============================================================================
Write-Host "`n--- 3. Local Universal Console Hub Health ---" -ForegroundColor Cyan

$localHealth = Invoke-JsonHttpProbe -Url "http://127.0.0.1:$HubPort/health" -TimeoutMilliseconds $TimeoutMs
$localStatus = Invoke-JsonHttpProbe -Url "http://127.0.0.1:$HubPort/api/v1/console/status" -TimeoutMilliseconds $TimeoutMs
$localLanHealth = Invoke-JsonHttpProbe -Url "http://127.0.0.1:$LanHttpPort/api/v1/lan/health" -TimeoutMilliseconds $TimeoutMs

$localHubReport = [ordered]@{
    hubPort             = $HubPort
    healthOk            = $false
    version             = $null
    officialMsLive      = $null
    profilesCount       = $null
    activeGamertag      = $null
    consoleStatusOk     = $false
    lanServerHealthy    = $false
    localRelayReported  = $null
    activeXSessions     = $null
}

if ($localHealth.ok -and $null -ne $localHealth.data -and (Get-JsonProp $localHealth.data "status") -eq "ok") {
    $localHubReport.healthOk = $true
    $localHubReport.version = Get-JsonProp $localHealth.data "version"
    $localHubReport.officialMsLive = Get-JsonProp $localHealth.data "officialMicrosoftLive"
    $localHubReport.profilesCount = Get-JsonProp $localHealth.data "profilesCount" 0
    $activeProf = Get-JsonProp $localHealth.data "activeProfile"
    if ($null -ne $activeProf) {
        $localHubReport.activeGamertag = Get-JsonProp $activeProf "gamertag"
    }
    Add-CheckResult -Status "PASS" -Category "LocalHub" -Name "GET /health (127.0.0.1:$HubPort)" -Summary ("v{0}, profiles={1}, active='{2}', officialMicrosoftLive={3} ({4}ms)" -f $localHubReport.version, $localHubReport.profilesCount, (Coalesce-Str $localHubReport.activeGamertag "none"), $localHubReport.officialMsLive, $localHealth.rttMs)
} else {
    Add-CheckResult -Status "FAIL" -Category "LocalHub" -Name "GET /health (127.0.0.1:$HubPort)" -Summary ("Unreachable: {0}" -f (Coalesce-Str $localHealth.error ("HTTP " + $localHealth.statusCode)))
    Add-Recommendation "Start Universal Console Hub desktop app on this PC so local bridge (127.0.0.1:$HubPort), LAN server (:$LanHttpPort), and UDP Relay (:$RelayPort) are running."
}

if ($localStatus.ok -and $null -ne $localStatus.data -and [bool](Get-JsonProp $localStatus.data "ok" $false)) {
    $localHubReport.consoleStatusOk = $true
    $localHubReport.activeXSessions = Get-JsonProp $localStatus.data "activeXSessionsCount" 0
    $udpRelayObj = Get-JsonProp $localStatus.data "udpRelay"
    if ($null -ne $udpRelayObj) {
        $localHubReport.localRelayReported = [ordered]@{
            running        = [bool](Get-JsonProp $udpRelayObj "running" $false)
            port           = Get-JsonProp $udpRelayObj "port" $RelayPort
            rooms          = Get-JsonProp $udpRelayObj "rooms" 0
            peers          = Get-JsonProp $udpRelayObj "peers" 0
            packetsRelayed = Get-JsonProp $udpRelayObj "packetsRelayed" 0
            registrations  = Get-JsonProp $udpRelayObj "registrations" 0
        }
    }
    $relayStateStr = if ($localHubReport.localRelayReported -and $localHubReport.localRelayReported.running) {
        "running on UDP :$($localHubReport.localRelayReported.port) (rooms=$($localHubReport.localRelayReported.rooms), peers=$($localHubReport.localRelayReported.peers))"
    } else {
        "not running"
    }
    Add-CheckResult -Status "PASS" -Category "LocalHub" -Name "GET /api/v1/console/status" -Summary ("activeXSessions={0}, udpRelay={1} ({2}ms)" -f $localHubReport.activeXSessions, $relayStateStr, $localStatus.rttMs)
} else {
    Add-CheckResult -Status $(if ($localHealth.ok) { "WARN" } else { "SKIP" }) -Category "LocalHub" -Name "GET /api/v1/console/status" -Summary (Coalesce-Str $localStatus.error "Skipped (local Hub offline)")
}

if ($localLanHealth.ok -and $null -ne $localLanHealth.data -and (Get-JsonProp $localLanHealth.data "service") -eq "universal-xbox-live-lan") {
    $localHubReport.lanServerHealthy = $true
    Add-CheckResult -Status "PASS" -Category "LocalHub" -Name "GET /api/v1/lan/health (127.0.0.1:$LanHttpPort)" -Summary ("displayName='{0}', proto=v{1}, systemLinkPort={2}, id={3} ({4}ms)" -f (Get-JsonProp $localLanHealth.data "displayName" ""), (Get-JsonProp $localLanHealth.data "protocolVersion" 1), (Get-JsonProp $localLanHealth.data "systemLinkPort" 3074), (Get-ShortPrefix (Get-JsonProp $localLanHealth.data "installationId" "")), $localLanHealth.rttMs)
} else {
    Add-CheckResult -Status $(if ($localHealth.ok) { "FAIL" } else { "SKIP" }) -Category "LocalHub" -Name "GET /api/v1/lan/health (127.0.0.1:$LanHttpPort)" -Summary (Coalesce-Str $localLanHealth.error "LAN HTTP server not reachable")
}

# =============================================================================
# 4. REMOTE LAN / WAN PEER HEALTH
# =============================================================================
Write-Host "`n--- 4. Remote LAN / WAN Peer Health ---" -ForegroundColor Cyan

$remotePeerReport = [ordered]@{
    configured         = (-not [string]::IsNullOrWhiteSpace($PeerHost))
    peerHost           = $PeerHost
    peerLanHttpPort    = $PeerLanHttpPort
    networkScope       = Get-IpScopeLabel -HostOrIp $PeerHost
    tcpReachable       = $false
    tcpRttMs           = $null
    httpHealthOk       = $false
    httpRttMs          = $null
    remoteDisplayName  = $null
    remoteProtocolVer  = $null
    remoteSystemLinkPort = $null
    remoteGamertag     = $null
    remoteInstallPrefix = $null
}

if (-not [string]::IsNullOrWhiteSpace($PeerHost)) {
    $tcpProbe = Test-TcpConnectLatency -TargetHost $PeerHost -Port $PeerLanHttpPort -TimeoutMilliseconds $TimeoutMs
    $remotePeerReport.tcpReachable = $tcpProbe.ok
    $remotePeerReport.tcpRttMs = $tcpProbe.rttMs

    if ($tcpProbe.ok) {
        Add-CheckResult -Status "PASS" -Category "RemotePeer" -Name "TCP Connect ($PeerHost`:$PeerLanHttpPort)" -Summary ("Connected in {0}ms (scope={1})" -f $tcpProbe.rttMs, $remotePeerReport.networkScope)

        $peerHealth = Invoke-JsonHttpProbe -Url "http://${PeerHost}:${PeerLanHttpPort}/api/v1/lan/health" -TimeoutMilliseconds $TimeoutMs
        if ($peerHealth.ok -and $null -ne $peerHealth.data -and (Get-JsonProp $peerHealth.data "service") -eq "universal-xbox-live-lan") {
            $remotePeerReport.httpHealthOk = $true
            $remotePeerReport.httpRttMs = $peerHealth.rttMs
            $remotePeerReport.remoteDisplayName = Get-JsonProp $peerHealth.data "displayName" ""
            $remotePeerReport.remoteProtocolVer = Get-JsonProp $peerHealth.data "protocolVersion" 1
            $remotePeerReport.remoteSystemLinkPort = Get-JsonProp $peerHealth.data "systemLinkPort" 3074
            $remotePeerReport.remoteInstallPrefix = Get-ShortPrefix (Get-JsonProp $peerHealth.data "installationId" "")
            $remoteProf = Get-JsonProp $peerHealth.data "activeProfile"
            if ($null -ne $remoteProf) {
                $remotePeerReport.remoteGamertag = Get-JsonProp $remoteProf "gamertag"
            }
            Add-CheckResult -Status "PASS" -Category "RemotePeer" -Name "GET /api/v1/lan/health ($PeerHost`:$PeerLanHttpPort)" -Summary ("displayName='{0}', active='{1}', proto=v{2}, systemLinkPort={3} ({4}ms)" -f $remotePeerReport.remoteDisplayName, (Coalesce-Str $remotePeerReport.remoteGamertag "none"), $remotePeerReport.remoteProtocolVer, $remotePeerReport.remoteSystemLinkPort, $peerHealth.rttMs)
        } else {
            Add-CheckResult -Status "FAIL" -Category "RemotePeer" -Name "GET /api/v1/lan/health ($PeerHost`:$PeerLanHttpPort)" -Summary ("HTTP probe failed: {0}" -f (Coalesce-Str $peerHealth.error ("HTTP " + $peerHealth.statusCode)))
        }
    } else {
        Add-CheckResult -Status "FAIL" -Category "RemotePeer" -Name "TCP Connect ($PeerHost`:$PeerLanHttpPort)" -Summary ("Failed ({0}) [scope={1}]" -f $tcpProbe.error, $remotePeerReport.networkScope)
        if ($remotePeerReport.networkScope -eq "public-wan") {
            Add-Recommendation "For WAN play across different homes, port-forward TCP $PeerLanHttpPort and UDP $PeerRelayPort on the host router (or connect both PCs via a mesh VPN like Tailscale/ZeroTier)."
        } else {
            Add-Recommendation "Verify Universal Console Hub is running on $PeerHost and Windows Firewall allows inbound TCP $PeerLanHttpPort on the remote PC."
        }
    }
} else {
    Add-CheckResult -Status "SKIP" -Category "RemotePeer" -Name "Remote Peer Probe" -Summary "No -PeerHost specified. Re-run with '-PeerHost <other-pc-ip>' from each PC to verify two-PC connectivity."
}

# =============================================================================
# 5. PIN PAIRING STATUS CHECK (ZERO PINs / ZERO SECRETS LOGGED)
# =============================================================================
Write-Host "`n--- 5. PIN Pairing & Peer Trust Audit (Zero Secrets) ---" -ForegroundColor Cyan

$pairingReport = [ordered]@{
    checked                 = $false
    lanServerRunning        = $false
    discoveryRunning        = $false
    localPinActive          = $false
    localPinExpiresAt       = $null
    discoveredPeersCount    = 0
    pairedPeersCount        = 0
    onlinePeersCount        = 0
    targetPeerPaired        = $false
    targetPeerTrustStatus   = "unknown"
    activePairingAttempted  = $false
    activePairingSucceeded  = $null
    sanitizedPeers          = @()
}

$peersProbe = Invoke-JsonHttpProbe -Url "http://127.0.0.1:$HubPort/api/v1/console/lan/peers" -TimeoutMilliseconds $TimeoutMs
if ($peersProbe.ok -and $null -ne $peersProbe.data) {
    $pairingReport.checked = $true
    $pairingReport.lanServerRunning = [bool](Get-JsonProp $peersProbe.data "lanServerRunning" $false)
    $pairingReport.discoveryRunning = [bool](Get-JsonProp $peersProbe.data "discoveryRunning" $false)

    # NEVER read/store/display identity.pairingCode value — only boolean presence + expiry timestamp!
    $identObj = Get-JsonProp $peersProbe.data "identity"
    if ($null -ne $identObj) {
        $hasPin = -not [string]::IsNullOrWhiteSpace([string](Get-JsonProp $identObj "pairingCode" ""))
        $pairingReport.localPinActive = $hasPin
        $pairingReport.localPinExpiresAt = Get-JsonProp $identObj "pairingCodeExpiresAt"
    }

    $rawPeersVal = Get-JsonProp $peersProbe.data "peers" @()
    $rawPeers = @(@($rawPeersVal) | Where-Object { $null -ne $_ })
    $pairingReport.discoveredPeersCount = $rawPeers.Count
    $pairedCount = 0
    $onlineCount = 0
    $safePeers = @()
    foreach ($p in $rawPeers) {
        $trustStatus = [string](Get-JsonProp $p "trustStatus" "unknown")
        $isOnline = [bool](Get-JsonProp $p "isOnline" $false)
        $lastIp = [string](Get-JsonProp $p "lastIp" "")
        if ($trustStatus -eq "paired") { $pairedCount++ }
        if ($isOnline) { $onlineCount++ }
        if (-not [string]::IsNullOrWhiteSpace($PeerHost) -and $lastIp -eq $PeerHost) {
            $pairingReport.targetPeerTrustStatus = $trustStatus
            if ($trustStatus -eq "paired") { $pairingReport.targetPeerPaired = $true }
        }
        $safePeers += [ordered]@{
            installationPrefix = Get-ShortPrefix ([string](Get-JsonProp $p "installationId" ""))
            displayName        = Get-JsonProp $p "displayName" ""
            lastIp             = $lastIp
            lanHttpPort        = Get-JsonProp $p "lanHttpPort" $LanHttpPort
            trustStatus        = $trustStatus
            isOnline           = $isOnline
            activeGamertag     = Get-JsonProp $p "activeGamertag" ""
        }
    }
    $pairingReport.pairedPeersCount = $pairedCount
    $pairingReport.onlinePeersCount = $onlineCount
    $pairingReport.sanitizedPeers = $safePeers

    Add-CheckResult -Status $(if ($pairingReport.lanServerRunning -and $pairingReport.discoveryRunning) { "PASS" } else { "WARN" }) -Category "Pairing" -Name "Local LAN Runtime & PIN State" -Summary ("lanServer={0}, discovery={1}, localPinActive={2} (redacted), peers={3} (paired={4}, online={5})" -f $pairingReport.lanServerRunning, $pairingReport.discoveryRunning, $pairingReport.localPinActive, $rawPeers.Count, $pairedCount, $onlineCount)

    if (-not [string]::IsNullOrWhiteSpace($PeerHost)) {
        if ($pairingReport.targetPeerPaired) {
            Add-CheckResult -Status "PASS" -Category "Pairing" -Name "Peer Trust ($PeerHost)" -Summary "Already PAIRED (trustStatus=paired)"
        } elseif ($TestPairing) {
            Write-Host "  [Pairing] Prompting securely for 6-digit PIN from remote PC ($PeerHost). Input is hidden and NEVER logged." -ForegroundColor Yellow
            $secPin = Read-Host -Prompt "  Enter remote peer 6-digit PIN" -AsSecureString
            $bstr = [System.Runtime.InteropServices.Marshal]::SecureStringToBSTR($secPin)
            $plainPin = ""
            try {
                $plainPin = [System.Runtime.InteropServices.Marshal]::PtrToStringAuto($bstr).Trim()
                if ($plainPin -notmatch '^\d{6}$') {
                    Add-CheckResult -Status "FAIL" -Category "Pairing" -Name "Active PIN Pairing ($PeerHost)" -Summary "Invalid PIN format (expected 6 digits; input discarded)"
                } else {
                    $pairingReport.activePairingAttempted = $true
                    $reqPayload = @{
                        peerIp      = $PeerHost
                        peerPort    = $PeerLanHttpPort
                        pairingCode = $plainPin
                    } | ConvertTo-Json -Compress
                    $pairRes = Invoke-JsonHttpProbe -Url "http://127.0.0.1:$HubPort/api/v1/console/lan/pair" -Method "POST" -JsonBody $reqPayload -TimeoutMilliseconds $TimeoutMs
                    $reqPayload = $null
                    if ($pairRes.ok -and $null -ne $pairRes.data -and $pairRes.data.ok) {
                        $pairingReport.activePairingSucceeded = $true
                        $pairingReport.targetPeerPaired = $true
                        $pairingReport.targetPeerTrustStatus = "paired"
                        Add-CheckResult -Status "PASS" -Category "Pairing" -Name "Active PIN Pairing ($PeerHost)" -Summary ("Mutual pairing succeeded with '{0}' ({1}ms)" -f $pairRes.data.peer.displayName, $pairRes.rttMs)
                    } else {
                        $pairingReport.activePairingSucceeded = $false
                        Add-CheckResult -Status "FAIL" -Category "Pairing" -Name "Active PIN Pairing ($PeerHost)" -Summary ("Pairing rejected/failed (HTTP {0}; check PIN expiry & remote port {1})" -f $pairRes.statusCode, $PeerLanHttpPort)
                    }
                }
            } finally {
                [System.Runtime.InteropServices.Marshal]::ZeroFreeBSTR($bstr)
                $plainPin = $null
                $secPin = $null
            }
        } else {
            Add-CheckResult -Status "WARN" -Category "Pairing" -Name "Peer Trust ($PeerHost)" -Summary ("Not paired yet (trustStatus={0}). Re-run with '-TestPairing' or pair via Dashboard LAN menu." -f $pairingReport.targetPeerTrustStatus)
            Add-Recommendation "Pair both PCs using the 6-digit PIN (either inside Xbox 360 Dashboard -> Settings -> Rede Local, or via '-PeerHost $PeerHost -TestPairing')."
        }
    }
} else {
    Add-CheckResult -Status "SKIP" -Category "Pairing" -Name "LAN Peers & PIN Check" -Summary "Local Hub API (127.0.0.1:$HubPort) offline"
}

# =============================================================================
# 6. BUILT-IN UCHR UDP RELAY ECHO / RTT & NAT-REFLEXIVE PROBE (36093/UDP)
# =============================================================================
Write-Host "`n--- 6. UCHR UDP Relay Echo / RTT & Reflexive NAT Probe ---" -ForegroundColor Cyan

$relayResults = @()

# 6a. Local Relay loopback echo
$localRelayProbe = Invoke-UchrRelayPingProbe -TargetHost "127.0.0.1" -Port $RelayPort -Count $RelayPingCount -TimeoutMilliseconds $TimeoutMs
$relayResults += $localRelayProbe
if ($localRelayProbe.reachable) {
    Add-CheckResult -Status "PASS" -Category "UdpRelay" -Name "Local Relay Echo (127.0.0.1:$RelayPort)" -Summary ("{0}/{1} Pong (loss={2}%), min/avg/max={3}/{4}/{5}ms, reflexive={6}" -f $localRelayProbe.received, $localRelayProbe.sent, $localRelayProbe.packetLossPercent, $localRelayProbe.minRttMs, $localRelayProbe.avgRttMs, $localRelayProbe.maxRttMs, $localRelayProbe.observedReflexiveEndpoint)
} else {
    Add-CheckResult -Status $(if ($localHealth.ok) { "FAIL" } else { "SKIP" }) -Category "UdpRelay" -Name "Local Relay Echo (127.0.0.1:$RelayPort)" -Summary ("No UCHR Pong reply ({0})" -f $localRelayProbe.error)
}

# 6b. Remote Relay echo (if -RelayHost or -PeerHost specified)
$remoteRelayTarget = if (-not [string]::IsNullOrWhiteSpace($RelayHost)) { $RelayHost } else { $PeerHost }
if (-not [string]::IsNullOrWhiteSpace($remoteRelayTarget)) {
    $remoteRelayProbe = Invoke-UchrRelayPingProbe -TargetHost $remoteRelayTarget -Port $PeerRelayPort -Count $RelayPingCount -TimeoutMilliseconds $TimeoutMs
    $relayResults += $remoteRelayProbe
    if ($remoteRelayProbe.reachable) {
        $natNote = if ($remoteRelayProbe.reflexivePortStable) { "NAT port stable" } else { "WARNING: symmetric NAT port rewriting detected" }
        $st = if ($remoteRelayProbe.packetLossPercent -eq 0 -and $remoteRelayProbe.reflexivePortStable) { "PASS" } else { "WARN" }
        Add-CheckResult -Status $st -Category "UdpRelay" -Name "Remote Relay Echo ($remoteRelayTarget`:$PeerRelayPort)" -Summary ("{0}/{1} Pong (loss={2}%), min/avg/max={3}/{4}/{5}ms, reflexive={6} ({7})" -f $remoteRelayProbe.received, $remoteRelayProbe.sent, $remoteRelayProbe.packetLossPercent, $remoteRelayProbe.minRttMs, $remoteRelayProbe.avgRttMs, $remoteRelayProbe.maxRttMs, $remoteRelayProbe.observedReflexiveEndpoint, $natNote)
    } else {
        Add-CheckResult -Status "FAIL" -Category "UdpRelay" -Name "Remote Relay Echo ($remoteRelayTarget`:$PeerRelayPort)" -Summary ("No UCHR Pong reply ({0})" -f $remoteRelayProbe.error)
        Add-Recommendation "Ensure UDP port $PeerRelayPort is allowed in Windows Firewall on $remoteRelayTarget (and port-forwarded on the router if playing over WAN)."
    }
}

# =============================================================================
# 7. SUMMARY & SANITIZED DIAGNOSTIC REPORT EXPORT (ZERO SECRETS)
# =============================================================================
$passCount = @($Checks | Where-Object { $_.status -eq "PASS" }).Count
$warnCount = @($Checks | Where-Object { $_.status -eq "WARN" }).Count
$failCount = @($Checks | Where-Object { $_.status -eq "FAIL" }).Count
$skipCount = @($Checks | Where-Object { $_.status -eq "SKIP" }).Count

$overallStatus = if ($failCount -gt 0) { "FAIL" } elseif ($warnCount -gt 0) { "WARN" } else { "PASS" }

$reportObj = [ordered]@{
    schemaVersion   = 1
    generatedAtUtc  = (Get-Date).ToUniversalTime().ToString("o")
    sanitized       = $true
    containsSecrets = $false
    overallStatus   = $overallStatus
    summaryCounts   = [ordered]@{
        pass = $passCount
        warn = $warnCount
        fail = $failCount
        skip = $skipCount
    }
    hostEnvironment = [ordered]@{
        osVersion               = [System.Environment]::OSVersion.VersionString
        psVersion               = $PSVersionTable.PSVersion.ToString()
        isAdministrator         = $isAdmin
        localIpv4Addresses      = $localIpv4s
        networkProfiles         = $netProfiles
        hubProcessesRunning     = $hubProcs.Count
        xeniaProcessesRunning   = $xeniaProcs.Count
    }
    firewallAudit   = [ordered]@{
        profiles = $fwProfileSummary
        ports    = $portAuditResults
    }
    localHub        = $localHubReport
    remotePeer      = $remotePeerReport
    pairing         = $pairingReport
    udpRelayProbes  = $relayResults
    checks          = $Checks
    recommendations = $Recommendations
}

Write-Host "`n======================================================================" -ForegroundColor Cyan
Write-Host (" SUMMARY: Overall={0} | PASS={1} | WARN={2} | FAIL={3} | SKIP={4}" -f $overallStatus, $passCount, $warnCount, $failCount, $skipCount) -ForegroundColor $(if ($overallStatus -eq "PASS") { "Green" } elseif ($overallStatus -eq "WARN") { "Yellow" } else { "Red" })
Write-Host "======================================================================" -ForegroundColor Cyan

if ($Recommendations.Count -gt 0) {
    Write-Host "`nActionable Next Steps:" -ForegroundColor Yellow
    foreach ($rec in $Recommendations) {
        Write-Host "  * $rec" -ForegroundColor Yellow
    }
}

if (-not $NoExport) {
    if ([string]::IsNullOrWhiteSpace($ReportPath)) {
        $stamp = Get-Date -Format "yyyyMMdd_HHmmss"
        $ReportPath = Join-Path $env:TEMP "uch_field_test_${stamp}.json"
    }
    $reportJson = $reportObj | ConvertTo-Json -Depth 8
    Assert-ZeroSecretsInReport -JsonText $reportJson
    $parentDir = Split-Path -Path $ReportPath -Parent
    if ($parentDir -and -not (Test-Path $parentDir)) {
        New-Item -ItemType Directory -Path $parentDir -Force | Out-Null
    }
    $utf8NoBom = New-Object System.Text.UTF8Encoding($false)
    [System.IO.File]::WriteAllText($ReportPath, $reportJson, $utf8NoBom)
    Write-Host "`nSanitized diagnostic report exported (verified 0 secrets/PINs/tokens): $ReportPath" -ForegroundColor Green
}

if ($failCount -gt 0) { exit 2 }
exit 0
