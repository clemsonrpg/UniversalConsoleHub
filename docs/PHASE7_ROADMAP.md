# Roadmap Técnico Pós-Fase 7 — Universal Console Hub

> **Base Concluída:** Fases 1–7 (`2.0.17559.0` Metro Retail + Xbox Guide `hud.xex` + `gamerprofile.xex` / `AvatarEditor.xex` 3D + SQLite v8 com `56` tabelas `STRICT` + Party 8 max + Beacons + Bloqueio + XSession + Hub-to-Hub LAN HMAC + System Link UDP/VDP/QoS + Isolamento 100% Microsoft).

Este roadmap organiza de forma realista, honesta e verificável as próximas evoluções após a Fase 7, sem prometer recursos ilegais ou incompatíveis com o emulador.

---

## 1. Curto Prazo — Validação de Campo Multi-PC & Expansão Avatar/Social

1. **Validação de Campo de Partida System Link entre 2 PCs Físicos:**
   - Executar 2 instalações independentes do Universal Console Hub em **2 computadores físicos** na mesma rede LAN utilizando títulos com lobby System Link clássico (ex.: *Halo 3*, *Call of Duty: Modern Warfare 2*, *Gears of War 2*, *Borderlands*), capturando RTT QoS real, descoberta de sala in-game e partida jogável completa.
2. **Sincronização Cross-Hub de Manifestos Binários 3D de Avatar (`0x63E83FFF`):**
   - Propagar o blob binário `X_AVATAR_METADATA` (`1000` bytes) autenticado por HMAC-SHA256 entre peers LAN pareados (`/api/v1/lan/sync/avatar`), permitindo que amigos pareados exibam o Avatar 3D customizado uns dos outros quando o Xenia suportar `XamAvatarGetManifestsByXuid` completo em LLE/HLE.
3. **Importador Guiado de Pacotes STFS `0x00009000` (Avatar Items / Awards Locais):**
   - Interface guiada no Hub para validar e organizar itens de Avatar legalmente possuídos pelo usuário (`hdd/Partition1/Content/0000000000000000/<TitleID>/00009000/`) sem modificar assinaturas originais nem redistribuir conteúdo.

---

## 2. Médio Prazo — Matchmaking `XSession*` Cross-Hub & Ecossistema Multi-Console

1. **Matchmaking Independente `XSessionSearch` / `XSessionModify` / `XSessionMigrateHost`:**
   - Evoluir o registro local de `XSession` da Fase 7 (`/api/v1/console/xsession/{create,state,search}`) para propagação automática via LAN HMAC + preenchimento de resultados `XSessionSearchEx` em `xgi_app.cc`, viabilizando lobbies de jogos XBLA que não usam System Link clássico.
2. **RetroAchievements & Estatísticas Multi-Plataforma:**
   - Integrar RetroAchievements (com API key fornecida exclusivamente pelo usuário) mantendo a separação estrita de origem (`local`, `emulator`, `retroachievements`) na camada universal de troféus/conquistas.
3. **Expansão de Adaptadores de Consoles Adicionais (PCSX2, Dolphin, xemu, shadPS4):**
   - Evoluir os ambientes de console já modelados com adaptadores reais de processo, detecção de BIOS/firmware legal do usuário e leitor de saves/conquistas por plataforma, mantendo a mesma disciplina de verificação runtime independente da arquitetura PS3/Xbox 360.

---

## 3. Longo Prazo — Transporte de Voz & Redes Multi-Subnet

1. **Voice Chat Independente (Fora do XHV Proprietário ou via Ponte XHV Futura):**
   - Enquanto o Xenia não emula integralmente o codec/transporte de áudio XHV da Party do Xbox 360, o Hub manterá o status honesto `voiceChatSupported: false` (`unavailable_in_xenia`). Caso upstream ou o fork venham a suportar captura/reprodução PCM XHV, acoplar transporte Opus local autenticado por peer LAN pareado.
2. **Túnel LAN Overlay Opcional (Peer-to-Peer Autenticado):**
   - Permitir que dois Hubs pareados em redes domésticas distintas se conectem por endereço explícito/túnel criptografado mantido pelo próprio usuário, sem nenhum servidor central proprietário.

---

## 4. Limites Permanentes (Nunca no Roadmap)

- Jamais conectar, autenticar, comprar ou falsificar serviços oficiais da Microsoft Xbox Live.
- Jamais incluir, extrair, baixar ou redistribuir firmware, BIOS, NAND, KeyVault, chaves RSA da Microsoft, pacotes PIRS/STFS comerciais ou jogos protegidos por direitos autorais.
- Jamais substituir interfaces autênticas de consoles por clones HTML disfarçados de sistema operacional original.
