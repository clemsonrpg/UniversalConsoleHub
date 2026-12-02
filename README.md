# Universal Console Hub (UCH)

O **Universal Console Hub (UCH)** é um projeto criado para trazer de volta a experiência de utilizar um console de verdade no PC.

A ideia é ir além de simplesmente abrir jogos em emuladores. O objetivo é construir um ambiente completo inspirado na experiência original do Xbox 360, com dashboard, Xbox Guide, perfis, conquistas, amigos, mensagens, grupos (Party), sessões e multiplayer real.

O projeto utiliza o Xenia como base para executar jogos de Xbox 360 e desenvolve uma estrutura própria de serviços para conectar todas essas funcionalidades, sem utilizar servidores oficiais da Microsoft e sem distribuir arquivos proprietários.

## O que já foi desenvolvido

### Experiência Xbox 360 (Retail 17559)
- Integração com a Dashboard Metro original do Xbox 360 (`dash.xex` fornecida legalmente pelo usuário), incluindo as 8 abas nativas em PT-BR.
- Abertura e navegação completa pelo Xbox Guide (`hud.xex`) usando o botão Guide do controle.
- Integração nativa com perfil, Gamertag (`vk.xex`), Avatar 3D, Avatar Editor e Avatar Marketplace.
- Party nativa com suporte de 2 a 8 avatares 3D, exibição da sessão ativa (`BubbleR`) e convite de grupo para jogos.
- Leitura e sincronização de conquistas (`.gpd` / XDBF) e histórico de jogos.

### Perfis e recursos sociais
- Sistema próprio de perfis e identidade Xbox (XUID local e online determinístico).
- Lista de amigos, pedidos de amizade mútuos e bloqueios.
- Envio e recebimento de mensagens.
- Status de presença e atividade nos jogos.
- Notificações nativas (`XNotifyQueueUI`) exibidas dentro da experiência do Xbox 360.
- Sistema próprio de sessões (`XSession*`), privacidade (`public`, `friends_only`, `invite_only`) e convites ao vivo (`XN_LIVE_INVITE_ACCEPTED`).

### Rede Universal Live (LAN & Internet)
O UCH possui uma infraestrutura própria de serviços, 100% independente dos servidores oficiais da Microsoft (`officialMicrosoftLive: false`).

Entre os recursos desenvolvidos estão:
- Conexão segura entre diferentes instalações do UCH em rede local (LAN) ou pela Internet (`IPv4`, `DNS`, `http://` e `https://`).
- Descoberta automática de outros usuários na rede local (multicast/broadcast UDP `36092`).
- Pareamento seguro entre computadores por PIN de 6 dígitos (TTL de 10 min, proteção contra força bruta `429 Retry-After`, rotação automática e autenticação HMAC-SHA256).
- Sincronização de amigos, mensagens, presença, avatares 3D, Parties, sessões e convites.
- Relay UDP embutido (`UCHR`, porta `36093`) com descoberta reflexiva de NAT (`0x05/0x06`), autenticação opcional `AUTH1` e proteção anti-spoofing/anti-reflexão.
- Camada de transporte `XNet` / VDP / QoS / System Link no fork do Xenia e diagnóstico automatizado de rede (`Rede & API` + `scripts/uch_field_test_multiplayer.ps1`).

### Marketplace e conteúdo
- Catálogo próprio e manifests EPIX dinâmicos servidos diretamente para a Dashboard 17559.
- Sistema de download com suporte a pausa, retomada (HTTP Range) e verificação de integridade SHA-256.
- Instalação não destrutiva de conteúdo STFS e itens de Avatar com confinamento de caminhos.

### Segurança e confiabilidade
- Autenticação Bearer fail-closed na API local do console, proteção anti-CSRF (`Origin`), verificação de ownership em perfis/sessões/convites/Parties e isolamento cross-peer na sincronização LAN.
- Recuperação automática de banco SQLite WAL após encerramento abrupto, proteção SSRF e suíte dedicada de testes negativos de segurança.

## Testes realizados e transparência técnica

- **Testes automatizados (Unitários + Integração Real)**: `76/76` testes unitários Rust, `44/44` testes frontend Vitest (`tsc --noEmit` com 0 erros), `cargo clippy --all-targets -- -D warnings` com 0 warnings e `93/93` testes reais de integração backend (SQLite `v12` real + servidores HTTP/LAN/HMAC/Relay reais, incluindo `10/10` testes negativos de segurança e recuperação WAL).
- **Minecraft: Xbox 360 Edition (`584111F7`) ao vivo em 2 instâncias locais**: Validado com 2× `universal-console-hub.exe` + 2× `xenia_canary.exe` pareados simultaneamente, incluindo convite ao vivo (`XN_LIVE_INVITE_ACCEPTED`) e teste prolongado de estabilidade de **10 minutos contínuos** (`20/20` amostras conectadas, `0` falhas e sem vazamento de memória).
- **Call of Duty**: Correções de System Link/XNet aplicadas para *BO2 / MW3 / BO1 / MW2* (aguardando validação ao vivo com ISOs legais do usuário). *Black Ops III* (`4156091D`) no disco retail sem patch exige Compatibility Packs + TU0 legais do usuário e servidores Demonware LSP para matchmaking online.
- **2 PCs físicos (LAN e Internet)**: Toda a infraestrutura, UI `Rede & API` e o script `scripts/uch_field_test_multiplayer.ps1` estão prontos; a validação final entre dois computadores físicos distintos permanece como etapa de teste em campo.
- **Chat de voz (XHV/VoIP)**: Indisponível no Xenia (limitação upstream); recomenda-se utilizar **Discord** ou **Mumble** em paralelo à Party nativa.

## Documentação técnica

- [Arquitetura](docs/ARCHITECTURE.md) · [ADRs](docs/adr/0001-clean-architecture-tauri2.md)
- [Universal Live LAN, Internet & System Link](docs/xbox-lan-system-link.md)
- [Matriz Honesta de Compatibilidade Universal Live](docs/UNIVERSAL_LIVE_COMPATIBILITY_MATRIX.md)
- [Patch do Fork Xenia](docs/xenia-fork/README.md)
- [Integração SystemUpdate 17559](docs/SYSTEMUPDATE_17559_INTEGRATION.md) · [Avatares](docs/AVATAR_SYSTEM.md) · [Xbox Guide](docs/XBOX_GUIDE_INTEGRATION.md)
- [Schema do Banco de Dados](docs/DATABASE_SCHEMA.md) · [Testes](docs/TESTING.md) · [Limitações Conhecidas](docs/KNOWN_LIMITATIONS.md)

## Filosofia do projeto

O objetivo do UCH não é substituir a experiência do Xbox 360 por uma interface moderna de PC.

A proposta é preservar a identidade do console: o dashboard original, o Guide, os controles, os perfis e a maneira como os recursos se conectam dentro do próprio ambiente do Xbox.

O Hub funciona como a infraestrutura que torna tudo isso possível, enquanto o Xenia permite executar os jogos.

**A ideia é fazer o PC se comportar cada vez mais como um Xbox 360 completo, e não apenas como um computador rodando jogos de Xbox 360.**
