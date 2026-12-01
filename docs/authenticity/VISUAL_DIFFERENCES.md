# Relatório de Diferenças Visuais — UCH vs. Xbox 360 Retail `2.0.17559.0`

- **Projeto:** Universal Console Hub (UCH) — Xbox 360 Authenticity Lab
- **Data:** 2026-11-30
- **Metodologia:** Comparação direta pixel-a-pixel e estrutural entre as 5 referências verificadas (`REF-1`..`REF-5`) e capturas ao vivo D3D12 do UCH (`fidelity_after_*`, `friends_3d_capture_*`, `after_*.png`, `avatar_*.png`, `phase_b_*.png`). Nenhuma imagem sintética ou aproximada foi usada como evidência.

---

## 1. Tela 3D de Amigos (`social → Amigos` vs. `REF-1`)

**Capturas comparadas:** `REF-1` vs. `friends_3d_capture_02.png`, `friends_3d_capture_04.png`, `friends_3d_capture_05.png`.

| Dimensão Visual | Referência Original (`REF-1`) | Estado Atual no UCH (`friends_3d_capture_05.png`) | Gravidade |
|---|---|---|---|
| **Geometria & 3 Tiles Verdes** | 3 tiles verticais verdes empilhados à esquerda (`Parties`, `Beacons & Activity`, `Add Friend`), sombra projetada e elevação no foco | **Idêntico** (`social#FriendsLayout1.xur` nativo: `Grupos`, `Avisos & Atividades`, `Adicionar Amigo` com elevação, gradiente verde e ícones `common://` exatos) | Conforme |
| **Cabeçalho Superior Direito** | `friends` (Segoe Light) + `1 friend, 0 online` abaixo, sem Gamerpic | **Idêntico** (`amigos` + `2 amigos, 1 online`, sem Gamerpic) | Conforme |
| **Legenda Inferior Esquerda** | `A Select   B Back` | **Idêntico** (`A Selecionar   B Voltar`) | Conforme |
| **Avatares 3D no Palco** | Exibe o(s) **Avatar(es) 3D dos amigos** nos slots `"4".."7"` (com posição de idle/animações `friendsc` e tag/presença ao focar) | Exibe apenas **1 Avatar no slot `"4"`** — e é o **próprio Avatar do usuário ativo** com balão de lema (`XBOX 360 RULES`), porque usa `MeViewAvatarSlotScene` em vez de `avatarslotscene.xur` alimentado pelos amigos | **Alta (P0)** |
| **Diorama 3D & Fundo Temático** | Cenário Diorama 3D com props (caixotes/barraca/chão) e fundo degradê horizonte/pôr-do-sol colorido | Fundo cinza padrão da Dashboard sem props de Diorama (`Diorama1`/`Diorama2` vazios e nenhum tema Retail `Theme0..2` aplicado) | **Média-Alta (P1)** |

---

## 2. Perfil & Editar Perfil (`gamerprofile.xex` vs. `REF-2`)

**Capturas comparadas:** `REF-2` vs. `fidelity_after_run2_guide_07.png`, `fidelity_after_run2_guide_09.png`.

| Dimensão Visual | Referência Original (`REF-2`) | Estado Atual no UCH (`fidelity_after_run2_guide_09.png`) | Gravidade |
|---|---|---|---|
| **Lista de 8 Opções Online** | `Gamertag`, `Gamer Picture`, `Gamer Zone`, `Motto`, `Avatar`, `Name`, `Location`, `Bio` | **Idêntico** em PT-BR nativo (`Gamertag`, `Imagem do Jogador`, `Área do Jogador`, `Lema`, `Avatar`, `Nome`, `Local`, `Biografia`) | Conforme |
| **Cabeçalho & Relógio** | Título `Edit Profile`, Gamerpic central superior, relógio `10:03 PM` | **Idêntico** (`Editar Perfil`, Gamerpic Macaco nítido no topo, `07:16 PM`) | Conforme |
| **Glifo `Ⓖ` no Gamerscore da Gamercard** | `Gamerscore   5565 Ⓖ` (com ícone `Ⓖ` à direita do número) | `Pontuação   1250` (**sem o glifo `Ⓖ`** à direita do número na Gamercard; o glifo aparece na Dashboard, mas não na linha do `XuiGamerCard`) | **Baixa-Média (P1)** |
| **Barra de Tier da Gamercard** | Barra cinza (conta Silver/Free em `REF-2`) | Barra dourada/laranja (`tier=6`, Xbox Live Gold — visualmente autêntica para conta Gold Retail) | Conforme (Gold) |
| **Acentuação na Bio do Perfil de Teste** | Texto livre do usuário | Seed de teste exibiu `"autentico no Universal Live"` (texto do perfil de teste, mas confirma importância de manter zero menção a Universal Live em perfis padrão) | Baixa |

---

## 3. Xbox Guide & Guide Amigos (`hud.xex` vs. `REF-3`)

**Capturas comparadas:** `REF-3` vs. `after_xbox_guide.png`, `after_guide_friends.png`.

| Dimensão Visual | Referência Original (`REF-3`) | Estado Atual no UCH (`after_xbox_guide.png`) | Gravidade |
|---|---|---|---|
| **5 Abas do Guide & Contadores** | `Jogos e Aplicativos | Perfil | Mídia | Configurações`, contadores vivos, bateria/anel, relógio, legenda `A B X Y` | **Idêntico** (`Painel Xbox`, `Amigos 2 👤`, `Grupo 0`, `Mensagens 1 ✉`, bateria + anel, relógio, legenda `A B X Y`) | Conforme |
| **Gamerpic no Topo do Guide** | Miniatura 64×64 do Gamerpic do jogador visível acima das abas | **Quadrado cinza vazio** no topo central de `after_xbox_guide.png` (enquanto no `gamerprofile.xex` o mesmo Gamerpic renderiza normalmente) | **Média (P1)** |
| **Tela Guide → Amigos (`REF-3`)** | Blade `Community` com 4 abas superiores (`Party 0`, `Friends (0 Online)`, `Messages 0`, `Game Invites 0`), botão verde `Add Friend`, lista com Gamerpics e `Y Change Sort` | Modal cinza `XamShowMessageBoxUI` (`RunFriendsBlade`) em texto simples — porque `Guide.Friends.xex` não está presente no `SystemUpdate_17559_USB.zip` | **Bloqueada por binário proprietário** (pass-through pronto se fornecido) |

---

## 4. Aba Jogos (`jogos` vs. `REF-5`) e Dashboard Home (`início`)

**Capturas comparadas:** `REF-5` vs. `fidelity_after_run1_dash_05.png` e `fidelity_after_run1_dash_00.png`.

| Dimensão Visual | Referência Original (`REF-5`) | Estado Atual no UCH (`fidelity_after_run1_dash_05.png`) | Gravidade |
|---|---|---|---|
| **Geometria 9 Slots (`Template18HD.xur`)** | 6 tiles verdes (2×3) à esquerda + 1 destaque grande superior direito + 2 destaques inferiores | **Idêntico** (`Template18HD.xur` nativo) | Conforme |
| **Ícone do Tile `A - Z`** | Ícone de lista horizontal com marcadores (`bullets`) | Ícone de pasta + controle (`ico_64x_MyGames` / pasta) | **Baixa (P3)** |
| **Capa no 2º Destaque Inferior** | Capas nítidas de jogos (*Forza Horizon 2*, *GTA V*) | Quando há DLC de teste sem capa HTTP válida (`Pacote DLC Teste Legal`), renderiza um **retângulo verde vazio com borda branca** (`fidelity_after_run1_dash_00.png` e `_05.png`) | **Média (P1)** |
| **Legenda Inferior** | `A Select   Y Search` | Apenas `A Selecionar` (`Y Pesquisar` não exibido) | **Baixa (P3)** |
| **Cabeçalho Superior Direito** | `👤 0  ✉ 0  5565 Ⓖ` + Gamerpic | **Idêntico** (`👤 1  ✉ 0  1250 Ⓖ` + Gamerpic Macaco) | Conforme |

---

## 5. Marketplace — Página de Produto (`REF-4`) e Catálogo

**Capturas comparadas:** `REF-4` vs. `fidelity_after_run1_dash_08.png`, `friends_3d_capture_10.png`.

| Dimensão Visual | Referência Original (`REF-4`) | Estado Atual no UCH (`fidelity_after_run1_dash_08.png` / `friends_3d_capture_10.png`) | Gravidade |
|---|---|---|---|
| **Abas de Navegação** | 4 abas horizontais (`overview | details | extras | gallery`) | **Idêntico** (`visão geral | detalhes | extras | galeria`) | Conforme |
| **Layout da Aba `visão geral`** | 2×2 tiles verdes à esquerda + boxart central + estrelas/gênero/multiplayer + selo ESRB + coluna `Developer/Publisher/Genre` + fundo full-bleed do jogo | Grade `Template18HD.xur` (2×3 tiles + capa à direita, fundo cinza padrão) devido à ausência de `Dash.MP.ContentExplorer.lex` | **Média (P2 — investigar `Details.xur` embutido)** |
| **Acentuação PT-BR e Invisibilidade na Loja** | Títulos limpos em PT-BR autêntico (`Loja Xbox`, `Avaliação`, `Histórico`, `Grátis`, `Atualizações`, `Temas e Personalização`) | **Vazamentos e falta de acentos observados**: `Loja Xbox (Gratis)`, `Atualizacoes (TU)`, `Temas e Personalizacao`, `Historico de Aquisicoes`, `Avaliacao 5/5`, `Historico`, `Gratis (0 MSP)` | **Alta (P0)** |
| **Legenda Inferior em Detalhes** | `A Select   B Back   Y Search` | Exibe apenas `B Voltar` (`fidelity_after_run1_dash_08.png`) | **Baixa-Média (P2)** |

---

## 6. Avatar Editor 3D, Conquistas, Configurações e Mídia

| Tela | Captura Atual | Observação Visual | Gravidade |
|---|---|---|---|
| **Estúdio 3D Avatar & Loja de Avatar** | `avatar_c_09.png`, `avatar_e1_09.png` | Palco 3D, iluminação, animações, roupas (`Calça Cargo`, `Camiseta Macaco`), legenda `A B X Y` e barra `LT/RT` **100% fiéis**. Exceções: (1) modal de compra exibe `"Loja de Avatar — Universal Live"` (**P0**); (2) miniaturas 64×64 do Photobooth têm artefato parcial de resolve EDRAM D3D12 (**P3**) | **P0** (texto) / **P3** (EDRAM) |
| **Toast de Conquista In-Game** | `phase_b_5e_03.png` | Toast 608×90 nativo `xam.xex` (`Conquista desbloqueada / 10G - Levantar Inventário`), ícone esfera Xbox giratória, tipografia e posicionamento **100% fiéis** | Conforme |
| **Abas `bing`, `filmes e tv`, `música`, `apps`, `configurações`** | `after_bing/tv_movies/music/apps/settings.png` | Geometria, cor verde Metro, ícones `common://`, espaçamento, sombra de foco e acentuação PT-BR das 8 abas principais **100% fiéis** | Conforme (visual) |
