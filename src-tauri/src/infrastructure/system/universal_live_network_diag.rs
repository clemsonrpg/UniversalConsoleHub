use std::net::{SocketAddr, ToSocketAddrs, UdpSocket};
use std::time::{Duration, Instant};

use chrono::Utc;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::domain::player::now_utc_rfc3339;
use crate::domain::xbox_lan::LanTrustStatus;
use crate::domain::xbox_multiplayer::{
    classify_ip_scope, resolve_effective_relay_endpoint, validate_relay_host_port, NetworkScope,
};
use crate::infrastructure::db::manager::DatabaseManager;
use crate::infrastructure::db::xbox_lan_repo::XboxLanRepository;
use crate::infrastructure::system::universal_live_udp_relay::{
    build_relay_auth_ticket, decode_relay_frame, encode_relay_frame, query_relay_reflexive_addr,
    RelayOpcode,
};
use crate::infrastructure::system::xbox_lan_network::{
    load_universal_live_network_config, send_peer_http_json, send_signed_to_peer,
};

const DIAGNOSTIC_PROBE_TIMEOUT: Duration = Duration::from_millis(1500);

pub const MONITORED_UDP_PORTS: &[(u16, &str)] = &[
    (1000, "Xbox 360 VDP Multiplayer (Minecraft / XNet)"),
    (3074, "Xbox 360 System Link / Live Transport"),
    (3174, "Xbox 360 Alternate System Link Port"),
    (36091, "Universal Live Peer Sync (TCP/UDP Port Group)"),
    (36092, "Universal Live LAN Multicast/Broadcast Discovery"),
    (36093, "Universal Live Self-Hosted UDP Relay (UCHR)"),
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UdpPortProbeResult {
    pub port: u16,
    pub purpose: String,
    pub status: String,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RelayProbeResult {
    pub tested_endpoint: Option<String>,
    pub reachable: bool,
    pub reflexive_addr: Option<String>,
    pub local_probe_addr: Option<String>,
    pub port_preserved: Option<bool>,
    pub rtt_ms: Option<u64>,
    pub echo_ok: bool,
    pub nat_classification: String,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PeerConnectivityProbeResult {
    pub installation_id: String,
    pub display_name: String,
    pub endpoint: String,
    pub scope: NetworkScope,
    pub health_ok: bool,
    pub health_status_code: Option<u16>,
    pub health_rtt_ms: Option<u64>,
    pub hmac_verified: bool,
    pub hmac_status_code: Option<u16>,
    pub hmac_rtt_ms: Option<u64>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FirewallGuidanceItem {
    pub severity: String,
    pub category: String,
    pub title: String,
    pub detail: String,
    pub command_hint: Option<String>,
}

/// Complete honest network diagnostic report separating `local_loopback`, `same_lan`, and `internet_relay`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkDiagnosticReport {
    pub generated_at: String,
    pub scope: NetworkScope,
    pub connectivity_mode: String,
    pub local_lan_ipv4: String,
    pub local_lan_is_loopback: bool,
    pub configured_public_relay: Option<String>,
    pub configured_public_hub: Option<String>,
    pub effective_relay_endpoint: Option<String>,
    pub effective_relay_source: String,
    pub udp_ports: Vec<UdpPortProbeResult>,
    pub relay_probe: RelayProbeResult,
    pub peer_probes: Vec<PeerConnectivityProbeResult>,
    pub guidance: Vec<FirewallGuidanceItem>,
    pub summary_ready_for_lan: bool,
    pub summary_ready_for_internet: bool,
    pub official_microsoft_live: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RelayBidirectionalEchoResult {
    pub tested_endpoint: String,
    pub packets_sent: u32,
    pub packets_received: u32,
    pub packet_loss_percent: f64,
    pub avg_rtt_ms: Option<u64>,
    pub passed: bool,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FieldTestCheck {
    pub name: String,
    pub scope: NetworkScope,
    pub passed: bool,
    pub latency_ms: Option<u64>,
    pub detail: String,
}

/// Full automated Field-Test report combining diagnostics + active bidirectional UDP Relay echo.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FieldTestReport {
    pub generated_at: String,
    pub overall_verdict: String,
    pub scope: NetworkScope,
    pub diagnostics: NetworkDiagnosticReport,
    pub relay_bidirectional_echo: Option<RelayBidirectionalEchoResult>,
    pub checks: Vec<FieldTestCheck>,
    pub official_microsoft_live: bool,
}

fn probe_udp_port(port: u16, purpose: &str) -> UdpPortProbeResult {
    match UdpSocket::bind(("0.0.0.0", port)) {
        Ok(sock) => {
            drop(sock);
            UdpPortProbeResult {
                port,
                purpose: purpose.to_string(),
                status: "available".to_string(),
                detail: format!("Porta UDP {port} disponivel para bind local"),
            }
        }
        Err(err) if err.kind() == std::io::ErrorKind::AddrInUse => UdpPortProbeResult {
            port,
            purpose: purpose.to_string(),
            status: "in_use_by_active_service".to_string(),
            detail: format!("Porta UDP {port} ja vinculada por servico ativo local"),
        },
        Err(err) if err.kind() == std::io::ErrorKind::PermissionDenied => UdpPortProbeResult {
            port,
            purpose: purpose.to_string(),
            status: "permission_denied".to_string(),
            detail: format!("Permissao negada ao vincular UDP {port} (verifique Firewall/OS)"),
        },
        Err(err) => UdpPortProbeResult {
            port,
            purpose: purpose.to_string(),
            status: "error".to_string(),
            detail: format!("Erro ao testar UDP {port}: {err}"),
        },
    }
}

fn resolve_udp_target(endpoint: &str) -> Result<SocketAddr, String> {
    let (host, port) = validate_relay_host_port(endpoint).map_err(|e| e.to_string())?;
    let addrs: Vec<SocketAddr> = (host.as_str(), port)
        .to_socket_addrs()
        .map_err(|e| format!("DNS/resolve falhou para {host}:{port}: {e}"))?
        .collect();
    addrs
        .iter()
        .copied()
        .find(SocketAddr::is_ipv4)
        .or_else(|| addrs.first().copied())
        .ok_or_else(|| format!("nenhum IP resolvido para {host}:{port}"))
}

fn probe_relay_ping_echo(endpoint: &str, timeout: Duration) -> bool {
    let Ok(target_addr) = resolve_udp_target(endpoint) else {
        return false;
    };
    let bind_addr = if target_addr.ip().is_loopback() {
        "127.0.0.1:0"
    } else {
        "0.0.0.0:0"
    };
    let Ok(sock) = UdpSocket::bind(bind_addr) else {
        return false;
    };
    let _ = sock.set_read_timeout(Some(timeout));
    let _ = sock.set_write_timeout(Some(timeout));
    let mut nonce = [0u8; 8];
    nonce.copy_from_slice(&Uuid::new_v4().as_bytes()[..8]);
    let sender_xuid = [0xE0, 0x30, 0, 0, 0, 0, 0, 1];
    let reg_payload = std::env::var("UCH_RELAY_AUTH_SECRET")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(|secret| {
            build_relay_auth_ticket(&secret, nonce, sender_xuid, Utc::now().timestamp() + 60)
                .to_vec()
        })
        .unwrap_or_default();
    let reg_frame = encode_relay_frame(
        RelayOpcode::Register,
        nonce,
        sender_xuid,
        3074,
        &reg_payload,
    );
    if sock.send_to(&reg_frame, target_addr).is_err() {
        return false;
    }
    std::thread::sleep(Duration::from_millis(15));
    let frame = encode_relay_frame(RelayOpcode::Ping, nonce, sender_xuid, 3074, &[]);
    if sock.send_to(&frame, target_addr).is_err() {
        return false;
    }
    let mut buf = [0u8; 512];
    let Ok((n, _)) = sock.recv_from(&mut buf) else {
        return false;
    };
    decode_relay_frame(&buf[..n])
        .is_some_and(|f| f.opcode == RelayOpcode::Pong && f.xnkid == nonce)
}

/// Classifies NAT type honestly from a `ReflexiveDiscoveryResult`.
pub fn classify_nat_from_reflexive(
    scope: NetworkScope,
    port_preserved: bool,
) -> &'static str {
    match scope {
        NetworkScope::LocalLoopback => "loopback_only",
        NetworkScope::SameLan => "lan_private",
        NetworkScope::InternetRelay => {
            if port_preserved {
                "public_open_or_cone"
            } else {
                "public_symmetric_or_pat"
            }
        }
    }
}

/// Builds actionable Windows Firewall & router port-forwarding guidance from measured diagnostics.
pub fn build_firewall_guidance(
    local_lan_is_loopback: bool,
    nat_classification: &str,
    connectivity_mode: &str,
    configured_public_relay: Option<&str>,
    any_peer_unreachable: bool,
    any_port_blocked: bool,
) -> Vec<FirewallGuidanceItem> {
    let mut items = Vec::new();

    if local_lan_is_loopback {
        items.push(FirewallGuidanceItem {
            severity: "warning".to_string(),
            category: "lan_interface".to_string(),
            title: "Nenhuma interface LAN IPv4 ativa detectada".to_string(),
            detail: "Apenas loopback (127.0.0.1) foi detectado. Conecte-se a uma rede Wi-Fi/Ethernet para multiplayer entre PCs.".to_string(),
            command_hint: None,
        });
    }

    if any_port_blocked {
        items.push(FirewallGuidanceItem {
            severity: "warning".to_string(),
            category: "windows_firewall".to_string(),
            title: "Permissao bloqueada em portas UDP multiplayer".to_string(),
            detail: "Libere as portas UDP 1000, 3074, 3174, 36092, 36093 e TCP 36091 no Firewall do Windows para perfis Privado/Publico.".to_string(),
            command_hint: Some("New-NetFirewallRule -DisplayName 'Universal Console Hub Multiplayer UDP' -Direction Inbound -Protocol UDP -LocalPort 1000,3074,3174,36092,36093 -Action Allow".to_string()),
        });
    }

    match nat_classification {
        "public_symmetric_or_pat" => {
            items.push(FirewallGuidanceItem {
                severity: "warning".to_string(),
                category: "nat_traversal".to_string(),
                title: "NAT Estrito / Simetrico (PAT) detectado".to_string(),
                detail: "Seu roteador alterou a porta UDP de origem. Para hospedar pela Internet, redirecione UDP 36093 (Relay) e TCP 36091 (Sync) no roteador ou use um Relay publico configurado em universal_live.public_relay_endpoint.".to_string(),
                command_hint: Some("New-NetFirewallRule -DisplayName 'Universal Console Hub Relay/Sync' -Direction Inbound -Protocol TCP -LocalPort 36091 -Action Allow".to_string()),
            });
        }
        "unreachable" => {
            items.push(FirewallGuidanceItem {
                severity: "error".to_string(),
                category: "udp_relay".to_string(),
                title: "UDP Relay inacessivel".to_string(),
                detail: "A sonda UCHR ReflexiveQuery falhou ou excedeu o timeout. Verifique se o Relay esta rodando, se UDP 36093 esta liberado no Firewall do Windows e se o endereco configurado esta correto.".to_string(),
                command_hint: Some("New-NetFirewallRule -DisplayName 'Universal Console Hub UDP Relay 36093' -Direction Inbound -Protocol UDP -LocalPort 36093 -Action Allow".to_string()),
            });
        }
        _ => {}
    }

    if connectivity_mode == "internet_relay" && configured_public_relay.is_none() {
        items.push(FirewallGuidanceItem {
            severity: "info".to_string(),
            category: "internet_config".to_string(),
            title: "Relay publico nao configurado para modo Internet".to_string(),
            detail: "Configure universal_live.public_relay_endpoint (ex.: relay.seudominio.com:36093) ou UCH_PUBLIC_RELAY_ENDPOINT para jogar entre redes diferentes.".to_string(),
            command_hint: None,
        });
    }

    if any_peer_unreachable {
        items.push(FirewallGuidanceItem {
            severity: "warning".to_string(),
            category: "peer_connectivity".to_string(),
            title: "Um ou mais Hubs pareados nao responderam".to_string(),
            detail: "Verifique se o Hub remoto esta aberto, se a porta TCP 36091 (ou proxy HTTPS reverso) esta acessivel e se o Firewall do Windows permite conexoes de entrada.".to_string(),
            command_hint: Some("New-NetFirewallRule -DisplayName 'Universal Console Hub Peer Sync TCP 36091' -Direction Inbound -Protocol TCP -LocalPort 36091 -Action Allow".to_string()),
        });
    }

    items
}

/// Runs a complete, honest, non-destructive network diagnostic pass ready to be exposed via
/// `GET /api/v1/console/network/diagnostics` or a Tauri IPC command.
/// Never logs or returns PINs, shared secrets, session tokens, or HMAC keys.
pub fn run_network_diagnostics(
    db: &DatabaseManager,
    local_relay_port: Option<u16>,
    _relay_auth_secret: Option<&str>,
) -> NetworkDiagnosticReport {
    let lan_repo = XboxLanRepository::new(db.clone());
    let net_cfg = load_universal_live_network_config(db);
    let identity = lan_repo.get_or_init_identity().ok();
    let local_lan_ipv4 = identity
        .as_ref()
        .map(|i| i.local_lan_ip.clone())
        .unwrap_or_else(XboxLanRepository::detect_local_lan_ip);
    let local_lan_is_loopback = classify_ip_scope(&local_lan_ipv4) == NetworkScope::LocalLoopback;

    let configured_public_relay = if net_cfg.public_relay_endpoint.trim().is_empty() {
        None
    } else {
        Some(net_cfg.public_relay_endpoint.clone())
    };
    let configured_public_hub = if net_cfg.public_hub_endpoint.trim().is_empty() {
        None
    } else {
        Some(net_cfg.public_hub_endpoint.clone())
    };

    // 1. Probe monitored UDP ports
    let udp_ports: Vec<UdpPortProbeResult> = MONITORED_UDP_PORTS
        .iter()
        .map(|(port, purpose)| probe_udp_port(*port, purpose))
        .collect();
    let any_port_blocked = udp_ports.iter().any(|p| p.status == "permission_denied");

    // 2. Active UCHR ReflexiveQuery + PING/PONG echo against configured public Relay or local Relay
    let probe_target = configured_public_relay.clone().or_else(|| {
        local_relay_port.filter(|&p| p > 0).map(|p| {
            if local_lan_is_loopback {
                format!("127.0.0.1:{p}")
            } else {
                format!("{local_lan_ipv4}:{p}")
            }
        })
    });

    let (relay_probe, discovered_reflexive) = if let Some(ref ep) = probe_target {
        match query_relay_reflexive_addr(ep, None, DIAGNOSTIC_PROBE_TIMEOUT) {
            Ok(refl) => {
                let echo_ok = probe_relay_ping_echo(ep, DIAGNOSTIC_PROBE_TIMEOUT);
                let nat_cls = classify_nat_from_reflexive(refl.scope, refl.port_preserved);
                let obs = refl.observed_addr.clone();
                (
                    RelayProbeResult {
                        tested_endpoint: Some(ep.clone()),
                        reachable: true,
                        reflexive_addr: Some(refl.observed_addr),
                        local_probe_addr: Some(refl.local_addr),
                        port_preserved: Some(refl.port_preserved),
                        rtt_ms: Some(refl.rtt_ms),
                        echo_ok,
                        nat_classification: nat_cls.to_string(),
                        detail: format!(
                            "UCHR ReflexiveReply OK em {} ms (NAT: {nat_cls}, echo: {})",
                            refl.rtt_ms,
                            if echo_ok { "ok" } else { "falhou" }
                        ),
                    },
                    Some(obs),
                )
            }
            Err(err) => (
                RelayProbeResult {
                    tested_endpoint: Some(ep.clone()),
                    reachable: false,
                    reflexive_addr: None,
                    local_probe_addr: None,
                    port_preserved: None,
                    rtt_ms: None,
                    echo_ok: false,
                    nat_classification: "unreachable".to_string(),
                    detail: err.to_string(),
                },
                None,
            ),
        }
    } else {
        (
            RelayProbeResult {
                tested_endpoint: None,
                reachable: false,
                reflexive_addr: None,
                local_probe_addr: None,
                port_preserved: None,
                rtt_ms: None,
                echo_ok: false,
                nat_classification: "unreachable".to_string(),
                detail: "Nenhum UDP Relay local ou publico ativo para sondagem".to_string(),
            },
            None,
        )
    };

    // 3. Resolve effective Relay endpoint cleanly (never misrepresenting 127.0.0.1 as remote)
    let resolved_relay = resolve_effective_relay_endpoint(
        configured_public_relay.as_deref(),
        discovered_reflexive.as_deref(),
        Some(&local_lan_ipv4),
        local_relay_port,
        true,
    );
    let (effective_relay_endpoint, effective_relay_source) = match &resolved_relay {
        Some(r) => (Some(r.endpoint.clone()), r.source.clone()),
        None => (None, "unavailable".to_string()),
    };

    // 4. Probe every paired peer (`GET /api/v1/lan/health` + 4-factor HMAC `GET /api/v1/lan/sync/state`)
    let my_inst_id = identity
        .as_ref()
        .map(|i| i.installation_id.clone())
        .unwrap_or_default();
    let paired_peers = lan_repo
        .list_peers_auth()
        .unwrap_or_default()
        .into_iter()
        .filter(|p| p.peer.trust_status == LanTrustStatus::Paired)
        .collect::<Vec<_>>();

    let mut peer_probes = Vec::with_capacity(paired_peers.len());
    for peer_auth in &paired_peers {
        let ep_display = if peer_auth.peer.last_ip.starts_with("http://")
            || peer_auth.peer.last_ip.starts_with("https://")
        {
            peer_auth.peer.last_ip.clone()
        } else {
            format!("{}:{}", peer_auth.peer.last_ip, peer_auth.peer.lan_http_port)
        };
        let scope = classify_ip_scope(&peer_auth.peer.last_ip);

        let h_start = Instant::now();
        let (health_ok, health_status_code, health_rtt_ms, mut err_msg) = match send_peer_http_json(
            db,
            &peer_auth.peer.last_ip,
            peer_auth.peer.lan_http_port,
            "GET",
            "/api/v1/lan/health",
            &serde_json::json!({}),
            None,
        ) {
            Ok((st, _)) => (
                (200..300).contains(&st),
                Some(st),
                Some(h_start.elapsed().as_millis() as u64),
                None,
            ),
            Err(e) => (false, None, None, Some(e.to_string())),
        };

        let s_start = Instant::now();
        let (hmac_verified, hmac_status_code, hmac_rtt_ms) = if health_ok && !my_inst_id.is_empty()
        {
            match send_signed_to_peer(
                db,
                &my_inst_id,
                peer_auth,
                "GET",
                "/api/v1/lan/sync/state",
                &serde_json::json!({}),
            ) {
                Ok((st, _)) => (
                    (200..300).contains(&st),
                    Some(st),
                    Some(s_start.elapsed().as_millis() as u64),
                ),
                Err(e) => {
                    err_msg = Some(e.to_string());
                    (false, None, None)
                }
            }
        } else {
            (false, None, None)
        };

        peer_probes.push(PeerConnectivityProbeResult {
            installation_id: peer_auth.peer.installation_id.clone(),
            display_name: peer_auth.peer.display_name.clone(),
            endpoint: ep_display,
            scope,
            health_ok,
            health_status_code,
            health_rtt_ms,
            hmac_verified,
            hmac_status_code,
            hmac_rtt_ms,
            error: err_msg,
        });
    }

    let any_peer_unreachable = peer_probes
        .iter()
        .any(|p| !p.health_ok || !p.hmac_verified);

    // 5. Determine overall honest scope (never claim internet_relay if only loopback/LAN works!)
    let internet_relay_verified = relay_probe.reachable
        && relay_probe.echo_ok
        && (configured_public_relay
            .as_deref()
            .is_some_and(|ep| classify_ip_scope(ep) == NetworkScope::InternetRelay)
            || matches!(
                relay_probe.nat_classification.as_str(),
                "public_open_or_cone" | "public_symmetric_or_pat"
            ));
    let lan_ready = !local_lan_is_loopback && relay_probe.reachable && !any_port_blocked;

    let overall_scope = if internet_relay_verified {
        NetworkScope::InternetRelay
    } else if !local_lan_is_loopback {
        NetworkScope::SameLan
    } else {
        NetworkScope::LocalLoopback
    };

    let guidance = build_firewall_guidance(
        local_lan_is_loopback,
        &relay_probe.nat_classification,
        &net_cfg.connectivity_mode,
        configured_public_relay.as_deref(),
        any_peer_unreachable,
        any_port_blocked,
    );

    NetworkDiagnosticReport {
        generated_at: now_utc_rfc3339(),
        scope: overall_scope,
        connectivity_mode: net_cfg.connectivity_mode,
        local_lan_ipv4,
        local_lan_is_loopback,
        configured_public_relay,
        configured_public_hub,
        effective_relay_endpoint,
        effective_relay_source,
        udp_ports,
        relay_probe,
        peer_probes,
        guidance,
        summary_ready_for_lan: lan_ready,
        summary_ready_for_internet: internet_relay_verified,
        official_microsoft_live: false,
    }
}

/// Runs an active 2-socket `UCHR` bidirectional relay forwarding test (`REGISTER` x2 + `FORWARD` A->B & B->A).
pub fn run_relay_bidirectional_echo_test(
    relay_endpoint: &str,
    auth_secret: Option<&str>,
    timeout: Duration,
) -> RelayBidirectionalEchoResult {
    let target_addr = match resolve_udp_target(relay_endpoint) {
        Ok(a) => a,
        Err(detail) => {
            return RelayBidirectionalEchoResult {
                tested_endpoint: relay_endpoint.to_string(),
                packets_sent: 0,
                packets_received: 0,
                packet_loss_percent: 100.0,
                avg_rtt_ms: None,
                passed: false,
                detail,
            };
        }
    };

    let bind_addr = if target_addr.ip().is_loopback() {
        "127.0.0.1:0"
    } else {
        "0.0.0.0:0"
    };
    let (Ok(sock_a), Ok(sock_b)) = (UdpSocket::bind(bind_addr), UdpSocket::bind(bind_addr)) else {
        return RelayBidirectionalEchoResult {
            tested_endpoint: relay_endpoint.to_string(),
            packets_sent: 0,
            packets_received: 0,
            packet_loss_percent: 100.0,
            avg_rtt_ms: None,
            passed: false,
            detail: "falha ao vincular sockets UDP de field-test".to_string(),
        };
    };
    let _ = sock_a.set_read_timeout(Some(timeout));
    let _ = sock_b.set_read_timeout(Some(timeout));

    let mut test_xnkid = [0u8; 8];
    test_xnkid.copy_from_slice(&Uuid::new_v4().as_bytes()[..8]);
    let xuid_a = [0xE0, 0x30, 0xFE, 0xED, 0x00, 0x00, 0x00, 0x01];
    let xuid_b = [0xE0, 0x30, 0xFE, 0xED, 0x00, 0x00, 0x00, 0x02];

    let payload_a = auth_secret
        .filter(|s| !s.trim().is_empty())
        .map(|sec| build_relay_auth_ticket(sec, test_xnkid, xuid_a, 60))
        .unwrap_or_default();
    let payload_b = auth_secret
        .filter(|s| !s.trim().is_empty())
        .map(|sec| build_relay_auth_ticket(sec, test_xnkid, xuid_b, 60))
        .unwrap_or_default();

    let mut rbuf = [0u8; 512];
    let reg_a = encode_relay_frame(RelayOpcode::Register, test_xnkid, xuid_a, 1000, &payload_a);
    let reg_b = encode_relay_frame(RelayOpcode::Register, test_xnkid, xuid_b, 1000, &payload_b);
    if sock_a.send_to(&reg_a, target_addr).is_err()
        || sock_a.recv_from(&mut rbuf).is_err()
        || sock_b.send_to(&reg_b, target_addr).is_err()
        || sock_b.recv_from(&mut rbuf).is_err()
    {
        return RelayBidirectionalEchoResult {
            tested_endpoint: relay_endpoint.to_string(),
            packets_sent: 0,
            packets_received: 0,
            packet_loss_percent: 100.0,
            avg_rtt_ms: None,
            passed: false,
            detail: "falha no handshake REGISTER/PONG com UDP Relay (verifique autenticacao ou firewall)".to_string(),
        };
    }

    let mut sent = 0u32;
    let mut received = 0u32;
    let mut total_rtt_ms = 0u64;

    for seq in 0..2u8 {
        let tag_ab = format!("UCH_FIELD_AB_{seq}");
        let t0 = Instant::now();
        sent += 1;
        let f_ab = encode_relay_frame(
            RelayOpcode::Forward,
            test_xnkid,
            xuid_a,
            1000,
            tag_ab.as_bytes(),
        );
        if sock_a.send_to(&f_ab, target_addr).is_ok() {
            if let Ok((n, _)) = sock_b.recv_from(&mut rbuf) {
                if decode_relay_frame(&rbuf[..n])
                    .is_some_and(|f| f.opcode == RelayOpcode::Forward && f.payload == tag_ab.as_bytes())
                {
                    received += 1;
                    total_rtt_ms += t0.elapsed().as_millis() as u64;
                }
            }
        }

        let tag_ba = format!("UCH_FIELD_BA_{seq}");
        let t1 = Instant::now();
        sent += 1;
        let f_ba = encode_relay_frame(
            RelayOpcode::Forward,
            test_xnkid,
            xuid_b,
            1000,
            tag_ba.as_bytes(),
        );
        if sock_b.send_to(&f_ba, target_addr).is_ok() {
            if let Ok((n, _)) = sock_a.recv_from(&mut rbuf) {
                if decode_relay_frame(&rbuf[..n])
                    .is_some_and(|f| f.opcode == RelayOpcode::Forward && f.payload == tag_ba.as_bytes())
                {
                    received += 1;
                    total_rtt_ms += t1.elapsed().as_millis() as u64;
                }
            }
        }
    }

    let loss_pct = if sent == 0 {
        100.0
    } else {
        ((sent - received) as f64 / sent as f64) * 100.0
    };
    let avg_rtt_ms = if received > 0 {
        Some(total_rtt_ms / u64::from(received))
    } else {
        None
    };
    let passed = sent > 0 && received == sent;
    RelayBidirectionalEchoResult {
        tested_endpoint: relay_endpoint.to_string(),
        packets_sent: sent,
        packets_received: received,
        packet_loss_percent: loss_pct,
        avg_rtt_ms,
        passed,
        detail: if passed {
            format!(
                "Troca bidirecional UCHR 100% confirmada ({received}/{sent} pacotes, 0% perda)"
            )
        } else {
            format!(
                "Perda de pacotes no Relay UCHR ({received}/{sent} recebidos, {loss_pct:.1}% perda)"
            )
        },
    }
}

/// Runs the full automated Universal Live Field-Test ready to be exposed via
/// `POST /api/v1/console/network/field-test` or a Tauri IPC command.
pub fn run_network_field_test(
    db: &DatabaseManager,
    local_relay_port: Option<u16>,
    relay_auth_secret: Option<&str>,
) -> FieldTestReport {
    let env_secret = std::env::var("UCH_RELAY_AUTH_SECRET")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let effective_secret = relay_auth_secret
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or(env_secret.as_deref());

    let diagnostics = run_network_diagnostics(db, local_relay_port, effective_secret);
    let mut checks = Vec::new();

    checks.push(FieldTestCheck {
        name: "relay_reflexive_discovery".to_string(),
        scope: diagnostics.scope,
        passed: diagnostics.relay_probe.reachable && diagnostics.relay_probe.echo_ok,
        latency_ms: diagnostics.relay_probe.rtt_ms,
        detail: diagnostics.relay_probe.detail.clone(),
    });

    let relay_echo = diagnostics.relay_probe.tested_endpoint.as_deref().map(|ep| {
        run_relay_bidirectional_echo_test(ep, effective_secret, DIAGNOSTIC_PROBE_TIMEOUT)
    });
    if let Some(ref echo) = relay_echo {
        checks.push(FieldTestCheck {
            name: "relay_bidirectional_forward".to_string(),
            scope: classify_ip_scope(&echo.tested_endpoint),
            passed: echo.passed,
            latency_ms: echo.avg_rtt_ms,
            detail: echo.detail.clone(),
        });
    }

    for peer in &diagnostics.peer_probes {
        checks.push(FieldTestCheck {
            name: format!("paired_peer_hmac:{}", peer.display_name),
            scope: peer.scope,
            passed: peer.health_ok && peer.hmac_verified,
            latency_ms: peer.hmac_rtt_ms.or(peer.health_rtt_ms),
            detail: if peer.health_ok && peer.hmac_verified {
                format!("Hub '{}' verificado via 4-factor HMAC", peer.display_name)
            } else {
                peer.error
                    .clone()
                    .unwrap_or_else(|| "Falha de conectividade com peer pareado".to_string())
            },
        });
    }

    let echo_passed = relay_echo.as_ref().is_some_and(|e| e.passed);
    let peers_ok = diagnostics
        .peer_probes
        .iter()
        .all(|p| p.health_ok && p.hmac_verified);
    let overall_verdict = if diagnostics.summary_ready_for_internet && echo_passed && peers_ok {
        "pass_internet_ready"
    } else if diagnostics.summary_ready_for_lan && echo_passed && peers_ok {
        "pass_lan_ready"
    } else if diagnostics.relay_probe.reachable && echo_passed && peers_ok {
        "pass_local_loopback_only"
    } else {
        "degraded_action_required"
    }
    .to_string();

    FieldTestReport {
        generated_at: now_utc_rfc3339(),
        overall_verdict,
        scope: diagnostics.scope,
        diagnostics,
        relay_bidirectional_echo: relay_echo,
        checks,
        official_microsoft_live: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::infrastructure::system::universal_live_udp_relay::{
        RelayConfig, UniversalLiveUdpRelay, DEFAULT_MAX_CONTROL_PACKETS_PER_SEC_PER_IP,
        DEFAULT_MAX_PACKETS_PER_SEC_PER_IP, DEFAULT_MAX_PEERS_PER_ROOM, DEFAULT_MAX_RELAY_ROOMS,
    };

    #[test]
    fn network_diagnostics_and_field_test_verify_real_udp_relay_echo_and_honest_scope() {
        let db = DatabaseManager::open_in_memory().expect("in-memory db");
        let relay = UniversalLiveUdpRelay::start_with_config(RelayConfig {
            preferred_port: Some(0),
            auth_secret: None,
            max_rooms: DEFAULT_MAX_RELAY_ROOMS,
            max_peers_per_room: DEFAULT_MAX_PEERS_PER_ROOM,
            max_packets_per_sec_per_ip: DEFAULT_MAX_PACKETS_PER_SEC_PER_IP,
            max_control_packets_per_sec_per_ip: DEFAULT_MAX_CONTROL_PACKETS_PER_SEC_PER_IP,
        })
        .expect("start ephemeral relay");

        let report = run_network_field_test(&db, Some(relay.port()), None);
        assert!(!report.official_microsoft_live);
        assert!(report.diagnostics.relay_probe.reachable);
        assert!(report.diagnostics.relay_probe.echo_ok);
        assert!(report.diagnostics.relay_probe.reflexive_addr.is_some());
        assert_eq!(report.diagnostics.udp_ports.len(), MONITORED_UDP_PORTS.len());

        let echo = report
            .relay_bidirectional_echo
            .as_ref()
            .expect("bidirectional echo result");
        assert!(echo.passed, "bidirectional echo failed: {}", echo.detail);
        assert_eq!(echo.packets_sent, 4);
        assert_eq!(echo.packets_received, 4);
        assert_eq!(echo.packet_loss_percent, 0.0);

        // Must never claim internet_relay when probing only local/LAN relay
        assert_ne!(report.scope, NetworkScope::InternetRelay);
        assert!(!report.diagnostics.summary_ready_for_internet);

        relay.shutdown();
    }

    #[test]
    fn field_test_supports_hmac_authenticated_relay_and_never_leaks_secret_in_report() {
        let secret = "top-secret-internet-relay-hmac-key-999";
        let db = DatabaseManager::open_in_memory().expect("in-memory db");
        let relay = UniversalLiveUdpRelay::start_with_config(RelayConfig {
            preferred_port: Some(0),
            auth_secret: Some(secret.to_string()),
            max_rooms: 16,
            max_peers_per_room: 8,
            max_packets_per_sec_per_ip: 200,
            max_control_packets_per_sec_per_ip: 30,
        })
        .expect("start authenticated relay");

        let ep = format!("127.0.0.1:{}", relay.port());
        // Without secret -> bidirectional echo fails honestly
        let fail_echo =
            run_relay_bidirectional_echo_test(&ep, None, Duration::from_millis(250));
        assert!(!fail_echo.passed);

        // With valid secret -> bidirectional echo succeeds 4/4 (0% loss)
        let report = run_network_field_test(&db, Some(relay.port()), Some(secret));
        let ok_echo = report.relay_bidirectional_echo.as_ref().unwrap();
        assert!(ok_echo.passed, "authenticated echo failed: {}", ok_echo.detail);
        assert_eq!(ok_echo.packets_received, 4);

        // Secret MUST NEVER appear anywhere in serialized JSON report
        let serialized = serde_json::to_string(&report).unwrap();
        assert!(
            !serialized.contains(secret),
            "relay auth secret must never leak into diagnostic JSON"
        );

        relay.shutdown();
    }

    #[test]
    fn firewall_guidance_triggers_actionable_windows_rules_for_strict_nat_and_unreachable_peers() {
        let items = build_firewall_guidance(
            false,
            "public_symmetric_or_pat",
            "internet_relay",
            None,
            true,
            true,
        );
        assert!(items.iter().any(|g| g.category == "windows_firewall" && g.command_hint.is_some()));
        assert!(items.iter().any(|g| g.category == "nat_traversal"));
        assert!(items.iter().any(|g| g.category == "internet_config"));
        assert!(items.iter().any(|g| g.category == "peer_connectivity"));
    }
}
