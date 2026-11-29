use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::net::{SocketAddr, TcpStream as StdTcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Deserialize;
use uuid::Uuid;

use crate::adapters::xenia_canary::XeniaCanaryAdapter;
use crate::domain::error::DomainError;
use crate::domain::player::now_utc_rfc3339;
use crate::domain::session::{ActiveSessionPhase, ActiveSessionSnapshot};
use crate::domain::xbox_connected::{
    ConnectedFeatureMatrixItem, ConnectedFeatureStatus, DownloadStatus, InstalledXboxPackageRecord,
    IssuedXboxAuthTokenDto, MarketplaceAcquisitionRecord, MarketplaceContentType,
    MarketplaceItemRecord, NetworkLayerKind, NetworkLayerProbe, XboxAchievementComparisonDto,
    XboxAuthSessionRecord, XboxAvatarProfileRecord, XboxConnectedEcosystemDto, XboxDownloadRecord,
    XboxFriendRequestRecord, XboxNetworkStatusDto, XboxProfileFavoriteTitle,
    XboxProfilePrivacyRecord,
};
use crate::infrastructure::db::manager::DatabaseManager;
use crate::infrastructure::db::repositories::SqliteRepositories;
use crate::infrastructure::db::xbox_connected_repo::{
    CreateXboxDownloadInput, RecordAcquisitionInput, RecordInstalledPackageInput,
    RegisterMarketplaceItemInput, SaveXboxAvatarInput, SaveXboxPrivacyInput,
    XboxConnectedRepository,
};
use crate::infrastructure::db::xbox_live_repo::XboxLiveRepository;
use crate::infrastructure::db::xbox_phase7_repo::{UpsertAvatarItemInput, XboxPhase7Repository};
use crate::infrastructure::system::security::SecurityManager;
use crate::infrastructure::system::xbox_live_http_server::{
    XboxLanBridge, XboxLiveHttpServer, XboxMarketplaceBridge, DEFAULT_XBOX_LIVE_HTTP_PORT,
};
use crate::infrastructure::system::xbox_package_inspector::{
    inspect_xbox_package_file, is_safe_xbox_package_filename, resolve_hdd_subdir_for_target,
    scan_local_xbox360_packages,
};

use super::theme_service::ThemePackageService;

const CTRL_RUNNING: u8 = 0;
const CTRL_PAUSE: u8 = 1;
const CTRL_CANCEL: u8 = 2;
const DOWNLOAD_CHUNK_BYTES: usize = 16 * 1024;
const HTTP_IO_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveXboxAvatarRequest {
    pub profile_id: String,
    pub body_type: String,
    pub skin_tone: String,
    pub hair_style: String,
    pub hair_color: String,
    pub eye_style: String,
    pub eye_color: String,
    pub facial_hair: String,
    pub outfit_style: String,
    pub outfit_color: String,
    pub bottom_style: String,
    pub bottom_color: String,
    pub accessory: String,
    pub accessory_color: String,
    pub expression: String,
    pub backdrop_theme: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveXboxPrivacyRequest {
    pub profile_id: String,
    pub online_status_visibility: String,
    pub friends_list_visibility: String,
    pub achievements_visibility: String,
    pub allow_messages_from: String,
    pub allow_session_invites: bool,
    pub network_mode: String,
    pub preferred_endpoint: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegisterMarketplaceItemRequest {
    pub slug: String,
    pub title: String,
    pub subtitle: Option<String>,
    pub description: Option<String>,
    pub publisher: Option<String>,
    pub content_type: MarketplaceContentType,
    pub category: Option<String>,
    pub title_id_hex: Option<String>,
    pub version: Option<String>,
    pub sha256_expected: Option<String>,
    pub download_url: String,
    pub xenia_compatibility_note: Option<String>,
    pub install_target_kind: String,
}

#[derive(Clone)]
pub struct XboxConnectedService {
    connected_repo: XboxConnectedRepository,
    live_repo: XboxLiveRepository,
    repos: SqliteRepositories,
    theme_service: ThemePackageService,
    downloads_dir: PathBuf,
    http_server: Arc<Mutex<Option<XboxLiveHttpServer>>>,
    download_controls: Arc<Mutex<HashMap<String, Arc<AtomicU8>>>>,
    lan_bridge: Option<Arc<dyn XboxLanBridge>>,
}

impl XboxConnectedService {
    pub fn new(
        db: DatabaseManager,
        downloads_dir: PathBuf,
        theme_service: ThemePackageService,
    ) -> Self {
        Self::new_with_lan(db, downloads_dir, theme_service, None)
    }

    pub fn new_with_lan(
        db: DatabaseManager,
        downloads_dir: PathBuf,
        theme_service: ThemePackageService,
        lan_bridge: Option<Arc<dyn XboxLanBridge>>,
    ) -> Self {
        let connected_repo = XboxConnectedRepository::new(db.clone());
        let _ = connected_repo.seed_default_hub_catalog();
        let _ = connected_repo.recover_interrupted_downloads();
        let http_server: Arc<Mutex<Option<XboxLiveHttpServer>>> = Arc::new(Mutex::new(None));
        let download_controls: Arc<Mutex<HashMap<String, Arc<AtomicU8>>>> =
            Arc::new(Mutex::new(HashMap::new()));
        let svc = Self {
            connected_repo,
            live_repo: XboxLiveRepository::new(db.clone()),
            repos: SqliteRepositories::new(db.clone()),
            theme_service,
            downloads_dir,
            http_server,
            download_controls,
            lan_bridge: lan_bridge.clone(),
        };
        let _ = svc.sync_local_xbox360_packages();
        let svc_for_console = svc.clone();
        let svc_for_mkt: Arc<dyn XboxMarketplaceBridge> = Arc::new(svc.clone());
        let console_dl_cb: crate::infrastructure::system::xbox_live_http_server::ConsoleMarketplaceDownloadFn =
            Arc::new(move |profile_id: &str, item_id: &str| {
                let dl = svc_for_console.start_download(profile_id, item_id)?;
                let final_dl = if dl.status == DownloadStatus::Completed && dl.integrity_verified {
                    svc_for_console.install_download(&dl.id).unwrap_or(dl)
                } else {
                    dl
                };
                Ok(serde_json::json!({
                    "ok": true,
                    "downloadId": final_dl.id,
                    "title": final_dl.title,
                    "status": final_dl.status,
                    "stageLabelPt": final_dl.stage_label_pt,
                    "integrityVerified": final_dl.integrity_verified,
                    "sha256": final_dl.actual_sha256,
                    "toast": format!("Download concluido: {}", final_dl.title),
                }))
            });
        let preferred_port = std::env::var("UCH_HTTP_PORT")
            .ok()
            .and_then(|v| v.trim().parse::<u16>().ok())
            .filter(|&p| p >= 1024)
            .unwrap_or(DEFAULT_XBOX_LIVE_HTTP_PORT);
        let server = XboxLiveHttpServer::start_with_bridges(
            db,
            preferred_port,
            Some(console_dl_cb),
            lan_bridge,
            Some(svc_for_mkt),
        )
        .ok();
        if let Ok(mut guard) = svc.http_server.lock() {
            *guard = server;
        }
        svc
    }

    pub fn local_api_base_url(&self) -> Option<String> {
        self.http_server
            .lock()
            .ok()
            .and_then(|g| g.as_ref().filter(|s| s.is_running()).map(|s| s.base_url()))
    }

    pub fn local_api_port(&self) -> Option<u16> {
        self.http_server
            .lock()
            .ok()
            .and_then(|g| g.as_ref().filter(|s| s.is_running()).map(|s| s.port()))
    }

    pub fn shutdown_local_api(&self) {
        if let Ok(mut guard) = self.http_server.lock() {
            if let Some(srv) = guard.take() {
                srv.shutdown();
            }
        }
    }

    // -------------------------------------------------------------------------
    // Complete Connected Ecosystem Snapshot
    // -------------------------------------------------------------------------

    pub fn get_ecosystem_snapshot(
        &self,
        selected_profile_id: Option<&str>,
        live_session: Option<&ActiveSessionSnapshot>,
        run_live_network_probe: bool,
    ) -> Result<XboxConnectedEcosystemDto, DomainError> {
        let profiles = self.live_repo.list_profiles()?;
        let active = selected_profile_id
            .and_then(|id| profiles.iter().find(|p| p.id == id))
            .or_else(|| profiles.iter().find(|p| p.is_active))
            .or_else(|| profiles.iter().find(|p| p.is_primary))
            .or_else(|| profiles.first())
            .cloned();

        let (xenia_root, xenia_exe) = self.resolve_configured_xenia();
        let netplay = XeniaCanaryAdapter::detect_netplay_and_avatar_capabilities(
            xenia_root.as_deref(),
            xenia_exe.as_deref(),
        );
        let native_avatar_editor_path = xenia_root
            .as_deref()
            .and_then(XeniaCanaryAdapter::find_native_avatar_editor)
            .map(|p| p.to_string_lossy().to_string());

        let network = if run_live_network_probe {
            self.probe_network_status(live_session)?
        } else {
            self.build_fast_network_status(live_session, &netplay)?
        };

        let (auth_sessions, avatar, privacy, favorite_titles, friend_requests, downloads) =
            if let Some(prof) = active.as_ref() {
                let auth = self.connected_repo.list_auth_sessions(&prof.id)?;
                let av = self.connected_repo.get_or_default_avatar(
                    &prof.id,
                    netplay.avatar_asset_pack_detected,
                    native_avatar_editor_path.clone(),
                )?;
                let priv_cfg = self.connected_repo.get_or_default_privacy(&prof.id)?;
                let favs = self.connected_repo.list_favorite_titles(&prof.id)?;
                let reqs = self.connected_repo.list_friend_requests(&prof.id)?;
                let dls = self.connected_repo.list_downloads(Some(&prof.id))?;
                (auth, Some(av), Some(priv_cfg), favs, reqs, dls)
            } else {
                (
                    Vec::new(),
                    None,
                    None,
                    Vec::new(),
                    Vec::new(),
                    self.connected_repo.list_downloads(None)?,
                )
            };

        let marketplace_items = self.connected_repo.list_marketplace_items(
            active.as_ref().map(|p| p.id.as_str()),
            None,
            None,
        )?;

        let feature_matrix = Self::build_connected_feature_matrix(
            &netplay,
            native_avatar_editor_path.is_some(),
            network.local_api_running,
            network.local_api_base_url.as_deref(),
        );

        Ok(XboxConnectedEcosystemDto {
            profile_id: active.map(|p| p.id),
            network,
            auth_sessions,
            avatar,
            privacy,
            favorite_titles,
            friend_requests,
            marketplace_items,
            downloads,
            feature_matrix,
        })
    }

    // -------------------------------------------------------------------------
    // Real 4-Layer Network Diagnostics (Strictly Differentiated!)
    // -------------------------------------------------------------------------

    pub fn probe_network_status(
        &self,
        live_session: Option<&ActiveSessionSnapshot>,
    ) -> Result<XboxNetworkStatusDto, DomainError> {
        let checked_at = now_utc_rfc3339();
        let (xenia_root, xenia_exe) = self.resolve_configured_xenia();
        let netplay = XeniaCanaryAdapter::detect_netplay_and_avatar_capabilities(
            xenia_root.as_deref(),
            xenia_exe.as_deref(),
        );

        // Layer 1: Real Host Internet TCP Probe (neutral public DNS TCP — zero Microsoft endpoints!)
        let host_internet = self.probe_host_internet_tcp();

        // Layer 3: Real Loopback HTTP GET /health against Hub's own local API
        let hub_local_api = self.probe_hub_local_api_http();

        // Layer 2: Real Xenia Process & In-Console UCH Bridge inspection
        let recent_logs = self.connected_repo.list_network_logs(40)?;
        let xenia_process =
            Self::evaluate_xenia_process_layer(&netplay, live_session, &recent_logs);

        // Layer 4: Peer / LAN Console Connectivity (honest differentiation)
        let peer_lan = self.evaluate_peer_lan_layer(&netplay);

        let local_api_base_url = self.local_api_base_url();
        let local_api_running = hub_local_api.connected;

        Ok(XboxNetworkStatusDto {
            checked_at,
            local_api_base_url,
            local_api_running,
            host_internet,
            xenia_process,
            hub_local_api,
            peer_lan,
            recent_logs,
        })
    }

    fn build_fast_network_status(
        &self,
        live_session: Option<&ActiveSessionSnapshot>,
        netplay: &crate::domain::xbox_live::XeniaNetplayCapabilityReport,
    ) -> Result<XboxNetworkStatusDto, DomainError> {
        let checked_at = now_utc_rfc3339();
        let hub_local_api = self.probe_hub_local_api_http();
        let recent_logs = self.connected_repo.list_network_logs(40)?;
        let last_internet_log = recent_logs
            .iter()
            .find(|l| l.layer == NetworkLayerKind::HostInternet);
        let host_internet = if let Some(log) = last_internet_log {
            let ok = log.outcome == "ok";
            NetworkLayerProbe {
                layer: NetworkLayerKind::HostInternet,
                title: "1. Internet no Computador".to_string(),
                connected: ok,
                status_label: if ok {
                    "Internet acessível (última sonda)".to_string()
                } else {
                    "Sem acesso externo (última sonda)".to_string()
                },
                endpoint: Some(log.endpoint.clone()),
                latency_ms: log.latency_ms,
                detail: log.detail.clone(),
            }
        } else {
            NetworkLayerProbe {
                layer: NetworkLayerKind::HostInternet,
                title: "1. Internet no Computador".to_string(),
                connected: false,
                status_label: "Aguardando verificação".to_string(),
                endpoint: Some("TCP 1.1.1.1:53 / 8.8.8.8:53".to_string()),
                latency_ms: None,
                detail: "Clique em 'Testar Conectividade Real' para testar o acesso externo do PC (sem jamais contatar servidores da Microsoft).".to_string(),
            }
        };

        let xenia_process = Self::evaluate_xenia_process_layer(netplay, live_session, &recent_logs);
        let peer_lan = self.evaluate_peer_lan_layer(netplay);
        let local_api_base_url = self.local_api_base_url();

        Ok(XboxNetworkStatusDto {
            checked_at,
            local_api_base_url,
            local_api_running: hub_local_api.connected,
            host_internet,
            xenia_process,
            hub_local_api,
            peer_lan,
            recent_logs,
        })
    }

    fn probe_host_internet_tcp(&self) -> NetworkLayerProbe {
        let targets: &[(&str, SocketAddr)] = &[
            ("1.1.1.1:53", SocketAddr::from(([1, 1, 1, 1], 53))),
            ("8.8.8.8:53", SocketAddr::from(([8, 8, 8, 8], 53))),
        ];
        let timeout = Duration::from_millis(1200);
        for (label, addr) in targets {
            let started = Instant::now();
            if StdTcpStream::connect_timeout(addr, timeout).is_ok() {
                let ms = started.elapsed().as_millis() as i64;
                let detail = format!(
                    "Conexão TCP real estabelecida com {label} em {ms}ms (verificação neutra; nenhum servidor Microsoft contatado)."
                );
                let _ = self.connected_repo.record_network_log(
                    NetworkLayerKind::HostInternet,
                    "TCP",
                    label,
                    Some(200),
                    Some(ms),
                    "ok",
                    &detail,
                );
                return NetworkLayerProbe {
                    layer: NetworkLayerKind::HostInternet,
                    title: "1. Internet no Computador".to_string(),
                    connected: true,
                    status_label: "Conectado".to_string(),
                    endpoint: Some((*label).to_string()),
                    latency_ms: Some(ms),
                    detail,
                };
            }
        }
        let detail = "Não foi possível abrir conexão TCP externa (computador offline, firewall ou sandbox de rede). Todos os serviços locais do Hub continuam operando normalmente.".to_string();
        let _ = self.connected_repo.record_network_log(
            NetworkLayerKind::HostInternet,
            "TCP",
            "1.1.1.1:53",
            None,
            None,
            "offline",
            &detail,
        );
        NetworkLayerProbe {
            layer: NetworkLayerKind::HostInternet,
            title: "1. Internet no Computador".to_string(),
            connected: false,
            status_label: "Offline / Bloqueado".to_string(),
            endpoint: Some("1.1.1.1:53".to_string()),
            latency_ms: None,
            detail,
        }
    }

    fn probe_hub_local_api_http(&self) -> NetworkLayerProbe {
        let Some(port) = self.local_api_port() else {
            return NetworkLayerProbe {
                layer: NetworkLayerKind::HubLocalApi,
                title: "3. Serviços Próprios do Hub (API Local)".to_string(),
                connected: false,
                status_label: "Parado".to_string(),
                endpoint: None,
                latency_ms: None,
                detail: "Servidor HTTP loopback do Universal Console Hub não está ativo."
                    .to_string(),
            };
        };
        let endpoint = format!("http://127.0.0.1:{port}/health");
        let started = Instant::now();
        let addr = SocketAddr::from(([127, 0, 0, 1], port));
        let ok = match StdTcpStream::connect_timeout(&addr, Duration::from_millis(800)) {
            Ok(mut stream) => {
                let _ = stream.set_read_timeout(Some(Duration::from_millis(800)));
                let _ = stream.set_write_timeout(Some(Duration::from_millis(800)));
                let req = format!(
                    "GET /health HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
                );
                if stream.write_all(req.as_bytes()).is_ok() {
                    let mut resp = [0u8; 256];
                    stream
                        .read(&mut resp)
                        .ok()
                        .is_some_and(|n| String::from_utf8_lossy(&resp[..n]).contains("200 OK"))
                } else {
                    false
                }
            }
            Err(_) => false,
        };
        let latency_ms = started.elapsed().as_millis() as i64;
        NetworkLayerProbe {
            layer: NetworkLayerKind::HubLocalApi,
            title: "3. Serviços Próprios do Hub (API Local)".to_string(),
            connected: ok,
            status_label: if ok {
                "Online (127.0.0.1)".to_string()
            } else {
                "Indisponível".to_string()
            },
            endpoint: Some(endpoint),
            latency_ms: Some(latency_ms),
            detail: if ok {
                format!(
                    "API HTTP/1.1 independente do Universal Console Hub respondendo em 127.0.0.1:{port} ({latency_ms}ms): /health, /api/v1/*, /players e /sessions (ponte Netplay)."
                )
            } else {
                "A sonda local em /health falhou.".to_string()
            },
        }
    }

    fn evaluate_xenia_process_layer(
        netplay: &crate::domain::xbox_live::XeniaNetplayCapabilityReport,
        live_session: Option<&ActiveSessionSnapshot>,
        recent_logs: &[crate::domain::xbox_connected::XboxNetworkLogEntry],
    ) -> NetworkLayerProbe {
        let xenia_running = live_session.is_some_and(|s| {
            s.phase == ActiveSessionPhase::Running && s.console_slug.as_deref() == Some("xbox360")
        });
        let last_console_log = recent_logs
            .iter()
            .find(|l| l.layer == NetworkLayerKind::XeniaProcess && l.outcome == "ok");
        if !netplay.xenia_configured {
            return NetworkLayerProbe {
                layer: NetworkLayerKind::XeniaProcess,
                title: "2. Conectividade do Processo Xenia".to_string(),
                connected: false,
                status_label: "Xenia não configurado".to_string(),
                endpoint: None,
                latency_ms: None,
                detail: "Configure xenia_canary.exe na página do Xbox 360 para auditar o suporte de rede do emulador.".to_string(),
            };
        }
        if netplay.supports_uch_live_bridge {
            let live_confirmed = last_console_log.is_some();
            return NetworkLayerProbe {
                layer: NetworkLayerKind::XeniaProcess,
                title: "2. Conectividade do Processo Xenia (In-Console Bridge)".to_string(),
                connected: xenia_running || live_confirmed,
                status_label: if xenia_running && live_confirmed {
                    "Conectado DENTRO do Xbox 360 (UCH Live Bridge)".to_string()
                } else if live_confirmed {
                    "Integrado e verificado (UCH Live Bridge)".to_string()
                } else {
                    "Pronto para boot (UCH Live Bridge)".to_string()
                },
                endpoint: last_console_log.map(|l| l.endpoint.clone()),
                latency_ms: last_console_log.and_then(|l| l.latency_ms),
                detail: if let Some(log) = last_console_log {
                    format!(
                        "Build '{}' comunicando diretamente com o Hub de dentro do Xbox 360 (última chamada: {} {} em {}).",
                        netplay.build_variant, log.method, log.endpoint, log.timestamp
                    )
                } else {
                    format!(
                        "Build '{}' compilado com UCH Live Bridge: ao iniciar o Xbox 360, Dashboard Metro 17559 e Xbox Guide consultam o Hub em 127.0.0.1 automaticamente.",
                        netplay.build_variant
                    )
                },
            };
        }
        if netplay.supports_netplay_api {
            let api = netplay.api_address.clone();
            return NetworkLayerProbe {
                layer: NetworkLayerKind::XeniaProcess,
                title: "2. Conectividade do Processo Xenia".to_string(),
                connected: xenia_running || api.is_some(),
                status_label: if xenia_running {
                    "Em execução (Fork Netplay)".to_string()
                } else {
                    "Pronto (Fork Netplay)".to_string()
                },
                endpoint: api,
                latency_ms: None,
                detail: format!(
                    "Build '{}' suporta `api_address` / Xenia-WebServices e pode apontar para a API local do Hub.",
                    netplay.build_variant
                ),
            };
        }
        NetworkLayerProbe {
            layer: NetworkLayerKind::XeniaProcess,
            title: "2. Conectividade do Processo Xenia".to_string(),
            connected: false,
            status_label: if xenia_running {
                "Em execução (Sem XOnline / Netplay)".to_string()
            } else {
                "Limitado ao build Guide LLE".to_string()
            },
            endpoint: None,
            latency_ms: None,
            detail: format!(
                "Build '{}' mantém Dashboard Metro e Guide LLE nativos, porém stubs XLiveBaseLogonGetHR/XSessionCreate retornam 'implemented in netplay' e não há `api_address`. A comunicação Hub ↔ Xenia ocorre via arquivos nativos (slot 0, .toml e watcher .gpd ao vivo).",
                netplay.build_variant
            ),
        }
    }

    fn evaluate_peer_lan_layer(
        &self,
        netplay: &crate::domain::xbox_live::XeniaNetplayCapabilityReport,
    ) -> NetworkLayerProbe {
        let open_sessions = self
            .live_repo
            .list_sessions()
            .map(|list| {
                list.into_iter()
                    .filter(|s| s.status.as_str() != "closed")
                    .count()
            })
            .unwrap_or(0);
        if let Some(lan) = self.lan_bridge.as_ref() {
            if let Ok(ov) = lan.get_overview(None) {
                let paired_online = ov
                    .peers
                    .iter()
                    .filter(|p| {
                        p.trust_status == crate::domain::xbox_lan::LanTrustStatus::Paired
                            && p.is_online
                    })
                    .count();
                let paired_total = ov
                    .peers
                    .iter()
                    .filter(|p| p.trust_status == crate::domain::xbox_lan::LanTrustStatus::Paired)
                    .count();
                let lan_open_sessions = ov
                    .lan_sessions
                    .iter()
                    .filter(|s| s.status != "closed")
                    .count();
                let total_open = open_sessions + lan_open_sessions;
                return NetworkLayerProbe {
                    layer: NetworkLayerKind::PeerLan,
                    title: "4. Rede LAN Universal + System Link".to_string(),
                    connected: ov.lan_server_running && ov.discovery_running,
                    status_label: if paired_online > 0 {
                        format!(
                            "LAN ativa ({paired_online} pareado(s) online, {total_open} salas)"
                        )
                    } else if ov.lan_server_running {
                        format!(
                            "LAN ativa ({} descoberto(s), {paired_total} pareado(s), {total_open} salas)",
                            ov.peers.len()
                        )
                    } else {
                        "Servidor LAN parado".to_string()
                    },
                    endpoint: Some(format!(
                        "{}:{} (UDP {} / System Link {})",
                        ov.identity.local_lan_ip,
                        ov.identity.lan_http_port,
                        ov.identity.discovery_port,
                        ov.identity.system_link_port
                    )),
                    latency_ms: None,
                    detail: format!(
                        "Instalação '{}' ({}) com descoberta UDP multicast/broadcast, pareamento por PIN + HMAC-SHA256 e transporte System Link UDP na porta {}.",
                        ov.identity.display_name,
                        ov.identity.identity_fingerprint,
                        ov.identity.system_link_port
                    ),
                };
            }
        }
        if netplay.supports_system_link_lan || netplay.supports_netplay_api {
            NetworkLayerProbe {
                layer: NetworkLayerKind::PeerLan,
                title: "4. Conectividade Entre Consoles / Usuários".to_string(),
                connected: true,
                status_label: format!("LAN / Netplay pronto ({open_sessions} salas ativas)"),
                endpoint: netplay.api_address.clone(),
                latency_ms: None,
                detail: "Suporte a System Link LAN / Netplay detectado no .toml do Xenia junto às salas do Hub.".to_string(),
            }
        } else {
            NetworkLayerProbe {
                layer: NetworkLayerKind::PeerLan,
                title: "4. Conectividade Entre Consoles / Usuários".to_string(),
                connected: false,
                status_label: format!("Apenas Grupo Local no Hub ({open_sessions} salas)"),
                endpoint: self.local_api_base_url().map(|u| format!("{u}/sessions")),
                latency_ms: None,
                detail: "Camada LAN Hub-to-Hub inativa nesta instância.".to_string(),
            }
        }
    }

    // -------------------------------------------------------------------------
    // Auth, Avatar, Privacy, Favorites, Friend Requests & Comparison
    // -------------------------------------------------------------------------

    pub fn issue_auth_token(
        &self,
        profile_id: &str,
        device_label: &str,
        ttl_days: Option<i64>,
    ) -> Result<IssuedXboxAuthTokenDto, DomainError> {
        let raw_token = format!(
            "uch_xl_{}{}",
            Uuid::new_v4().simple(),
            Uuid::new_v4().simple()
        );
        let session = self.connected_repo.create_auth_session(
            profile_id,
            &raw_token,
            device_label,
            ttl_days.unwrap_or(30),
        )?;
        Ok(IssuedXboxAuthTokenDto {
            session,
            bearer_token: raw_token,
        })
    }

    pub fn revoke_auth_session(&self, session_id: &str) -> Result<bool, DomainError> {
        self.connected_repo.revoke_auth_session(session_id)
    }

    pub fn list_auth_sessions(
        &self,
        profile_id: &str,
    ) -> Result<Vec<XboxAuthSessionRecord>, DomainError> {
        self.connected_repo.list_auth_sessions(profile_id)
    }

    pub fn save_avatar(
        &self,
        req: SaveXboxAvatarRequest,
    ) -> Result<XboxAvatarProfileRecord, DomainError> {
        let (xenia_root, xenia_exe) = self.resolve_configured_xenia();
        let netplay = XeniaCanaryAdapter::detect_netplay_and_avatar_capabilities(
            xenia_root.as_deref(),
            xenia_exe.as_deref(),
        );
        let native_editor = xenia_root
            .as_deref()
            .and_then(XeniaCanaryAdapter::find_native_avatar_editor)
            .map(|p| p.to_string_lossy().to_string());
        self.connected_repo.upsert_avatar(
            &SaveXboxAvatarInput {
                profile_id: req.profile_id,
                body_type: req.body_type,
                skin_tone: req.skin_tone,
                hair_style: req.hair_style,
                hair_color: req.hair_color,
                eye_style: req.eye_style,
                eye_color: req.eye_color,
                facial_hair: req.facial_hair,
                outfit_style: req.outfit_style,
                outfit_color: req.outfit_color,
                bottom_style: req.bottom_style,
                bottom_color: req.bottom_color,
                accessory: req.accessory,
                accessory_color: req.accessory_color,
                expression: req.expression,
                backdrop_theme: req.backdrop_theme,
            },
            netplay.avatar_asset_pack_detected,
            native_editor,
        )
    }

    pub fn save_privacy(
        &self,
        req: SaveXboxPrivacyRequest,
    ) -> Result<XboxProfilePrivacyRecord, DomainError> {
        self.connected_repo.upsert_privacy(&SaveXboxPrivacyInput {
            profile_id: req.profile_id,
            online_status_visibility: req.online_status_visibility,
            friends_list_visibility: req.friends_list_visibility,
            achievements_visibility: req.achievements_visibility,
            allow_messages_from: req.allow_messages_from,
            allow_session_invites: req.allow_session_invites,
            network_mode: req.network_mode,
            preferred_endpoint: req.preferred_endpoint,
        })
    }

    pub fn toggle_favorite_title(
        &self,
        profile_id: &str,
        title_id_hex: &str,
        game_id: Option<&str>,
        title_name: &str,
    ) -> Result<bool, DomainError> {
        self.connected_repo
            .toggle_favorite_title(profile_id, title_id_hex, game_id, title_name)
    }

    pub fn list_favorite_titles(
        &self,
        profile_id: &str,
    ) -> Result<Vec<XboxProfileFavoriteTitle>, DomainError> {
        self.connected_repo.list_favorite_titles(profile_id)
    }

    pub fn send_friend_request(
        &self,
        sender_profile_id: &str,
        recipient_profile_id: &str,
        message: &str,
    ) -> Result<XboxFriendRequestRecord, DomainError> {
        self.connected_repo
            .send_friend_request(sender_profile_id, recipient_profile_id, message)
    }

    pub fn respond_friend_request(
        &self,
        request_id: &str,
        actor_profile_id: &str,
        action: &str,
    ) -> Result<XboxFriendRequestRecord, DomainError> {
        self.connected_repo
            .respond_friend_request(request_id, actor_profile_id, action)
    }

    pub fn compare_achievements(
        &self,
        profile_a_id: &str,
        profile_b_id: &str,
    ) -> Result<XboxAchievementComparisonDto, DomainError> {
        self.connected_repo
            .compare_profile_achievements(profile_a_id, profile_b_id)
    }

    // -------------------------------------------------------------------------
    // Universal Marketplace & Real Resumable Download / Verify / Install Engine
    // -------------------------------------------------------------------------

    pub fn register_marketplace_item(
        &self,
        req: RegisterMarketplaceItemRequest,
    ) -> Result<MarketplaceItemRecord, DomainError> {
        let raw_url = req.download_url.trim();
        if raw_url.is_empty() {
            return Err(DomainError::Validation(
                "informe um caminho de arquivo local autorizado ou URL http:// válida".to_string(),
            ));
        }

        let mut inspected_stfs = None;
        let (source_origin, normalized_url, size_bytes, computed_sha) =
            if raw_url.starts_with("http://") {
                (
                    "authorized_http_source".to_string(),
                    raw_url.to_string(),
                    0i64,
                    req.sha256_expected.clone().unwrap_or_default(),
                )
            } else if raw_url.starts_with("hub://") {
                (
                    "hub_catalog".to_string(),
                    raw_url.to_string(),
                    0i64,
                    req.sha256_expected.clone().unwrap_or_default(),
                )
            } else {
                let candidate = raw_url.strip_prefix("file://").unwrap_or(raw_url);
                let valid = SecurityManager::validate_existing_file(Path::new(candidate))?;
                let (sha, len) = SecurityManager::compute_sha256_streaming(&valid)?;
                inspected_stfs = inspect_xbox_package_file(&valid);
                let expected = req
                    .sha256_expected
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .unwrap_or(sha);
                (
                    "user_local_source".to_string(),
                    valid.to_string_lossy().to_string(),
                    i64::try_from(len).unwrap_or(i64::MAX),
                    expected,
                )
            };

        let effective_title_id = req
            .title_id_hex
            .clone()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| {
                inspected_stfs
                    .as_ref()
                    .and_then(|m| m.title_id_hex.clone())
            });
        let media_id_hex = inspected_stfs.as_ref().and_then(|m| m.media_id_hex.clone());
        let content_id_hex = inspected_stfs
            .as_ref()
            .map(|m| m.content_id_hex.clone())
            .filter(|s| !s.is_empty());
        let stfs_content_type_hex = inspected_stfs
            .as_ref()
            .map(|m| m.content_type_hex.clone());
        let original_filename = inspected_stfs
            .as_ref()
            .map(|m| m.original_filename.clone())
            .filter(|n| is_safe_xbox_package_filename(n));
        let compatibility_status = inspected_stfs
            .as_ref()
            .map(|m| m.compatibility_status.clone())
            .unwrap_or_else(|| "compatible_hub".to_string());
        let compat_note = req
            .xenia_compatibility_note
            .filter(|s| !s.trim().is_empty())
            .or_else(|| inspected_stfs.as_ref().map(|m| m.compatibility_note.clone()))
            .unwrap_or_else(|| {
                "Conteúdo autorizado fornecido pelo usuário, verificado via SHA-256.".to_string()
            });
        let version = req
            .version
            .filter(|s| !s.trim().is_empty())
            .or_else(|| inspected_stfs.as_ref().map(|m| m.version.clone()))
            .unwrap_or_else(|| "1.0.0".to_string());
        let publisher = req
            .publisher
            .filter(|s| !s.trim().is_empty())
            .or_else(|| inspected_stfs.as_ref().and_then(|m| m.publisher.clone()))
            .unwrap_or_else(|| "Fonte Autorizada do Usuário".to_string());
        let dependencies = match effective_title_id.as_deref() {
            Some(tid) if matches!(
                req.content_type,
                MarketplaceContentType::Dlc | MarketplaceContentType::TitleUpdate
            ) =>
            {
                vec![format!("Jogo base Xbox 360 Title ID {tid}")]
            }
            _ => Vec::new(),
        };

        self.connected_repo
            .register_marketplace_item(&RegisterMarketplaceItemInput {
                slug: req.slug,
                title: req.title,
                subtitle: req.subtitle.unwrap_or_default(),
                description: req.description.unwrap_or_default(),
                publisher,
                content_type: req.content_type,
                category: req.category.unwrap_or_else(|| "Autorizado".to_string()),
                title_id_hex: effective_title_id,
                media_id_hex,
                content_id_hex,
                stfs_content_type_hex,
                original_filename,
                dependencies,
                compatibility_status,
                avatar_offer_id_hex: None,
                avatar_asset_guid: None,
                is_available: true,
                version,
                price_label: "Grátis (Universal Live)".to_string(),
                is_free: true,
                file_size_bytes: size_bytes,
                sha256_expected: computed_sha,
                download_url: normalized_url,
                cover_path: None,
                screenshots: Vec::new(),
                xenia_compatibility_note: compat_note,
                install_target_kind: req.install_target_kind,
                source_origin,
                payload_metadata_json: "{}".to_string(),
            })
    }

    /// Scans user-supplied legal Xbox 360 STFS/SVOD packages from `hdd/Partition1/MarketplacePackages/`
    /// and `hdd/Partition1/Content/0000000000000000/`, indexing real packages into SQLite without
    /// ever fabricating fictional products or modifying proprietary files.
    pub fn sync_local_xbox360_packages(&self) -> Result<usize, DomainError> {
        let (xenia_root_opt, _) = self.resolve_configured_xenia();
        let Some(xenia_root) = xenia_root_opt else {
            return Ok(0);
        };
        let discovered = scan_local_xbox360_packages(&xenia_root);
        let mut synced = 0usize;
        for pkg in discovered {
            let meta = &pkg.metadata;
            let Some(tid) = meta.title_id_hex.as_deref() else {
                continue;
            };
            let id_basis = if !meta.content_id_hex.is_empty() {
                &meta.content_id_hex[..meta.content_id_hex.len().min(12)]
            } else {
                &meta.original_filename
            };
            let raw_slug = format!(
                "x360-{}-{}-{}",
                tid.to_ascii_lowercase(),
                meta.content_type_hex.to_ascii_lowercase(),
                id_basis
                    .chars()
                    .filter(|c| c.is_ascii_alphanumeric())
                    .collect::<String>()
                    .to_ascii_lowercase()
            );
            let slug = raw_slug.chars().take(72).collect::<String>();
            let title = meta
                .display_name
                .clone()
                .or_else(|| meta.title_name.clone())
                .unwrap_or_else(|| meta.original_filename.clone());
            let subtitle = format!(
                "{} • Title ID {} • {}",
                meta.category_pt, tid, meta.magic
            );
            let description = meta.description.clone().unwrap_or_else(|| {
                format!(
                    "Pacote Xbox 360 real ({} {}, tipo {}) fornecido localmente pelo usuário.",
                    meta.magic, meta.volume_type, meta.content_type_hex
                )
            });

            if pkg.is_installed_on_hdd {
                let sha = SecurityManager::compute_sha256_streaming(Path::new(&pkg.file_path))
                    .map(|(h, _)| h)
                    .unwrap_or_default();
                let _ = self
                    .connected_repo
                    .record_installed_package(&RecordInstalledPackageInput {
                        profile_id: None,
                        marketplace_item_id: None,
                        title_id_hex: tid.to_string(),
                        media_id_hex: meta.media_id_hex.clone(),
                        content_id_hex: meta.content_id_hex.clone(),
                        stfs_content_type_hex: meta.content_type_hex.clone(),
                        display_name: title.clone(),
                        publisher: meta.publisher.clone().unwrap_or_default(),
                        original_filename: meta.original_filename.clone(),
                        installed_path: pkg.file_path.clone(),
                        backup_path: None,
                        file_size_bytes: i64::try_from(meta.file_size_bytes).unwrap_or(0),
                        sha256: sha,
                        signature_kind: meta.magic.clone(),
                        recognition_status: if meta.compatibility_status == "drm_license_required" {
                            "blocked_by_drm".to_string()
                        } else {
                            "installed_unverified".to_string()
                        },
                        recognition_detail: meta.compatibility_note.clone(),
                    });
            } else if self
                .connected_repo
                .get_marketplace_item_by_slug(&slug, None)?
                .is_none()
            {
                let (sha, len) =
                    SecurityManager::compute_sha256_streaming(Path::new(&pkg.file_path))
                        .unwrap_or_else(|_| (String::new(), meta.file_size_bytes));
                let deps = if matches!(
                    meta.marketplace_content_type,
                    MarketplaceContentType::Dlc | MarketplaceContentType::TitleUpdate
                ) {
                    vec![format!("Jogo base Xbox 360 Title ID {tid}")]
                } else {
                    Vec::new()
                };
                if self
                    .connected_repo
                    .register_marketplace_item(&RegisterMarketplaceItemInput {
                        slug,
                        title,
                        subtitle,
                        description,
                        publisher: meta
                            .publisher
                            .clone()
                            .unwrap_or_else(|| "Pacote Legal do Usuário".to_string()),
                        content_type: meta.marketplace_content_type,
                        category: meta.category_pt.clone(),
                        title_id_hex: Some(tid.to_string()),
                        media_id_hex: meta.media_id_hex.clone(),
                        content_id_hex: (!meta.content_id_hex.is_empty())
                            .then(|| meta.content_id_hex.clone()),
                        stfs_content_type_hex: Some(meta.content_type_hex.clone()),
                        original_filename: Some(meta.original_filename.clone()),
                        dependencies: deps,
                        compatibility_status: meta.compatibility_status.clone(),
                        avatar_offer_id_hex: None,
                        avatar_asset_guid: None,
                        is_available: true,
                        version: meta.version.clone(),
                        price_label: "Grátis (Universal Live)".to_string(),
                        is_free: true,
                        file_size_bytes: i64::try_from(len).unwrap_or(0),
                        sha256_expected: sha,
                        download_url: pkg.file_path.clone(),
                        cover_path: None,
                        screenshots: Vec::new(),
                        xenia_compatibility_note: meta.compatibility_note.clone(),
                        install_target_kind: meta.install_target_kind.clone(),
                        source_origin: "user_local_source".to_string(),
                        payload_metadata_json: serde_json::json!({
                            "magic": meta.magic,
                            "volumeType": meta.volume_type,
                            "stfsContentType": meta.content_type_hex,
                            "contentIdHex": meta.content_id_hex,
                            "hasThumbnailPng": meta.has_thumbnail_png,
                        })
                        .to_string(),
                    })
                    .is_ok()
                {
                    synced += 1;
                }
            }
        }
        Ok(synced)
    }

    pub fn acquire_marketplace_item(
        &self,
        profile_id: &str,
        marketplace_item_id: &str,
    ) -> Result<MarketplaceItemRecord, DomainError> {
        self.acquire_marketplace_item_with_source(
            profile_id,
            marketplace_item_id,
            "universal_live_marketplace",
        )
    }

    pub fn acquire_marketplace_item_with_source(
        &self,
        profile_id: &str,
        marketplace_item_id: &str,
        acquisition_source: &str,
    ) -> Result<MarketplaceItemRecord, DomainError> {
        let item = self
            .connected_repo
            .get_marketplace_item(marketplace_item_id, Some(profile_id))?;
        if !item.is_available {
            return Err(DomainError::Validation(format!(
                "item '{}' não está disponível para aquisição no momento",
                item.title
            )));
        }
        // Universal Live strictly enforces $0 / Grátis (0 MSP) — zero billing or payments.
        self.connected_repo
            .acquire_entitlement(profile_id, marketplace_item_id)?;
        let _ = self
            .connected_repo
            .record_acquisition(&RecordAcquisitionInput {
                profile_id: profile_id.to_string(),
                item_key: format!("mkt:{}", item.id),
                marketplace_item_id: Some(item.id.clone()),
                avatar_offer_id_hex: item.avatar_offer_id_hex.clone(),
                title: item.title.clone(),
                content_type: item.content_type,
                category: item.category.clone(),
                title_id_hex: item.title_id_hex.clone(),
                media_id_hex: item.media_id_hex.clone(),
                acquisition_source: acquisition_source.to_string(),
                install_status: if item.installed_version.is_some() {
                    "installed".to_string()
                } else {
                    "acquired".to_string()
                },
                installed_path: None,
                sha256_verified: None,
            });
        // Unify Avatar Store inventory if this Marketplace item is an Avatar Item
        if item.content_type == MarketplaceContentType::AvatarItem {
            if let Some(offer_hex) = item.avatar_offer_id_hex.as_deref() {
                let phase7_repo = XboxPhase7Repository::new(self.connected_repo_db());
                let _ = phase7_repo.upsert_avatar_inventory_item(&UpsertAvatarItemInput {
                    profile_id: profile_id.to_string(),
                    asset_id_hex: offer_hex.to_string(),
                    title_id_hex: item
                        .title_id_hex
                        .clone()
                        .unwrap_or_else(|| "584D07D1".to_string()),
                    category: "costume".to_string(),
                    subcategory: "marketplace_unified".to_string(),
                    name: item.title.clone(),
                    source_origin: if item.source_origin == "user_local_source" {
                        "local_stfs_9000".to_string()
                    } else {
                        "hub_catalog".to_string()
                    },
                    stfs_path: None,
                    is_equipped: false,
                });
            }
        }
        self.connected_repo
            .get_marketplace_item(marketplace_item_id, Some(profile_id))
    }

    pub fn list_marketplace_acquisitions(
        &self,
        profile_id: &str,
    ) -> Result<Vec<MarketplaceAcquisitionRecord>, DomainError> {
        self.connected_repo.list_acquisitions(profile_id)
    }

    pub fn list_installed_xbox_packages(
        &self,
        title_id_hex: Option<&str>,
    ) -> Result<Vec<InstalledXboxPackageRecord>, DomainError> {
        self.connected_repo.list_installed_packages(title_id_hex)
    }

    pub fn list_downloads(
        &self,
        profile_id: Option<&str>,
    ) -> Result<Vec<XboxDownloadRecord>, DomainError> {
        self.connected_repo.list_downloads(profile_id)
    }

    pub fn start_download(
        &self,
        profile_id: &str,
        marketplace_item_id: &str,
    ) -> Result<XboxDownloadRecord, DomainError> {
        self.start_download_with_limit(profile_id, marketplace_item_id, None)
    }

    /// Starts a real resumable download with duplicate prevention, `Preparando -> Baixando`
    /// transitions, transfer speed tracking, and HTTP `Range: bytes=<offset>-` resumption.
    pub fn start_download_with_limit(
        &self,
        profile_id: &str,
        marketplace_item_id: &str,
        max_bytes_this_pass: Option<usize>,
    ) -> Result<XboxDownloadRecord, DomainError> {
        let item = self.acquire_marketplace_item(profile_id, marketplace_item_id)?;

        // Duplicate download prevention: reuse any active or paused download for (profile, item)
        if let Some(existing) = self
            .connected_repo
            .find_active_download(profile_id, marketplace_item_id)?
        {
            if existing.status == DownloadStatus::Paused {
                let _ = self.connected_repo.increment_download_attempt(&existing.id);
                return self.execute_download_pass(&existing.id, max_bytes_this_pass);
            }
            return Ok(existing);
        }

        fs::create_dir_all(&self.downloads_dir).map_err(|e| {
            DomainError::Io(format!(
                "falha ao criar diretório de downloads '{}': {e}",
                self.downloads_dir.display()
            ))
        })?;

        let resolved_url = self.resolve_download_url(&item.download_url)?;
        let temp_file_name = format!("{}_{}.part", item.slug, Uuid::new_v4().simple());
        let temp_path =
            SecurityManager::ensure_within_base(&self.downloads_dir, Path::new(&temp_file_name))?;

        let rec = self
            .connected_repo
            .create_download(&CreateXboxDownloadInput {
                profile_id: profile_id.to_string(),
                marketplace_item_id: item.id.clone(),
                title: item.title.clone(),
                content_type: item.content_type,
                source_url: resolved_url,
                local_temp_path: temp_path.to_string_lossy().to_string(),
                total_bytes: item.file_size_bytes,
                expected_sha256: item.sha256_expected.clone(),
            })?;

        self.execute_download_pass(&rec.id, max_bytes_this_pass)
    }

    pub fn pause_download(&self, download_id: &str) -> Result<XboxDownloadRecord, DomainError> {
        if let Ok(guard) = self.download_controls.lock() {
            if let Some(flag) = guard.get(download_id) {
                flag.store(CTRL_PAUSE, Ordering::Release);
            }
        }
        let rec = self.connected_repo.get_download(download_id)?;
        if matches!(
            rec.status,
            DownloadStatus::Queued
                | DownloadStatus::Preparing
                | DownloadStatus::Downloading
                | DownloadStatus::Paused
        ) {
            self.connected_repo
                .mark_download_status(download_id, DownloadStatus::Paused, None)
        } else {
            Ok(rec)
        }
    }

    pub fn resume_download(&self, download_id: &str) -> Result<XboxDownloadRecord, DomainError> {
        let rec = self.connected_repo.get_download(download_id)?;
        if matches!(
            rec.status,
            DownloadStatus::Completed | DownloadStatus::Installed
        ) {
            return Ok(rec);
        }
        if rec.status == DownloadStatus::Cancelled {
            return Err(DomainError::Validation(
                "download cancelado não pode ser retomado — inicie um novo download".to_string(),
            ));
        }
        let _ = self.connected_repo.increment_download_attempt(download_id);
        self.execute_download_pass(download_id, None)
    }

    pub fn cancel_download(&self, download_id: &str) -> Result<XboxDownloadRecord, DomainError> {
        if let Ok(guard) = self.download_controls.lock() {
            if let Some(flag) = guard.get(download_id) {
                flag.store(CTRL_CANCEL, Ordering::Release);
            }
        }
        let rec = self.connected_repo.get_download(download_id)?;
        if !rec.local_temp_path.is_empty() {
            let p = PathBuf::from(&rec.local_temp_path);
            if p.is_file() {
                let _ = fs::remove_file(p);
            }
        }
        self.connected_repo
            .mark_download_status(download_id, DownloadStatus::Cancelled, None)
    }

    pub fn install_download(&self, download_id: &str) -> Result<XboxDownloadRecord, DomainError> {
        let rec = self.connected_repo.get_download(download_id)?;
        if !matches!(
            rec.status,
            DownloadStatus::Completed | DownloadStatus::Installed
        ) || !rec.integrity_verified
        {
            return Err(DomainError::Validation(
                "o download precisa ser concluído e validado por SHA-256 antes da instalação"
                    .to_string(),
            ));
        }

        let verified_path =
            SecurityManager::validate_existing_file(Path::new(&rec.local_temp_path))?;
        let item = self
            .connected_repo
            .get_marketplace_item(&rec.marketplace_item_id, Some(&rec.profile_id))?;

        let _ = self.connected_repo.mark_download_status(
            download_id,
            DownloadStatus::Installing,
            None,
        );

        let (installed_path, backup_path): (String, Option<String>) =
            match item.install_target_kind.as_str() {
                "hub_avatar_item" => {
                    let mut slots: Vec<String> = Vec::new();
                    if let Ok(val) =
                        serde_json::from_str::<serde_json::Value>(&item.payload_metadata_json)
                    {
                        if let Some(arr) = val.get("unlockItems").and_then(|v| v.as_array()) {
                            for x in arr {
                                if let Some(s) = x.as_str() {
                                    slots.push(s.to_string());
                                }
                            }
                        }
                    }
                    if let Ok(raw) = fs::read_to_string(&verified_path) {
                        if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
                            if let Some(arr) = val.get("unlockSlots").and_then(|v| v.as_array()) {
                                for x in arr {
                                    if let Some(s) = x.as_str() {
                                        slots.push(s.to_string());
                                    }
                                }
                            }
                        }
                    }
                    if slots.is_empty() {
                        slots.push(item.slug.clone());
                    }
                    self.connected_repo
                        .unlock_avatar_items(&rec.profile_id, &slots)?;
                    (format!("hub://avatar-wardrobe/{}", item.slug), None)
                }
                "hub_theme_package" => {
                    let stage_dir = self
                        .downloads_dir
                        .join(format!("theme_stage_{}", Uuid::new_v4().simple()));
                    fs::create_dir_all(&stage_dir).map_err(|e| {
                        DomainError::Io(format!("falha ao preparar pasta do tema: {e}"))
                    })?;
                    let stage_manifest = stage_dir.join("theme.json");
                    fs::copy(&verified_path, &stage_manifest)
                        .map_err(|e| DomainError::Io(format!("falha ao copiar theme.json: {e}")))?;
                    let imported = self.theme_service.import_theme_package(&stage_dir);
                    let _ = fs::remove_dir_all(&stage_dir);
                    let pkg = imported?;
                    (pkg.installed_dir, None)
                }
                "xenia_title_update" | "xenia_content_package" | "xenia_game_folder" => {
                    let (xenia_root, _) = self.resolve_configured_xenia();
                    let root = xenia_root.ok_or_else(|| {
                        DomainError::Validation(
                        "configure o Xenia Canary antes de instalar conteúdo na pasta do emulador"
                            .to_string(),
                    )
                    })?;
                    let layout = XeniaCanaryAdapter::resolve_storage_layout(&root);
                    let parsed_pkg = inspect_xbox_package_file(&verified_path);
                    let tid = parsed_pkg
                        .as_ref()
                        .and_then(|m| m.title_id_hex.as_deref())
                        .or(item.title_id_hex.as_deref())
                        .ok_or_else(|| {
                            DomainError::Validation(
                                "Title ID (8 hex) obrigatório para instalar conteúdo na pasta do Xenia"
                                    .to_string(),
                            )
                        })?;
                    let stfs_ct_hex = parsed_pkg
                        .as_ref()
                        .map(|m| m.content_type_hex.as_str())
                        .or(item.stfs_content_type_hex.as_deref());
                    let subdir =
                        resolve_hdd_subdir_for_target(&item.install_target_kind, stfs_ct_hex);

                    // Prefer authentic virtual Xbox 360 HDD (`hdd/Partition1/Content/`) when present
                    // (LLE xam.xex), falling back to `content/` for standard HLE Xenia setups.
                    let target_content_root = layout
                        .virtual_hdd_content_dir
                        .as_ref()
                        .filter(|p| p.is_dir())
                        .unwrap_or(&layout.content_dir);

                    fs::create_dir_all(target_content_root).map_err(|e| {
                        DomainError::Io(format!(
                            "falha ao garantir pasta content do Xenia '{}': {e}",
                            target_content_root.display()
                        ))
                    })?;

                    // Preserve authentic Xbox 360 package filename / Content ID without blind renaming.
                    let safe_name = if let Some(ref pkg) = parsed_pkg {
                        if let Some(orig) = item
                            .original_filename
                            .as_deref()
                            .filter(|n| is_safe_xbox_package_filename(n))
                        {
                            orig.to_string()
                        } else if !pkg.content_id_hex.is_empty() {
                            pkg.content_id_hex.clone()
                        } else {
                            sanitize_download_filename(&item.slug, &item.version)
                        }
                    } else if let Some(orig) = item
                        .original_filename
                        .as_deref()
                        .filter(|n| is_safe_xbox_package_filename(n))
                    {
                        orig.to_string()
                    } else {
                        sanitize_download_filename(&item.slug, &item.version)
                    };

                    let rel_target = PathBuf::from("0000000000000000")
                        .join(tid)
                        .join(subdir)
                        .join(&safe_name);
                    let final_target =
                        SecurityManager::ensure_within_base(target_content_root, &rel_target)?;
                    if let Some(parent) = final_target.parent() {
                        fs::create_dir_all(parent).map_err(|e| {
                            DomainError::Io(format!(
                                "falha ao criar pasta de conteúdo Xenia '{}': {e}",
                                parent.display()
                            ))
                        })?;
                    }
                    let backup = if final_target.is_file() {
                        let ts = std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .map(|d| d.as_secs())
                            .unwrap_or(0);
                        let bak_name = format!("{safe_name}.bak.{ts}");
                        let bak_path = final_target.with_file_name(bak_name);
                        fs::copy(&final_target, &bak_path).map_err(|e| {
                            DomainError::Io(format!(
                                "falha ao criar backup obrigatório '{}': {e}",
                                bak_path.display()
                            ))
                        })?;
                        Some(bak_path.to_string_lossy().to_string())
                    } else {
                        None
                    };
                    // Byte-for-byte copy preserving original package untouched
                    fs::copy(&verified_path, &final_target).map_err(|e| {
                        DomainError::Io(format!(
                            "falha ao instalar conteúdo verificado em '{}': {e}",
                            final_target.display()
                        ))
                    })?;

                    let installed_str = final_target.to_string_lossy().to_string();
                    let final_len = fs::metadata(&final_target).map(|m| m.len()).unwrap_or(0);
                    let sig_kind = parsed_pkg
                        .as_ref()
                        .map(|m| m.magic.clone())
                        .unwrap_or_else(|| "RAW".to_string());
                    let rec_status = if parsed_pkg
                        .as_ref()
                        .is_some_and(|m| m.compatibility_status == "drm_license_required")
                    {
                        "blocked_by_drm".to_string()
                    } else {
                        "installed_unverified".to_string()
                    };
                    let rec_detail = parsed_pkg
                        .as_ref()
                        .map(|m| m.compatibility_note.clone())
                        .unwrap_or_else(|| {
                            format!(
                                "Instalado com verificação SHA-256 em Content/0000000000000000/{tid}/{subdir}/{safe_name}"
                            )
                        });
                    let _ = self
                        .connected_repo
                        .record_installed_package(&RecordInstalledPackageInput {
                            profile_id: Some(rec.profile_id.clone()),
                            marketplace_item_id: Some(item.id.clone()),
                            title_id_hex: tid.to_string(),
                            media_id_hex: parsed_pkg
                                .as_ref()
                                .and_then(|m| m.media_id_hex.clone())
                                .or_else(|| item.media_id_hex.clone()),
                            content_id_hex: parsed_pkg
                                .as_ref()
                                .map(|m| m.content_id_hex.clone())
                                .or_else(|| item.content_id_hex.clone())
                                .unwrap_or_default(),
                            stfs_content_type_hex: subdir.to_string(),
                            display_name: parsed_pkg
                                .as_ref()
                                .and_then(|m| m.display_name.clone())
                                .unwrap_or_else(|| item.title.clone()),
                            publisher: parsed_pkg
                                .as_ref()
                                .and_then(|m| m.publisher.clone())
                                .unwrap_or_else(|| item.publisher.clone()),
                            original_filename: safe_name.clone(),
                            installed_path: installed_str.clone(),
                            backup_path: backup.clone(),
                            file_size_bytes: i64::try_from(final_len).unwrap_or(0),
                            sha256: rec.actual_sha256.clone().unwrap_or_default(),
                            signature_kind: sig_kind,
                            recognition_status: rec_status,
                            recognition_detail: rec_detail,
                        });

                    // If STFS 0x00009000 Avatar Item, also register in unified Avatar Inventory!
                    if subdir == "00009000" {
                        let phase7_repo = XboxPhase7Repository::new(self.connected_repo_db());
                        let asset_id = parsed_pkg
                            .as_ref()
                            .map(|m| m.content_id_hex.clone())
                            .filter(|s| !s.is_empty())
                            .unwrap_or_else(|| safe_name.clone());
                        let _ = phase7_repo.upsert_avatar_inventory_item(&UpsertAvatarItemInput {
                            profile_id: rec.profile_id.clone(),
                            asset_id_hex: asset_id,
                            title_id_hex: tid.to_string(),
                            category: "costume".to_string(),
                            subcategory: "stfs_00009000".to_string(),
                            name: item.title.clone(),
                            source_origin: "local_stfs_9000".to_string(),
                            stfs_path: Some(installed_str.clone()),
                            is_equipped: false,
                        });
                    }

                    (installed_str, backup)
                }
                _ => (verified_path.to_string_lossy().to_string(), None),
            };

        self.connected_repo.mark_entitlement_installed(
            &rec.profile_id,
            &rec.marketplace_item_id,
            &item.version,
            &installed_path,
        )?;
        let _ = self
            .connected_repo
            .record_acquisition(&RecordAcquisitionInput {
                profile_id: rec.profile_id.clone(),
                item_key: format!("mkt:{}", item.id),
                marketplace_item_id: Some(item.id.clone()),
                avatar_offer_id_hex: item.avatar_offer_id_hex.clone(),
                title: item.title.clone(),
                content_type: item.content_type,
                category: item.category.clone(),
                title_id_hex: item.title_id_hex.clone(),
                media_id_hex: item.media_id_hex.clone(),
                acquisition_source: "universal_live_marketplace".to_string(),
                install_status: "installed".to_string(),
                installed_path: Some(installed_path.clone()),
                sha256_verified: rec.actual_sha256.clone(),
            });
        self.connected_repo.mark_download_installed(
            download_id,
            &installed_path,
            backup_path.as_deref(),
        )
    }

    fn connected_repo_db(&self) -> DatabaseManager {
        self.connected_repo.db_clone()
    }

    // -------------------------------------------------------------------------
    // Internal Resumable Transfer & SHA-256 Verification
    // -------------------------------------------------------------------------

    fn execute_download_pass(
        &self,
        download_id: &str,
        max_bytes_this_pass: Option<usize>,
    ) -> Result<XboxDownloadRecord, DomainError> {
        let rec = self.connected_repo.get_download(download_id)?;
        let ctrl = Arc::new(AtomicU8::new(CTRL_RUNNING));
        if let Ok(mut map) = self.download_controls.lock() {
            map.insert(download_id.to_string(), Arc::clone(&ctrl));
        }

        let result = self.run_transfer_and_verify(&rec, &ctrl, max_bytes_this_pass);

        if let Ok(mut map) = self.download_controls.lock() {
            map.remove(download_id);
        }
        result
    }

    fn run_transfer_and_verify(
        &self,
        rec: &XboxDownloadRecord,
        ctrl: &Arc<AtomicU8>,
        max_bytes_this_pass: Option<usize>,
    ) -> Result<XboxDownloadRecord, DomainError> {
        let part_path = PathBuf::from(&rec.local_temp_path);
        let existing_len = fs::metadata(&part_path).map(|m| m.len()).unwrap_or(0);

        // Stage 1: Preparing (Preparando)
        self.connected_repo.update_download_progress_with_speed(
            &rec.id,
            DownloadStatus::Preparing,
            i64::try_from(existing_len).unwrap_or(0),
            rec.total_bytes,
            0,
            None,
        )?;

        // Stage 2: Downloading (Baixando)
        self.connected_repo.update_download_progress_with_speed(
            &rec.id,
            DownloadStatus::Downloading,
            i64::try_from(existing_len).unwrap_or(0),
            rec.total_bytes,
            0,
            None,
        )?;

        let transfer = if rec.source_url.starts_with("http://") {
            self.transfer_http_resumable(
                &rec.id,
                &rec.source_url,
                &part_path,
                existing_len,
                ctrl,
                max_bytes_this_pass,
            )
        } else {
            self.transfer_local_file_resumable(
                &rec.id,
                Path::new(&rec.source_url),
                &part_path,
                existing_len,
                ctrl,
                max_bytes_this_pass,
            )
        };

        match transfer {
            Ok(TransferOutcome::Paused { downloaded, total }) => {
                self.connected_repo.update_download_progress_with_speed(
                    &rec.id,
                    DownloadStatus::Paused,
                    downloaded,
                    total,
                    0,
                    None,
                )?;
                self.connected_repo.get_download(&rec.id)
            }
            Ok(TransferOutcome::Cancelled) => {
                let _ = fs::remove_file(&part_path);
                self.connected_repo
                    .mark_download_status(&rec.id, DownloadStatus::Cancelled, None)
            }
            Ok(TransferOutcome::Finished { downloaded, total }) => {
                self.connected_repo.update_download_progress_with_speed(
                    &rec.id,
                    DownloadStatus::Verifying,
                    downloaded,
                    total,
                    0,
                    None,
                )?;
                let (actual_sha, verified_bytes) =
                    SecurityManager::compute_sha256_streaming(&part_path)?;
                let expected = rec.expected_sha256.trim().to_ascii_lowercase();
                if !expected.is_empty() && actual_sha != expected {
                    let _ = fs::remove_file(&part_path);
                    let msg = format!(
                        "Falha de integridade SHA-256: esperado {expected}, obtido {actual_sha}. Arquivo removido por segurança."
                    );
                    let _ = self.connected_repo.mark_download_status(
                        &rec.id,
                        DownloadStatus::Failed,
                        Some(&msg),
                    );
                    return Err(DomainError::Validation(msg));
                }

                let final_path = part_path.with_extension("verified");
                let _ = fs::remove_file(&final_path);
                fs::rename(&part_path, &final_path).map_err(|e| {
                    DomainError::Io(format!("falha ao finalizar arquivo verificado: {e}"))
                })?;
                let final_str = final_path.to_string_lossy().to_string();
                self.connected_repo.update_download_progress_with_speed(
                    &rec.id,
                    DownloadStatus::Verifying,
                    i64::try_from(verified_bytes).unwrap_or(downloaded),
                    i64::try_from(verified_bytes).unwrap_or(total),
                    0,
                    Some(&final_str),
                )?;
                self.connected_repo.mark_download_completed(
                    &rec.id,
                    i64::try_from(verified_bytes).unwrap_or(downloaded),
                    &actual_sha,
                    true,
                )
            }
            Err(err) => {
                // Preserve `.part` file on transient network/connection errors so `resume_download`
                // can recover cleanly via HTTP Range without losing bytes already transferred.
                let partial_on_disk = fs::metadata(&part_path).map(|m| m.len()).unwrap_or(0);
                if partial_on_disk > 0 {
                    let _ = self.connected_repo.update_download_progress_with_speed(
                        &rec.id,
                        DownloadStatus::Failed,
                        i64::try_from(partial_on_disk).unwrap_or(i64::MAX),
                        rec.total_bytes.max(i64::try_from(partial_on_disk).unwrap_or(0)),
                        0,
                        None,
                    );
                }
                let msg = err.to_string();
                let _ = self.connected_repo.mark_download_status(
                    &rec.id,
                    DownloadStatus::Failed,
                    Some(&msg),
                );
                Err(err)
            }
        }
    }

    fn transfer_http_resumable(
        &self,
        download_id: &str,
        url: &str,
        part_path: &Path,
        existing_len: u64,
        ctrl: &Arc<AtomicU8>,
        max_bytes_this_pass: Option<usize>,
    ) -> Result<TransferOutcome, DomainError> {
        let (host_port, req_path) = parse_http_url(url)?;
        let mut stream = StdTcpStream::connect(&host_port)
            .map_err(|e| DomainError::Io(format!("falha ao conectar em '{host_port}': {e}")))?;
        let _ = stream.set_read_timeout(Some(HTTP_IO_TIMEOUT));
        let _ = stream.set_write_timeout(Some(HTTP_IO_TIMEOUT));

        let mut req = format!(
            "GET {req_path} HTTP/1.1\r\nHost: {host_port}\r\nUser-Agent: UniversalConsoleHub/1.0\r\nConnection: close\r\n"
        );
        if existing_len > 0 {
            req.push_str(&format!("Range: bytes={existing_len}-\r\n"));
        }
        req.push_str("\r\n");
        stream
            .write_all(req.as_bytes())
            .map_err(|e| DomainError::Io(format!("falha ao enviar requisição HTTP: {e}")))?;

        let mut head_buf = Vec::with_capacity(2048);
        let mut byte = [0u8; 1];
        let mut header_end = None;
        while head_buf.len() < 32 * 1024 {
            let n = stream
                .read(&mut byte)
                .map_err(|e| DomainError::Io(format!("falha ao ler cabeçalho HTTP: {e}")))?;
            if n == 0 {
                break;
            }
            head_buf.push(byte[0]);
            if head_buf.ends_with(b"\r\n\r\n") {
                header_end = Some(head_buf.len() - 4);
                break;
            }
        }
        let header_end = header_end.ok_or_else(|| {
            DomainError::Io("resposta HTTP incompleta do servidor de download".to_string())
        })?;
        let head_str = String::from_utf8_lossy(&head_buf[..header_end]);
        let mut lines = head_str.split("\r\n");
        let status_line = lines.next().unwrap_or("");
        let status_code: u16 = status_line
            .split_whitespace()
            .nth(1)
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);
        if status_code != 200 && status_code != 206 {
            return Err(DomainError::Io(format!(
                "servidor de download retornou HTTP {status_code} ({status_line})"
            )));
        }

        let mut content_length: Option<u64> = None;
        let mut content_range_total: Option<u64> = None;
        for line in lines {
            if let Some((k, v)) = line.split_once(':') {
                if k.trim().eq_ignore_ascii_case("content-length") {
                    content_length = v.trim().parse().ok();
                } else if k.trim().eq_ignore_ascii_case("content-range") {
                    if let Some((_, tot)) = v.trim().rsplit_once('/') {
                        content_range_total = tot.trim().parse().ok();
                    }
                }
            }
        }

        let (mut file, mut downloaded) = if status_code == 206 && existing_len > 0 {
            let f = OpenOptions::new()
                .create(true)
                .append(true)
                .open(part_path)
                .map_err(|e| DomainError::Io(format!("falha ao abrir .part para append: {e}")))?;
            (f, existing_len)
        } else {
            let f = File::create(part_path)
                .map_err(|e| DomainError::Io(format!("falha ao criar .part: {e}")))?;
            (f, 0u64)
        };

        let total_expected = content_range_total
            .or_else(|| content_length.map(|cl| downloaded.saturating_add(cl)))
            .unwrap_or(0);

        let started_at = Instant::now();
        let mut buf = [0u8; DOWNLOAD_CHUNK_BYTES];
        let mut written_this_pass = 0usize;
        loop {
            match ctrl.load(Ordering::Acquire) {
                CTRL_CANCEL => return Ok(TransferOutcome::Cancelled),
                CTRL_PAUSE => {
                    let _ = file.flush();
                    return Ok(TransferOutcome::Paused {
                        downloaded: i64::try_from(downloaded).unwrap_or(i64::MAX),
                        total: i64::try_from(total_expected).unwrap_or(i64::MAX),
                    });
                }
                _ => {}
            }

            let read_cap = if let Some(limit) = max_bytes_this_pass {
                let rem = limit.saturating_sub(written_this_pass);
                if rem == 0 {
                    let _ = file.flush();
                    return Ok(TransferOutcome::Paused {
                        downloaded: i64::try_from(downloaded).unwrap_or(i64::MAX),
                        total: i64::try_from(total_expected).unwrap_or(i64::MAX),
                    });
                }
                rem.min(buf.len())
            } else {
                buf.len()
            };

            let n = stream.read(&mut buf[..read_cap]).map_err(|e| {
                let _ = file.flush();
                DomainError::Io(format!("erro durante download HTTP (conexão interrompida): {e}"))
            })?;
            if n == 0 {
                break;
            }
            file.write_all(&buf[..n])
                .map_err(|e| DomainError::Io(format!("erro ao gravar .part: {e}")))?;
            downloaded += n as u64;
            written_this_pass += n;
            let elapsed_secs = started_at.elapsed().as_secs_f64().max(0.001);
            let speed_bps = ((written_this_pass as f64) / elapsed_secs) as i64;
            let _ = self.connected_repo.update_download_progress_with_speed(
                download_id,
                DownloadStatus::Downloading,
                i64::try_from(downloaded).unwrap_or(i64::MAX),
                i64::try_from(total_expected.max(downloaded)).unwrap_or(i64::MAX),
                speed_bps.max(0),
                None,
            );
        }
        file.flush()
            .map_err(|e| DomainError::Io(format!("erro ao sincronizar .part: {e}")))?;

        // Detect premature connection drop when server declared Content-Length/Content-Range
        if total_expected > 0 && downloaded < total_expected {
            return Err(DomainError::Io(format!(
                "conexão interrompida antes do fim da transferência ({downloaded}/{total_expected} bytes recebidos) — retomável via HTTP Range"
            )));
        }

        Ok(TransferOutcome::Finished {
            downloaded: i64::try_from(downloaded).unwrap_or(i64::MAX),
            total: i64::try_from(total_expected.max(downloaded)).unwrap_or(i64::MAX),
        })
    }

    fn transfer_local_file_resumable(
        &self,
        download_id: &str,
        source_path: &Path,
        part_path: &Path,
        existing_len: u64,
        ctrl: &Arc<AtomicU8>,
        max_bytes_this_pass: Option<usize>,
    ) -> Result<TransferOutcome, DomainError> {
        let valid_src = SecurityManager::validate_existing_file(source_path)?;
        let total = fs::metadata(&valid_src)
            .map_err(|e| DomainError::Io(format!("falha metadata origem: {e}")))?
            .len();

        let mut src = File::open(&valid_src)
            .map_err(|e| DomainError::Io(format!("falha ao abrir origem local: {e}")))?;
        let resume_at = existing_len.min(total);
        src.seek(SeekFrom::Start(resume_at))
            .map_err(|e| DomainError::Io(format!("falha seek origem local: {e}")))?;

        let mut dst = if resume_at > 0 {
            OpenOptions::new()
                .create(true)
                .append(true)
                .open(part_path)
                .map_err(|e| DomainError::Io(format!("falha abrir .part: {e}")))?
        } else {
            File::create(part_path)
                .map_err(|e| DomainError::Io(format!("falha criar .part: {e}")))?
        };

        let started_at = Instant::now();
        let mut downloaded = resume_at;
        let mut written_this_pass = 0usize;
        let mut buf = [0u8; DOWNLOAD_CHUNK_BYTES];
        loop {
            match ctrl.load(Ordering::Acquire) {
                CTRL_CANCEL => return Ok(TransferOutcome::Cancelled),
                CTRL_PAUSE => {
                    let _ = dst.flush();
                    return Ok(TransferOutcome::Paused {
                        downloaded: i64::try_from(downloaded).unwrap_or(i64::MAX),
                        total: i64::try_from(total).unwrap_or(i64::MAX),
                    });
                }
                _ => {}
            }
            let read_cap = if let Some(limit) = max_bytes_this_pass {
                let rem = limit.saturating_sub(written_this_pass);
                if rem == 0 {
                    let _ = dst.flush();
                    return Ok(TransferOutcome::Paused {
                        downloaded: i64::try_from(downloaded).unwrap_or(i64::MAX),
                        total: i64::try_from(total).unwrap_or(i64::MAX),
                    });
                }
                rem.min(buf.len())
            } else {
                buf.len()
            };
            let n = src
                .read(&mut buf[..read_cap])
                .map_err(|e| DomainError::Io(format!("falha leitura origem local: {e}")))?;
            if n == 0 {
                break;
            }
            dst.write_all(&buf[..n])
                .map_err(|e| DomainError::Io(format!("falha escrita .part: {e}")))?;
            downloaded += n as u64;
            written_this_pass += n;
            let elapsed_secs = started_at.elapsed().as_secs_f64().max(0.001);
            let speed_bps = ((written_this_pass as f64) / elapsed_secs) as i64;
            let _ = self.connected_repo.update_download_progress_with_speed(
                download_id,
                DownloadStatus::Downloading,
                i64::try_from(downloaded).unwrap_or(i64::MAX),
                i64::try_from(total).unwrap_or(i64::MAX),
                speed_bps.max(0),
                None,
            );
        }
        dst.flush()
            .map_err(|e| DomainError::Io(format!("falha flush .part: {e}")))?;

        Ok(TransferOutcome::Finished {
            downloaded: i64::try_from(downloaded).unwrap_or(i64::MAX),
            total: i64::try_from(total).unwrap_or(i64::MAX),
        })
    }

    fn resolve_download_url(&self, raw: &str) -> Result<String, DomainError> {
        if let Some(slug) = raw.strip_prefix("hub://catalog/") {
            let base = self.local_api_base_url().ok_or_else(|| {
                DomainError::Io(
                    "servidor HTTP local do Universal Console Hub não está ativo para servir o catálogo"
                        .to_string(),
                )
            })?;
            return Ok(format!("{base}/api/v1/marketplace/files/{slug}"));
        }
        Ok(raw.to_string())
    }

    fn resolve_configured_xenia(&self) -> (Option<PathBuf>, Option<PathBuf>) {
        if let Ok(env_root) = std::env::var("UCH_XENIA_ROOT") {
            let trimmed = env_root.trim();
            if !trimmed.is_empty() {
                let root_path = PathBuf::from(trimmed);
                if root_path.is_dir() {
                    let exe = root_path.join("xenia_canary.exe");
                    let exe_opt = if exe.is_file() { Some(exe) } else { None };
                    return (Some(root_path), exe_opt);
                }
            }
        }
        let exe = self
            .repos
            .list_emulators()
            .ok()
            .and_then(|list| list.into_iter().find(|e| e.slug == "xenia-canary"))
            .and_then(|e| e.executable_path)
            .map(PathBuf::from)
            .filter(|p| p.is_file());
        let root = exe.as_deref().and_then(Path::parent).map(Path::to_path_buf);
        (root, exe)
    }

    fn build_connected_feature_matrix(
        netplay: &crate::domain::xbox_live::XeniaNetplayCapabilityReport,
        has_native_avatar_editor: bool,
        local_api_running: bool,
        local_api_url: Option<&str>,
    ) -> Vec<ConnectedFeatureMatrixItem> {
        let item = |key: &str, title: &str, status: ConnectedFeatureStatus, detail: String| {
            ConnectedFeatureMatrixItem {
                key: key.to_string(),
                title: title.to_string(),
                status,
                status_label: status.label_pt_br().to_string(),
                detail,
            }
        };

        vec![
            item(
                "native_dashboard_guide",
                "Dashboard Xbox 360 Original (Metro 17559), Xbox Guide (hud.xex) e Perfis STFS/GPD",
                if netplay.supports_native_guide_lle {
                    ConnectedFeatureStatus::NativeXenia
                } else {
                    ConnectedFeatureStatus::BlockedByXenia
                },
                "Executa a dashboard autêntica e o Xbox Guide nativo no Xenia com o perfil ativo montado no slot 0 e arquivos .gpd preservados.".to_string(),
            ),
            item(
                "native_avatar_editor",
                "AvatarEditor.xex + AvatarAssetPack.toc (Editor Nativo do Console)",
                if has_native_avatar_editor && netplay.avatar_asset_pack_detected {
                    ConnectedFeatureStatus::NativeXenia
                } else {
                    ConnectedFeatureStatus::BlockedByXenia
                },
                if has_native_avatar_editor {
                    "AvatarEditor.xex e AvatarAssetPack.toc legais detectados em systems/17559/ — iniciável diretamente pelo botão dedicado com o perfil ativo no slot 0.".to_string()
                } else {
                    "Requer AvatarEditor.xex e AvatarAssetPack.toc legais do usuário em systems/<build>/.".to_string()
                },
            ),
            item(
                "hub_local_api_and_auth",
                "API HTTP/1.1 Local (127.0.0.1), Autenticação Bearer SHA-256 e Ponte Netplay",
                if local_api_running {
                    ConnectedFeatureStatus::HubIntegration
                } else {
                    ConnectedFeatureStatus::AppOnly
                },
                format!(
                    "Serviços independentes em {} (/health, /api/v1/*, /players, /sessions) com tokens Bearer próprios (SHA-256 em SQLite) e zero dependência da Microsoft.",
                    local_api_url.unwrap_or("127.0.0.1")
                ),
            ),
            item(
                "live_gpd_watcher",
                "Sincronização ao Vivo de Conquistas (.gpd) Durante a Sessão",
                ConnectedFeatureStatus::HubIntegration,
                "Monitora somente-leitura alterações em arquivos .gpd a cada 5s enquanto o Xenia executa, recalculando Gamerscore e notificando novas conquistas em tempo real.".to_string(),
            ),
            item(
                "marketplace_resumable_installer",
                "Marketplace Universal, Downloads Resumíveis (HTTP Range) e Instalação Segura com Backup .bak",
                ConnectedFeatureStatus::HubIntegration,
                "Catálogo estritamente legal/autorizado com pausa/retomada via HTTP Range, validação SHA-256 e instalação segura no guarda-roupa de Avatar, ThemePackageService ou pastas content/ do Xenia com backup .bak.".to_string(),
            ),
            item(
                "hub_avatar_social_suite",
                "Editor Interativo de Avatar SVG, Pedidos de Amizade, Comparação de Conquistas, Privacidade e Favoritos",
                ConnectedFeatureStatus::AppOnly,
                "Persistidos em SQLite v6 (42 tabelas STRICT) e expostos pela API local do Hub; o visual SVG do Avatar do Hub não sobrescreve binários proprietários STFS do console.".to_string(),
            ),
            item(
                "virtual_gold_party_messages",
                "Gold Virtual, Mensagens Locais, Presença e Salas de Grupo Local (Party Hub)",
                ConnectedFeatureStatus::SimulatedLocal,
                "Ecossistema social local totalmente independente, transparente e sem qualquer vínculo com Xbox Live Gold oficial da Microsoft.".to_string(),
            ),
            item(
                "xenia_xonline_marketplace",
                "Universal Xbox Live Dentro do Xbox 360 (Guide Amigos, Mensagens, Marketplace, Notificações XNotifyQueueUI)",
                if (netplay.supports_uch_live_bridge && local_api_running)
                    || netplay.supports_netplay_api
                {
                    ConnectedFeatureStatus::HubIntegration
                } else {
                    ConnectedFeatureStatus::BlockedByXenia
                },
                if netplay.supports_uch_live_bridge {
                    format!(
                        "Integrado diretamente no binário '{}' (uch_live_bridge): Dashboard Metro 17559 e Xbox Guide (hud.xex) exibem notificações nativas XNotifyQueueUI, Amigos, Mensagens, Sessões e Marketplace do Hub em {}.",
                        netplay.build_variant,
                        local_api_url.unwrap_or("http://127.0.0.1:36090")
                    )
                } else {
                    "O binário Xenia Guide LLE padrão declara 'implemented in netplay' para XOnline/XSession e bloqueia XamShowMarketplaceUI. Use o build Xenia Guide LLE + UCH Live Bridge para experiência Xbox Live integrada dentro do console.".to_string()
                },
            ),
            item(
                "remote_cloud_voip_sync",
                "Sincronização em Nuvem Multi-Dispositivo, Chat de Voz (VoIP) e Matchmaking Remoto WAN",
                ConnectedFeatureStatus::PlannedNotImplemented,
                "Previsto para fase futura opcional com servidor próprio dedicado — honestamente não implementado nesta fase local-first.".to_string(),
            ),
        ]
    }
}

enum TransferOutcome {
    Finished { downloaded: i64, total: i64 },
    Paused { downloaded: i64, total: i64 },
    Cancelled,
}

fn parse_http_url(url: &str) -> Result<(String, String), DomainError> {
    let rest = url.strip_prefix("http://").ok_or_else(|| {
        DomainError::Validation(format!(
            "URL HTTP não suportada pelo motor local (esperado http://): '{url}'"
        ))
    })?;
    let (authority, path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, "/"),
    };
    if authority.trim().is_empty() {
        return Err(DomainError::Validation("host HTTP vazio".to_string()));
    }
    let host_port = if authority.contains(':') {
        authority.to_string()
    } else {
        format!("{authority}:80")
    };
    Ok((host_port, path.to_string()))
}

impl XboxMarketplaceBridge for XboxConnectedService {
    fn acquire_free(
        &self,
        profile_id: &str,
        item_id: &str,
        source: &str,
    ) -> Result<MarketplaceItemRecord, DomainError> {
        self.acquire_marketplace_item_with_source(profile_id, item_id, source)
    }

    fn start_download(
        &self,
        profile_id: &str,
        item_id: &str,
    ) -> Result<XboxDownloadRecord, DomainError> {
        XboxConnectedService::start_download(self, profile_id, item_id)
    }

    fn pause_download(&self, download_id: &str) -> Result<XboxDownloadRecord, DomainError> {
        XboxConnectedService::pause_download(self, download_id)
    }

    fn resume_download(&self, download_id: &str) -> Result<XboxDownloadRecord, DomainError> {
        XboxConnectedService::resume_download(self, download_id)
    }

    fn cancel_download(&self, download_id: &str) -> Result<XboxDownloadRecord, DomainError> {
        XboxConnectedService::cancel_download(self, download_id)
    }

    fn install_download(&self, download_id: &str) -> Result<XboxDownloadRecord, DomainError> {
        XboxConnectedService::install_download(self, download_id)
    }

    fn list_downloads(
        &self,
        profile_id: Option<&str>,
    ) -> Result<Vec<XboxDownloadRecord>, DomainError> {
        XboxConnectedService::list_downloads(self, profile_id)
    }

    fn list_acquisitions(
        &self,
        profile_id: &str,
    ) -> Result<Vec<MarketplaceAcquisitionRecord>, DomainError> {
        self.list_marketplace_acquisitions(profile_id)
    }

    fn list_installed_packages(
        &self,
        title_id_hex: Option<&str>,
    ) -> Result<Vec<InstalledXboxPackageRecord>, DomainError> {
        self.list_installed_xbox_packages(title_id_hex)
    }

    fn sync_local_packages(&self) -> Result<usize, DomainError> {
        self.sync_local_xbox360_packages()
    }
}

fn sanitize_download_filename(slug: &str, version: &str) -> String {
    let clean_slug: String = slug
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
        .collect();
    let clean_ver: String = version
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        .collect();
    format!("{}_{}.pkg", clean_slug, clean_ver)
}
