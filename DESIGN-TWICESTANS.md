---
version: alpha
name: AniGUI Desktop — Twice Stans Galeria 1:1
description: Especificação visual medida de twicestans.moe e nuvem.twicestans.moe (Twice Stans Galeria) como tema/referência alternativa para o AniGUI desktop.
colors:
  primary: "#ff5fa2"
  primary-hover: "#ff2e88"
  primary-dark: "#d61f70"
  primary-foreground: "#ffffff"
  magenta: "#ff5fa2"
  hot: "#ff2e88"
  apricot: "#fcc89b"
  background: "#fff4ec"
  bg: "#fff4ec"
  paper: "#fff4ec"
  paper-2: "#ffe9dc"
  foreground: "#2a0f22"
  ink: "#2a0f22"
  ink-soft: "#6b4a5e"
  surface: "#ffffff"
  surface-elevated: "#ffe9dc"
  card: "#ffffff"
  card-foreground: "#2a0f22"
  card-c0: "#ff5fa2"
  card-c1: "#fcc89b"
  card-c2: "#ffffff"
  card-c3: "#2a0f22"
  card-c3-foreground: "#ffe8f3"
  popover: "#ffffff"
  popover-foreground: "#2a0f22"
  text: "#2a0f22"
  text-muted: "#6b4a5e"
  text-bright: "#ffffff"
  muted: "#ffe9dc"
  muted-foreground: "#6b4a5e"
  border: "#2a0f2226"
  border-hard: "#2a0f22"
  input: "#2a0f2240"
  ring: "#ff2e88"
  secondary: "#ffe9dc"
  secondary-foreground: "#2a0f22"
  accent: "#ffe9dc"
  accent-foreground: "#2a0f22"
  destructive: "#c0264b"
  success: "#2e7d4f"
  warning: "#e0a100"
typography:
  brand:
    fontFamily: '"Bricolage Grotesque", Karla, sans-serif'
    fontSize: 22px
    fontWeight: 800
    lineHeight: 22px
    letterSpacing: -0.66px
  mega-site:
    fontFamily: '"Bricolage Grotesque", Outfit, sans-serif'
    fontSize: 250px
    fontWeight: 800
    lineHeight: 205px
    letterSpacing: -17.5px
  mega-galeria:
    fontFamily: '"Bricolage Grotesque", Karla, sans-serif'
    fontSize: 150px
    fontWeight: 800
    lineHeight: 126px
    letterSpacing: -9.75px
  headline-hand:
    fontFamily: 'Kalam, cursive'
    fontSize: 30px
    fontWeight: 700
    lineHeight: 30px
    letterSpacing: 0px
  headline-section:
    fontFamily: '"Bricolage Grotesque", Outfit, sans-serif'
    fontSize: 64px
    fontWeight: 800
    lineHeight: 57.6px
    letterSpacing: -2.56px
  state-title:
    fontFamily: '"Bricolage Grotesque", Karla, sans-serif'
    fontSize: 30px
    fontWeight: 800
    lineHeight: 31.5px
    letterSpacing: -0.9px
  reason-title:
    fontFamily: '"Bricolage Grotesque", Karla, sans-serif'
    fontSize: 22px
    fontWeight: 800
    lineHeight: 24.2px
    letterSpacing: -0.44px
  card-title:
    fontFamily: '"Bricolage Grotesque", Karla, sans-serif'
    fontSize: 17px
    fontWeight: 800
    lineHeight: 20.4px
    letterSpacing: -0.34px
  body-md:
    fontFamily: 'Karla, -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif'
    fontSize: 16px
    fontWeight: 400
    lineHeight: 24px
    letterSpacing: 0px
  body-lede:
    fontFamily: 'Karla, -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif'
    fontSize: 17px
    fontWeight: 400
    lineHeight: 26.35px
    letterSpacing: 0px
  button-display:
    fontFamily: '"Bricolage Grotesque", Karla, sans-serif'
    fontSize: 15px
    fontWeight: 800
    lineHeight: 15px
    letterSpacing: 0px
  label-md:
    fontFamily: '"Bricolage Grotesque", Karla, sans-serif'
    fontSize: 14px
    fontWeight: 800
    lineHeight: 14px
    letterSpacing: 0px
  crumb:
    fontFamily: 'Karla, -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif'
    fontSize: 14px
    fontWeight: 700
    lineHeight: 20px
    letterSpacing: 0px
  caption:
    fontFamily: 'Karla, -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif'
    fontSize: 13px
    fontWeight: 700
    lineHeight: 19.5px
    letterSpacing: 0px
  table-header:
    fontFamily: '"Bricolage Grotesque", Karla, sans-serif'
    fontSize: 11px
    fontWeight: 800
    lineHeight: 11px
    letterSpacing: 2.2px
  tag-uppercase:
    fontFamily: '"Bricolage Grotesque", Karla, sans-serif'
    fontSize: 10px
    fontWeight: 800
    lineHeight: 15px
    letterSpacing: 1.2px
rounded:
  none: 0px
  checkbox: 6px
  badge: 10px
  icon-table: 12px
  icon-card: 14px
  sm: 14px
  card: 18px
  lg: 20px
  progress-float: 24px
  section-dark: 28px
  full: 999px
spacing:
  base: 4px
  xs: 4px
  xs-half: 6px
  sm: 8px
  md: 12px
  md-lg: 14px
  lg: 16px
  lg-plus: 18px
  xl: 22px
  2xl: 28px
  3xl: 48px
  container: 1240px
components:
  button-primary:
    backgroundColor: "{colors.primary}"
    textColor: "{colors.primary-foreground}"
    typography: "{typography.button-display}"
    rounded: "{rounded.full}"
    padding: 12px 20px
    boxShadow: "0 0 0 2px #2a0f22, 3px 3px 0 #2a0f22"
  button-primary-hover:
    backgroundColor: "{colors.hot}"
    textColor: "{colors.primary-foreground}"
    boxShadow: "0 0 0 2px #2a0f22, 5px 5px 0 #2a0f22"
  button-secondary:
    backgroundColor: "{colors.card}"
    textColor: "{colors.ink}"
    typography: "{typography.label-md}"
    rounded: "{rounded.full}"
    padding: 0px 16px
    height: 44px
    boxShadow: "0 0 0 2px #2a0f22"
  button-back:
    backgroundColor: "{colors.card}"
    textColor: "{colors.ink}"
    typography: "{typography.label-md}"
    rounded: "{rounded.full}"
    padding: 9px 16px
    boxShadow: "0 0 0 2px #2a0f22, 3px 3px 0 #2a0f22"
  view-toggle-container:
    backgroundColor: "{colors.card}"
    rounded: "{rounded.full}"
    padding: 4px
    boxShadow: "0 0 0 2px #2a0f22"
  view-toggle-active:
    backgroundColor: "{colors.primary}"
    textColor: "{colors.primary-foreground}"
    rounded: "{rounded.full}"
    width: 38px
    height: 36px
  view-toggle:
    backgroundColor: transparent
    textColor: "{colors.ink-soft}"
    rounded: "{rounded.full}"
    width: 38px
    height: 36px
  input:
    backgroundColor: "{colors.card}"
    textColor: "{colors.ink}"
    typography: "{typography.body-md}"
    rounded: "{rounded.full}"
    padding: 0px 48px 0px 50px
    height: 52px
    boxShadow: "0 0 0 2px #2a0f22, 4px 4px 0 #2a0f22"
  input-focus:
    boxShadow: "0 0 0 2px #2a0f22, 4px 4px 0 #ff5fa2"
  card:
    backgroundColor: "{colors.card}"
    textColor: "{colors.card-foreground}"
    typography: "{typography.body-md}"
    rounded: "{rounded.card}"
    padding: "{spacing.lg}"
    boxShadow: "0 0 0 2px #2a0f22, 4px 4px 0 #2a0f22"
  card-hover:
    boxShadow: "0 0 0 2px #2a0f22, 7px 7px 0 #2a0f22"
  file-card:
    backgroundColor: "{colors.card}"
    textColor: "{colors.card-foreground}"
    rounded: "{rounded.card}"
    boxShadow: "0 0 0 2px #2a0f22, 4px 4px 0 #2a0f22"
    height: "158px (largura 289px no container de 1208px; proporção ~0.55)"
  file-card-name:
    typography: "{typography.card-title}"
    lineClamp: 2
  file-card-meta:
    fontFamily: "{typography.body-md}"
    fontSize: 13px
    fontWeight: 700
    format: "297.3 MB • 17 de abr. de 2026 (tamanho sempre com 1 casa; data pt-BR abreviada com ponto)"
  card-title:
    textColor: "{colors.ink}"
    typography: "{typography.card-title}"
  metadata:
    backgroundColor: "{colors.card}"
    textColor: "{colors.ink-soft}"
    typography: "{typography.caption}"
  badge:
    backgroundColor: "{colors.card}"
    textColor: "{colors.ink}"
    typography: "{typography.label-md}"
    rounded: "{rounded.full}"
    padding: 7px 14px
    boxShadow: "0 0 0 2px #2a0f22"
  badge-count-folders:
    backgroundColor: "{colors.primary}"
    textColor: "{colors.primary-foreground}"
    typography: "{typography.label-md}"
    rounded: "{rounded.full}"
    padding: 7px 14px
    boxShadow: "0 0 0 2px #2a0f22"
  badge-count-files:
    backgroundColor: "{colors.apricot}"
    textColor: "{colors.ink}"
    typography: "{typography.label-md}"
    rounded: "{rounded.full}"
    padding: 7px 14px
    boxShadow: "0 0 0 2px #2a0f22"
  breadcrumb-item:
    backgroundColor: "rgba(252, 200, 155, 0.7)"
    textColor: "{colors.ink}"
    typography: "{typography.crumb}"
    padding: 6px 12px
    borderRadius: 6px
    transform: "rotate(-1deg) / rotate(1deg) alternado por item"
  breadcrumb-current:
    backgroundColor: "{colors.ink}"
    textColor: "{colors.apricot}"
    typography: "{typography.crumb}"
    padding: 6px 12px
    borderRadius: 6px
    transform: "rotate(-1deg) / rotate(1deg) alternado por item"
  table-wrap:
    backgroundColor: "{colors.card}"
    rounded: "{rounded.lg}"
    boxShadow: "0 0 0 2px #2a0f22, 5px 5px 0 #2a0f22"
  table-header:
    backgroundColor: "{colors.paper}"
    textColor: "{colors.ink-soft}"
    typography: "{typography.table-header}"
    padding: 14px 16px
    height: 39.5px
  table-row:
    backgroundColor: transparent
    textColor: "{colors.ink}"
    borderColor: "{colors.border}"
    borderWidth: 1px
    height: 63px
  table-row-name:
    fontFamily: "\"Bricolage Grotesque\", Karla, sans-serif"
    fontSize: 16px
    fontWeight: 800
  table-row-tile:
    width: 38px
    height: 38px
    borderRadius: "{rounded.icon-table}"
    boxShadow: "inset 0 0 0 2px #2a0f22"
  checkbox:
    backgroundColor: "{colors.card}"
    rounded: "{rounded.checkbox}"
    width: 20px
    height: 20px
    boxShadow: "inset 0 0 0 2px #2a0f22"
  search-popover:
    backgroundColor: "{colors.popover}"
    textColor: "{colors.popover-foreground}"
    rounded: "{rounded.lg}"
    boxShadow: "0 0 0 2px #2a0f22, 6px 6px 0 #2a0f22"
  selection-bar:
    backgroundColor: "rgba(42, 15, 34, 0.95)"
    textColor: "#ffe8f3"
    rounded: "{rounded.full}"
    padding: 10px 10px 10px 20px
    boxShadow: "0px 14px 30px -8px rgba(42, 15, 34, 0.5)"
  link:
    textColor: "{colors.hot}"
    typography: "{typography.caption}"
  brand-logo:
    asset: "twice.png (script Tw rosa sobre transparente, 581x527)"
    wordmark: "Bricolage Grotesque 800 (no app desktop o texto e o nome do app, ex. AniGUI, na fonte do site)"
---

# AniGUI Desktop — referência visual alternativa Twice Stans Galeria

## Overview

**Extração 1:1**, em 07/12/2026, da aplicação `https://www.twicestans.moe/` (`/login/` e área autenticada `/`) e de `https://nuvem.twicestans.moe/` (`Twice Stans · Galeria`). O objetivo é documentar fielmente a identidade visual alternativa do projeto — papel creme/pêssego pontilhado, tinta berinjela escura, rosa chiclete/magenta, contornos sólidos de `2px` e sombras rígidas deslocadas no estilo neo-brutalista/sticker — seguindo o mesmo formato do [DESIGN.md](DESIGN.md).

As medições foram coletadas diretamente no DOM autenticado em execução no Chromium (ShardBrowser, perfil `anigui`, viewport **1904×936**, DPR 1), inspecionando `:root`, estilos computados e as folhas CSS carregadas (`/login/`, `/` e `/` da Galeria em modo Cartões e Lista). Tokens não exercitados em tela (como estados de erro em produção) não foram inventados. Revalidado no DOM ao vivo em 2026-12-10 (anatomia dos cards de arquivo, badges de contagem por tipo, breadcrumb inclinado e logo `twice.png`), com correções nos componentes acima.

**Referência visual alternativa, não substituição automática do app atual:** enquanto [DESIGN.md](DESIGN.md) descreve o visual escuro neutro/rubi do legado Anitsu Cloud, este documento registra o visual completo do ecossistema `twicestans.moe` para um eventual tema alternativo ou modo visual dedicado no AniGUI desktop.

## Colors

Os nomes preservam as custom properties reais declaradas em `.lab` (`twicestans.moe`) e `:root` (`nuvem.twicestans.moe`), sem `--`:

- **background / bg / paper — `#fff4ec`:** base creme/pêssego da página, com padrão pontilhado radial em rosa (`rgba(255, 95, 162, 0.22)`).
- **paper-2 / muted / secondary / accent — `#ffe9dc`:** variação quente para hover de controles, estados secundários e fundo suave.
- **foreground / ink / text — `#2a0f22`:** cor principal de texto, contornos (`2px`), sombras rígidas e seção escura de destaque (`.chant` e barra flutuante).
- **ink-soft / muted-foreground — `#6b4a5e`:** textos de apoio, placeholders, headers de tabela e metadados.
- **primary / magenta — `#ff5fa2`:** ação principal, toggle ativo, realce de seleção e variante `--c0` de pasta.
- **hot / ring — `#ff2e88`:** hover de botões primários, contorno de texto display (`-webkit-text-stroke`), foco (`ring`) e links.
- **apricot — `#fcc89b`:** destaques manuscritos, breadcrumbs (70% alpha), tags de versão/marca e variante `--c1` de pasta.
- **card / popover / primary-foreground — `#ffffff`:** fundo padrão de inputs, tabela, popovers, chips e variante `--c2` de pasta.
- **card-c3 — `#2a0f22` (texto `#ffe8f3`):** variante escura `--c3` alternada nos cards de pasta da Galeria.
- **border — `#2a0f2226`:** divisores internos tracejados (`1px dashed`); contornos externos usam `#2a0f22` opaco via `box-shadow: 0 0 0 2px #2a0f22`.
- **destructive — `#c0264b`**, **success — `#2e7d4f`**, **warning — `#e0a100`**: cores semânticas presentes no CSS do site.

Diferente do `nuvem.anitsu.moe` (escuro fixo), o sistema visual do Twice Stans é **claro por padrão** e alterna cartões coloridos (`#ff5fa2`, `#fcc89b`, `#ffffff`, `#2a0f22`) sobre o papel creme pontilhado.

## Typography

O site carrega três famílias web reais (verificadas via `document.fonts` como `loaded`):

1. **Display (`--display`):** `"Bricolage Grotesque"` (weights `400..800`), usada na marca (`22px / 800`), mega-títulos (`150px` na Galeria, `180px` no `/login`, `250px` na home), títulos de seção (`64px / 800`), títulos de cards (`17px / 800`), botões (`14px–15px / 800`) e cabeçalhos de tabela (`11px / 800`, uppercase, `letter-spacing: 0.2em`).
2. **Corpo (`--body`):** `"Karla"` (weights `400`, `700`, `800`), usada no texto base (`16px / 400 / 24px`), parágrafos introdutórios (`17px`), breadcrumbs (`14px / 700`), metadados (`13px / 700`) e rodapé (`13px`).
3. **Manuscrita (`--hand`):** `"Kalam"` (`700`), usada em anotações inclinadas (`rotate(-2deg)` / `-3deg` / `-6deg`), selo da marca (`"galeria"`), contador de calendário e post-its.

| Uso | Tamanho / peso / line-height | Evidência |
|---|---|---|
| Mega título (home) | 250px / 800 / 205px, tracking -17.5px | `.lab__mega` em `twicestans.moe`. |
| Mega título (/login) | 180px / 800 / 147.6px, tracking -12.6px | `.lab__mega--sm` em `/login/`. |
| Mega título (Galeria) | 150px / 800 / 126px, tracking -9.75px | `.ts-mega` em `nuvem.twicestans.moe`. |
| Heading de seção | 64px / 800 / 57.6px, tracking -2.56px | `.chant__title` em `twicestans.moe`. |
| Estado vazio / título | 30px / 800 / 31.5px, tracking -0.9px | `.ts-state__title`. |
| Chamada manuscrita | 30px / 700 / 30px (`Kalam`) | `.ts-hand` (`rotate(-2deg)`). |
| Marca superior | 22px / 800 / 22px, tracking -0.66px | `.lab__brand` / `.ts-brand`. |
| Card de pasta / título | 17px / 800 / 20.4px, tracking -0.34px | `.ts-name`. |
| Texto base / input | 16px / 400 / 24px (`Karla`) | `body` e `.ts-search__input`. |
| Botão primário | 15px / 800 / 15px | `.ts-btn` / `.pass__cta`. |
| Chip / pill / breadcrumb | 14px / 700–800 / 14–20px | `.ts-pillbtn`, `.ts-chip`, `.ts-crumb`. |
| Metadados / footer | 13px / 400–700 / 19.5px | `.ts-meta`, `.ts-foot`. |
| Table header | 11px / 800 / 11px, tracking 2.2px | `.ts-table th` (uppercase). |
| Tag / badge uppercase | 10px / 800 / 15px, tracking 1.2px | `.ts-tag`. |

## Layout

### Canvas desktop (`nuvem.twicestans.moe` e `twicestans.moe`)

Fluxo vertical centralizado em container máximo **1240px** (`padding: 0 16px`, conteúdo útil **1208px** em `1904×936`): **top bar (`brand` + botão `voltar ao site`) → hero com título mega e chips contadores → breadcrumbs estilo fita/recorte → toolbar (busca pílula + botão selecionar + toggle Cartões/Lista) → grade responsiva ou tabela → rodapé**.

- **Fundo global:** `#fff4ec` com grade de pontos rosa (`radial-gradient(rgba(255, 95, 162, 0.22) 1.2px, transparent 1.3px)`, `22px × 22px`).
- **Top bar:** `76px` de altura total (`padding-top: 20px`), marca à esquerda (`twice stans` + tag inclinada `"galeria"` em `#fcc89b`) e pill branca `voltar ao site` à direita.
- **Hero da Galeria:** `padding-top: 40px`, subtítulo `Kalam` inclinado (`-2deg`), mega título `GALERIA` (`GALE` em `#2a0f22` + `RIA` vazado com `-webkit-text-stroke: 3px #ff2e88`), e chips contadores (`rounded-full`, `0 0 0 2px #2a0f22`).
- **Breadcrumbs (`.ts-crumbs`):** itens tipo etiqueta em `#fcc89b` (`rgba(252, 200, 155, 0.7)`) levemente inclinados (`rotate(-1deg)` / `+1deg`, raio ~6px), item atual em `#2a0f22` com texto `#fcc89b`, separador em `#ff2e88`.
- **Busca (`.ts-search__input`):** até **560px × 52px**, `border-radius: 999px`, fundo `#ffffff`, padding `0 48px 0 50px`, contorno `2px #2a0f22` + sombra `4px 4px 0 #2a0f22` (no foco muda sombra para `#ff5fa2`).
- **Toggle Cartões/Lista (`.ts-toggle`):** pill branca `0 0 0 2px #2a0f22` com `padding: 4px` e `gap: 4px`; botões `38px × 36px` (`999px`), ativo em `#ff5fa2` com ícone branco.
- **Grade (`.ts-grid`):** `repeat(auto-fill, minmax(min(100%, 280px), 1fr))`, gap **22px** vertical e **18px** horizontal (4 colunas em `1208px`, largura medida de `288.5px` por card × `80px` de altura).
- **Tabela (`.ts-table-wrap`):** wrapper branco `border-radius: 20px`, contorno `2px #2a0f22` + sombra `5px 5px 0 #2a0f22`. Header `39.5px` em `#fff4ec`; linhas `63px` separadas por `1px dashed rgba(42, 15, 34, 0.15)`.
- **Barra de seleção flutuante (`.ts-float`):** fixa em `bottom: 16px`, largura máxima `760px`, pílula escura `rgba(42, 15, 34, 0.95)` com `backdrop-filter: blur(10px)` e texto `#ffe8f3`.
- **Footer (`.ts-foot`):** `padding: 48px 0 28px`, alinhado ao container com texto `13px` em `#6b4a5e` e links em `#ff2e88`.

## Elevation & Depth

A profundidade **não** usa sombras difusas escuras nem transparência discreta como no tema antigo; ela usa **traço duro + sombra sólida deslocada (neo-brutalismo / papel recortado)**:

- **Contorno padrão:** `0 0 0 2px #2a0f22`.
- **Botões e `voltar ao site`:** `+ 3px 3px 0 #2a0f22` (no hover sobe `translate(-1px, -1px)` e sombra vai para `5px 5px 0 #2a0f22`).
- **Cards de pasta/arquivo e busca:** `+ 4px 4px 0 #2a0f22` (hover do card move `translate(-2px, -2px)` e sombra aumenta para `7px 7px 0 #2a0f22`).
- **Card selecionado (`.is-selected`):** contorno troca para `3px #ff2e88` + sombra `5px 5px 0 3px #2a0f22`.
- **Tabela:** `+ 5px 5px 0 #2a0f22`.
- **Popover de busca:** `+ 6px 6px 0 #2a0f22`.
- **Seção escura (`.chant` em `twicestans.moe`):** fundo `#2a0f22`, `border-radius: 28px`, sombra rosa `8px 8px 0 #ff5fa2`.
- **Transições:** `0.15s` para `transform`, `box-shadow`, `background` e `opacity` (respeitando `prefers-reduced-motion: reduce`).

## Shapes

- **Pills (`999px`):** botões principais, chips, barra de busca, toggles de visualização, tags, botões de ícone circulares (`38×38px`) e barra flutuante de seleção.
- **Pasta física (`.ts-card--folder`):** `border-radius: 18px` com canto superior esquerdo reto (`0px`) e aba superior (`::before` de `42% × 16px` a `-14px` do topo, `border-radius: 10px 14px 0 0`, contorno `2px #2a0f22`); altura de `80px` em 4 colunas de `1208px`.
- **Containers grandes:** `20px` na tabela, popover de busca e cards explicativos; `24px` na barra de progresso flutuante; `28px` na seção escura.
- **Ícones e checkboxes:** `14px` no tile do card (`48×48px`), `12px` no tile da tabela (`38×38px`), `6px` no checkbox (`20×20px`).

## Components

- **Botão primário (`.ts-btn` / `.pass__cta`):** pill em `#ff5fa2` (hover `#ff2e88`), texto branco `Bricolage Grotesque 800`, contorno e sombra `2px / 3px` em `#2a0f22`.
- **Cards de pasta alternados:** ciclo de cores `.ts-card--c0` (`#ff5fa2`), `.ts-card--c1` (`#fcc89b`), `.ts-card--c2` (`#ffffff`), `.ts-card--c3` (`#2a0f22`), sempre com tile de ícone `48×48px` (`box-shadow: 0 0 0 2px #2a0f22`). No DOM ao vivo (2026-12-10) a sequência observada na raiz foi damasco/branco/tinta/damasco/tinta/damasco/tinta — a cor parece atribuída por pasta, não por índice; o app desktop mantém o ciclo por índice do egui (divergência conhecida).
- **Cards de arquivo (`.ts-card--file`):** brancos, `158px` de altura (proporção ~0.55 da largura), topo com checkbox `20px` (raio `6px`, anel interno `2px`), tile de mídia `48×48px` (vídeo em `#ff5fa2` com ícone branco), tag de extensão em pílula tinta com texto damasco `Bricolage Grotesque 800 10px`, botão de download circular `38px` à direita; nome em `Bricolage Grotesque 800 17px` com quebra em 2 linhas e meta `Karla 700 13px` em tinta no formato `297.3 MB • 17 de abr. de 2026`.
- **Tiles de mídia:** vídeo em `#ff5fa2` (ícone branco), imagem em `#fcc89b` (ícone `#2a0f22`), áudio em `#2a0f22` (ícone `#fcc89b`).
- **Barra de progresso (`.ts-bar`):** faixa listrada diagonal animada entre `#ff5fa2` e `#ff2e88`.
- **Login (`/login/`):** layout em 2 colunas com mega título `TWICE STANS`, botão `Entrar com Discord` (`.pass__cta`), selo de calendário inclinado (`+2deg`) no topo e photocard interativo 3D (`.pc`, `270×416px` / `340×524px` na home) com brilho holográfico.

## Do's and Don'ts

- **Do** preservar a paleta creme pontilhada (`#fff4ec`), tinta `#2a0f22`, acento `#ff5fa2`/`#ff2e88` e as sombras rígidas deslocadas ao implementar este tema como alternativa visual.
- **Do** usar as três famílias (`Bricolage Grotesque` para display/botões/títulos, `Karla` para corpo/metadados e `Kalam` para etiquetas manuscritas) se o tema Twice Stans for adotado no app desktop.
- **Do** manter as abas nos cards de pasta (`.ts-card--folder`) e o tracejado interno (`1px dashed`) nas linhas da tabela e sugestões de busca.
- **Don't** misturar este visual claro neo-brutalista dentro do tema escuro padrão de [DESIGN.md](DESIGN.md) sem alternância explícita de tema/preset.
- **Don't** suavizar as sombras rígidas deslocadas (`3px–8px 0 #2a0f22`) com `blur` genérico — o contorno sólido sem desfoque é parte central da identidade.
