# Plano de refatoração: `desktopApp/src`

Situação: **concluído** (resultados na seção 10). Organizado por funcionalidade, como combinado depois da primeira versão (que usava quatro camadas globais). O trabalho acontece na branch `refactor/modulos`.

Os números de linha se referem ao commit `305234a`.

## 0. Ponto de partida

| Verificação | Resultado |
|---|---|
| `cargo build --locked` | OK, 0 avisos do compilador |
| `cargo test --locked` | **267 passaram, 0 falharam, 0 ignorados** no Linux. 7 execuções (6 paralelas, 1 serial), todas idênticas |
| `cargo clippy --locked --all-targets` | Saída 0, **66 avisos únicos**: 58 no app, mais 8 no código de teste |
| `cargo fmt --check` | Falha: 1.002 diferenças em 32 arquivos. Não há `rustfmt.toml` |

- Toolchain: rustc/cargo 1.101.0. Não havia nenhum nesta máquina, então instalei um em uma pasta temporária.
- O código tem 268 funções `#[test]`. `openfilenamew_matches_win32_layout` só compila no Windows.
- Os testes rodaram com `HOME`, `XDG_DATA_HOME` e `TMPDIR` isolados, sem D-Bus e sem tela.
- 36 dos 66 avisos do clippy são "este `if` pode ser unido ao de fora". `main.rs` tem a maior parte (22), seguido de `player_ui.rs` (12).
- Windows e macOS não foram compilados aqui. O CI cobre os dois, então o código `cfg` desses sistemas só é verificado depois de um push.

**Tamanho:** o pedido fala em "cerca de uma dúzia de arquivos". São **34 arquivos e 22.986 linhas** (18.248 de produção, 4.738 de testes). Só o `main.rs` tem 4.577 linhas de produção e 1.644 de testes. 50 funções passam de 60 linhas, e 9 passam de 100.

## 1. O que cada arquivo faz hoje

"Misturado" lista as responsabilidades que não deveriam estar juntas.

| Arquivo | Faz | Misturado |
|---|---|---|
| `main.rs` | `App`, `Msg`, inicialização, laço de quadros | Quase tudo: sessão, navegação, threads de download, fila de reprodução, leitor de mangá, acesso a ZIP remoto, poda de cache, presence, avisos, layout, componentes visuais, decodificação de imagens, janelas nativas de arquivo, 8 comandos de diagnóstico, leitura da linha de comando, captura de telas |
| `anitsu.rs` | Cliente da API da nuvem | Tipos da API, HTTP, novas tentativas, downloads retomáveis em sequência e em paralelo |
| `auth.rs` | Login Discord/Supabase | OAuth, cookies, abertura de URLs no sistema e estado de tela (`SessionState` guarda uma textura) |
| `vault.rs` | Arquivo cifrado da sessão | Também é dono de `data_dir()`, usado por todos os outros arquivos gravados |
| `config.rs` | Configuração embutida do cliente | – |
| `cache.rs` | Cache JSON com versão | – |
| `settings.rs` | Preferências | Formato, validação, disco, estado da janela modal, transição de tema |
| `progress.rs` | Arquivo do progresso de leitura | – (os testes estão no `main.rs`) |
| `history.rs` | Histórico de voltar/avançar | – (os testes estão no `main.rs`) |
| `media.rs` | Nomes de arquivo, extensões, ordenação, formatação | Regras puras e caminhos do cache do leitor. Testes quase todos no `main.rs` |
| `downloads.rs` | Fila de downloads | Regras da fila, gravação, limite de simultâneos, **favoritos**, **cache LRU de capas** |
| `catalog.rs` | Catálogo de anime | `Entry`, regras de busca, HTTP, cache em disco, threads, estado de tela |
| `manga.rs` | Catálogo de mangá | HTTP e cache, mais regras puras de consulta |
| `chapter.rs` | Páginas em ZIP/RAR/imagem | Listagem, extração e decodificação (coeso) |
| `external.rs` | MPV/VLC | Abertura do processo, montagem da playlist e um proxy HTTP local |
| `player.rs` | mpv embutido | FFI, carga da biblioteca, desenho em OpenGL, API de controle, estado de tela |
| `presence.rs` | Presence do Discord | Reconhecimento de título/episódio, montagem do cartão, thread de IPC |
| `playlist.rs` | Playlists | Modelo, gravação, estado de tela com texturas |
| `reader.rs` | Estado do leitor | Só o estado; os tipos que ele usa estão no `main.rs` |
| `*_ui.rs`, `explorer`, `header`, `sidebar`, `modals`, `transfer` | Telas | Em geral já seguem um bom padrão: `draw` devolve uma ação, `apply` muda o estado. `explorer` e `header` também definem estado ou menus |
| `ui_kit`, `icons`, `theme`, `theme_transition`, `gallery` | Apoio ao desenho | – |

## 2. Dependências e estado global

**Na prática, o crate é um módulo só.** Doze arquivos (`catalog_ui`, `connect_ui`, `explorer`, `header`, `modals`, `player_ui`, `playlist_ui`, `reader`, `reader_ui`, `sidebar`, `transfer`, `ui_kit`) começam com `use super::*`. O `main.rs` reexporta seis módulos inteiros com `*`, e mais dois só para os testes. Assim, qualquer arquivo pode usar qualquer coisa sem declarar.

Dependências circulares:

- `main` ↔ todos os doze arquivos acima
- `main` ↔ `auth` (`Msg`, `refresh_shared`)
- `main` ↔ `catalog` (`Msg`, `decode_cover`)
- `main` ↔ `settings` (`Modal`, `downloads_dir`)
- `main` ↔ `playlist` (`decode_tex`)
- `catalog` ↔ `manga` (`Entry`)
- `player` ↔ `player_ui` (`VolumeKeys`)
- `media` → `player` (`Chapter`): não é circular, mas um módulo puro depende de FFI

Estado global:

| Item | Proposta |
|---|---|
| `downloads::NEXT_JOB_ID` | Remover; a fila passa a ser dona do contador |
| `theme::MODE` | Manter. Toda função de cor lê esse valor, então passá-lo explicitamente mexeria em toda chamada de desenho |
| `vault::SAVE_LOCK`, cadeado em `refresh_once` | Manter. Protegem recursos do processo inteiro: o arquivo da sessão e o refresh token de uso único |
| `config::CONFIG`, `API` do mpv, carregadores de GL, ícone do AniList | Manter. São caches gravados uma única vez |

## 3. Principais problemas, por impacto

1. **`App` faz tudo** (`main.rs:143-2640`): cerca de 35 campos e 90 métodos que cobrem tela, entrada/saída e regras de negócio.
2. **Sem fronteiras entre módulos**: os imports com `*` e os ciclos acima.
3. **Um tipo de mensagem para tudo**: `Msg` mistura sessão, busca, catálogo, mangá e varredura de pastas. Alguns tratamentos têm casos que nunca acontecem (`App::apply`, `poll_session`).
4. **Trabalho de rede e disco escrito dentro de métodos de tela**: `start_job`, `reader_open_inner`, `open_reader`, `go_internal`, `ensure_cover`. Não dá para testá-los sem um `App`.
5. **Erros como texto**: o cancelamento é o texto `"__cancelled__"` (`start_job`, `finish_job`), e a sessão vencida é detectada com `contains("HTTP 401")` (`apply_failed`).
6. **Responsabilidades fora do lugar**: `data_dir` em `vault`, favoritos e capas em `downloads`, estado de tela em `auth`, `catalog`, `playlist`, `player` e `settings`.
7. **Duplicação**:
   - `poll_catalog` / `poll_mangas`, e `App::apply` / `CatalogState::apply_*`
   - `catalog_content` / `mangas_content`
   - Duas montagens completas de `Reader { .. }` e três de `Job { .. }`
   - Download paralelo com alternativa sequencial em `start_job` e `dl_cmd`
   - Três funções `now()`
   - Carga da sessão repetida em quatro comandos de diagnóstico
   - Moldura dos menus suspensos e o código de clique fora em cinco menus
8. **Funções grandes demais**: `profile_menu_draw` (155), `icons::draw` (141), `reader_draw` (129), `icons::path` (129), `cover_picker_draw` (128), `Player::render` (125), `header_modes` (108), `player_transport` (103), `connect_draw` (102). `icons::draw` é uma tabela simples de ícones e deve ficar como está.
9. **Pânico em falhas que podem acontecer**: `lock().unwrap()` em `main.rs:342, 386, 803, 1385` e `downloads.rs:233, 242`, e `CString::new(..).unwrap()` em `Player::new` e `Player::command`.
10. **Testes longe do código**: o `main.rs` guarda testes de `media`, `history`, `progress`, `downloads`, `reader_ui` e `player_ui`.
11. **Código escondido ou sem uso**: um `#![allow(dead_code)]` no arquivo inteiro em `anitsu.rs`, duas funções de `auth.rs` usadas só em testes, parâmetros ignorados (raio de `gradient_rect`, `CheckSpec.checked`) e uma variável sem uso em `extract_episode`.

## 4. Estrutura proposta

Um crate só, **agrupado por funcionalidade**. Dentro de cada uma, o arquivo separa o assunto: regras, entrada/saída, estado ou tela.

**Regras de dependência**

1. Arquivos de regra (`queue`, `modes`, `entry`, `model`, `files`, ...) não usam egui, rede nem disco.
2. Só arquivos de `ui`, `state` e `app` usam egui. Exceção: `player/mpv`, cujo trabalho é desenhar no contexto OpenGL do egui.
3. Uma funcionalidade pode usar os módulos compartilhados (`cloud`, `platform`, `ui`, `config`) e as regras ou os dados de outra, nunca a tela dela.
4. Só `app` liga funcionalidades inteiras. Os blocos `impl App` ficam na funcionalidade que atendem.
5. Sem traits para serviços: cada um tem uma implementação só, e os testes já trocam a rede por um servidor local.

```text
desktopApp/
├── src/
│   ├── main.rs          atributo windows_subsystem + chamada de run()
│   ├── lib.rs           lista de módulos; run() é o único item público
│   ├── config.rs        configuração embutida do cliente
│   ├── cli.rs           argumentos e despacho; os comandos ficam em cli/diagnostics.rs
│   ├── app.rs           App e a construção dele
│   ├── app/             laço de quadros, mensagens, navegação, canvas, avisos, captura de tela
│   ├── cloud/           cliente do Anitsu: tipos, cliente, download
│   ├── session/         auth, cofre, perfil, renovação, estado, cartão de login
│   ├── library/         regras de arquivos, histórico, favoritos, explorador, cabeçalho, barra lateral
│   ├── catalog/         obra e busca, APIs de anime/mangá, capas, estado, telas
│   ├── downloads/       regras da fila, limite, execução, varredura de pastas, arquivo, estado, painel
│   ├── player/          mpv, players externos, proxy, capítulos, reprodução, controles
│   ├── playlist/        modelo, arquivo, estado, tela e seletores
│   ├── reader/          modos, arquivos, ZIP remoto, cache, progresso, estado, tela
│   ├── presence/        reconhecimento de título/episódio, cartão do Discord e conexão
│   ├── settings/        modelo e arquivo, estado, modais
│   ├── platform/        pastas, relógio, cache JSON, abrir URL, seletor de imagem
│   └── ui/              tema, ícones, componentes, imagens, formatação de texto
└── tests/
    └── cli.rs           roda o binário de verdade em uma pasta isolada
```

Cada `foo.rs` com testes ganha um `foo/tests.rs`. As telas mantêm o padrão `draw → ação → apply`.

**O que vai em `tests/`:** a única função pública é `run()`, e nada deve virar público só por causa dos testes, então `tests/` guarda os testes de linha de comando.

**O que não pode mudar:** o nome do binário `anigui-desktop`, todas as opções de linha de comando e variáveis `ANIGUI_*`, nomes e formatos dos arquivos na pasta de dados, a entrada no cofre do sistema, os ids dos componentes no egui e todo o texto visível.

## 5. Para onde vai o código existente

| Hoje | Novo lugar |
|---|---|
| `main.rs`: `main`, `arg_value`, comandos de diagnóstico | `lib.rs`, `cli.rs`, `cli/diagnostics.rs` |
| `main.rs`: `App`, laço de quadros, `Msg`, `apply*`, `go*`, `canvas`, avisos | `app.rs`, `app/*` |
| `main.rs`: carga e renovação da sessão, campos do perfil, login | `session/*` |
| `main.rs`: `start_job`, `scan_folder`, `queue_plan` | `downloads/*` |
| `main.rs`: reprodução, fila, player externo | `player/*` |
| `main.rs`: tipos do leitor, `RemoteZip`, poda do cache, `reader_*` | `reader/*` |
| `main.rs`: conteúdo e rodapé do explorador, colunas da tabela | `library/*` |
| `main.rs`: telas de catálogo e de mangá, `split_hits`, `filter_mangas`, links | `catalog/*` |
| `main.rs`: `update_presence` | `presence/*` |
| `main.rs`: `decode_*`, `draw_cover`, pílulas, botões | `ui/*` |
| `main.rs`: `pick_image`, `downloads_dir`; `auth::open_url`; `vault::data_dir` | `platform/*` |
| `anitsu.rs` | `cloud/*` |
| `auth.rs`, `vault.rs`, `connect_ui.rs` | `session/*` |
| `media.rs`, `history.rs`, `explorer.rs`, `header.rs`, `sidebar.rs`, favoritos de `downloads.rs` | `library/*` |
| `catalog.rs`, `manga.rs`, `catalog_ui.rs` | `catalog/*` |
| `downloads.rs`, `transfer.rs` | `downloads/*`; `CoverCache` vai para `catalog/` |
| `player.rs`, `external.rs`, `player_ui.rs` | `player/*` |
| `playlist.rs`, `playlist_ui.rs` | `playlist/*` |
| `chapter.rs`, `progress.rs`, `reader.rs`, `reader_ui.rs` | `reader/*` |
| `presence.rs` | `presence/*` |
| `settings.rs`, `modals.rs` | `settings/*` |
| `cache.rs` | `platform/` |
| `theme*.rs`, `gallery.rs`, `icons.rs`, `ui_kit.rs` | `ui/*` |

Os 77 testes do `main.rs` vão para perto do código que cobrem. Os que precisam de um `App` inteiro vão para `app/tests.rs`.

## 6. Comportamento importante sem testes

**Ganha testes antes de o código ser reorganizado:**

- Navegação de voltar/avançar/subir pelo `App`, inclusive pulando playlists excluídas
- O que sair da conta limpa
- Fila de reprodução: próximo, anterior, fim do arquivo, ordem aleatória
- `start_job`: volta do paralelo para o sequencial, cancelamento e texto do erro
- `scan_folder` com um servidor local: ordem, filtro e caminhos aninhados
- `finish_job` e quais downloads são gravados em `queue.json`
- Abertura de um capítulo de dentro de um contêiner ZIP ou RAR
- JSON de preferências, fila, progresso, favoritos e playlists: nomes dos campos e valores padrão, para os arquivos gravados continuarem compatíveis
- `Presence::update`: quais mudanças são enviadas e quais são ignoradas
- Linha de comando: código de saída e mensagem sem sessão

**Não dá para cobrir automaticamente aqui:** desenho do mpv/OpenGL, cofre do sistema, login de verdade, Discord ao vivo, janelas nativas de arquivo e a aparência exata de cada tela. As telas são comparadas por captura (seção 9).

## 7. Bugs e dúvidas encontrados

Nenhum foi corrigido durante a refatoração, exceto o 13. Depois dela foram corrigidos todos os outros. As referências de arquivo e linha são da estrutura antiga. "Confirmado" quer dizer que rodei uma pequena reprodução fora do projeto; "pela leitura" quer dizer que segui o código, mas não reproduzi.

| # | Problema | Evidência |
|---|---|---|
| 1 | **Enter nunca abre a página de busca.** `header.rs:448` verifica `has_focus()`, mas o egui tira o foco no mesmo quadro em que o Enter é apertado. O app manda o usuário apertar Enter (`header.rs:594`). `lost_focus()` é a verificação documentada. **Corrigido.** | Confirmado com egui 0.37 |
| 2 | **Os episódios 20 e 200–209 ficam sem número no cartão do Discord**, em nomes como `Anime - 20.mkv`. O filtro pensado para anos também recusa tudo que começa com "20" (`presence.rs:331`). `S01E20` funciona. **Corrigido.** | Confirmado |
| 3 | **Um download cancelado pode voltar depois de reabrir o app.** Cancelar um download em andamento não grava a fila depois que ele para, e a gravação periódica só roda enquanto há algo ativo (`main.rs:3849`, `transfer.rs:130`). **Corrigido.** | Pela leitura |
| 4 | **"Buscando…" pode ficar preso.** Abrir uma pasta durante uma busca substitui o `self.rx` compartilhado, então o resultado da busca se perde e `search_loading` fica ligado até o texto mudar. **Corrigido.** | Pela leitura |
| 5 | **Abrir a página de busca enquanto uma pasta carrega pode perder o resultado da pasta**, pelo mesmo motivo. Hoje o bug 1 esconde este, então corrigir o 1 o expõe. **Corrigido.** | Pela leitura |
| 6 | **Sair da conta não interrompe o que está em andamento.** Uma carga ou renovação de token que termine depois pode restaurar a sessão ou gravá-la de novo. **Corrigido.** | Pela leitura |
| 7 | **Qualquer erro de leitura no cofre do sistema troca a chave de cifra** (`vault.rs:78`). Se o cofre falhar na leitura mas aceitar a escrita, a sessão gravada fica ilegível e o usuário precisa entrar de novo. **Corrigido.** | Pela leitura |
| 8 | **Capa de playlist ou nome de série errados em títulos parecidos.** `starts_with(folder)` não tem a barra no final, então `Naruto` casa com `Naruto Shippuden` (`playlist_ui.rs:138, 328, 419`). `presence.rs` já evita isso. **Corrigido.** | Pela leitura |
| 9 | **O modo webtoon carrega a primeira página duas vezes.** Ela entra no cache e o cache é limpo no mesmo tratamento (`apply_reader_msg`, `Opened`). **Corrigido.** | Pela leitura |
| 10 | **Fechar o leitor não cancela o download de um contêiner RAR**, porque o sinal de cancelamento é local e nunca é ligado (`reader_open_inner`). **Corrigido.** | Pela leitura |
| 11 | **Uma página de erro HTTP pode ser gravada como capa**, porque o status não é verificado (`catalog.rs:262`). Essa capa fica quebrada até o arquivo ser apagado. **Corrigido.** | Pela leitura |
| 12 | **Cancelar as configurações logo depois de escolher um tema pode deixar o tema novo na tela**, em até cerca de 0,15 s: `finish()` aplica o tema pendente depois do cancelamento. **Corrigido.** | Pela leitura |
| 13 | **`parses_content_range` nunca rodava**: faltava o `#[test]` (`anitsu.rs:810`). **Corrigido nesta refatoração.** | Pela leitura |
| 14 | **`parses_range_header` não tem como falhar**: ele faz as verificações em uma thread que ninguém confere (`external.rs`). **Corrigido.** | Pela leitura |

Observações menores: `settings.json`, `queue.json` e o cache do catálogo não são gravados de forma atômica, ao contrário das playlists e do progresso. A confirmação de baixar pasta diz "Só os vídeos", mas áudio e mangá também são baixados.

## 8. Etapas da migração

Um commit por etapa; "vários" quer dizer um commit por item. Todo commit precisa compilar, passar nos testes, não criar avisos no clippy e manter o nome de todos os testes do ponto de partida.

**Rede de segurança**
1. Aplicar só o `cargo fmt`, para os próximos diffs mostrarem apenas mudanças de verdade.
2. Mover os testes para `foo/tests.rs`, sem alterá-los.
3. Adicionar testes para o comportamento da seção 6, e `tests/cli.rs`.

**Fronteiras**
4. Criar `lib.rs` com `run()` e reduzir `main.rs` à chamada de abertura.
5. Trocar `use super::*` e as reexportações com `*` por imports explícitos.

**Só mudança de lugar**
6. Tirar os módulos compartilhados, e depois cada funcionalidade, da pasta única e do `main.rs` (vários).

**Melhorias**
7. Erros com tipo próprio no lugar de `"__cancelled__"` e `contains("HTTP 401")`, com as mesmas mensagens.
8. Remover a duplicação da seção 3 (vários).
9. Substituir `lock().unwrap()` e os `unwrap` de `CString`; passar o contador de downloads para a fila.
10. Dividir as funções grandes demais (vários).
11. Remover `#[allow(dead_code)]` e o código comprovadamente sem uso.
12. Reduzir a visibilidade, documentar, zerar o clippy, atualizar os caminhos em `THIRD-PARTY.md`.

**Efeito visível da etapa 9:** se uma thread de segundo plano quebra com um cadeado na mão, hoje o app quebra junto; depois, ele continua rodando. Um caminho de mídia com um caractere NUL mostra um erro em vez de derrubar o app.

## 9. Decisões

1. Organizado por funcionalidade, sem traits para implementações únicas.
2. Estilo padrão do rustfmt.
3. As telas são comparadas com capturas do `--demo` antes e depois.
4. Os bugs ficam para um trabalho separado, exceto o `#[test]` que faltava (13), que só afeta os testes.
5. Mensagens de commit e comentários no código continuam em português.

## 10. Resultados

| Verificação | Antes | Depois |
|---|---|---|
| Compilação | 0 avisos | 0 avisos |
| Testes | 267 passaram | 286 unitários + 2 de linha de comando, todos passaram; o nome de todos os testes originais continua lá |
| Clippy (todos os alvos) | 66 avisos | 0 |
| `cargo fmt --check` | falha em 32 arquivos | passa |
| Windows e macOS | não verificados | `cargo check --all-targets` passa; não foram linkados nem executados |
| Maior arquivo de produção | `main.rs`, 4.577 linhas | `settings/form.rs`, 697 linhas |

14 capturas do `--demo` são iguais às do binário original. A lista e a playlist no TWICE escuro diferem em até 3/255 na cor, e já diferiam entre duas execuções do original.

**Desvios**

- O contador global de downloads (`NEXT_JOB_ID`) fica. Um id não pode ser reaproveitado enquanto uma thread antiga ainda o usa, e mover o contador exigiria mudar o tipo da fila compartilhada sem resolver um problema.
- 19 funções ainda têm 100 linhas ou mais, chegando a 161. São código de desenho em sequência (duas são tabelas de ícones), e o estilo padrão do rustfmt as deixa mais longas.
- `start_job` não tem teste próprio. A parte com lógica, a alternativa para quando o servidor ignora `Range`, foi para `Client::download_ranges` e tem teste.
- Restam dois `#[allow]`, ambos explicados no código: cores do tema com nome de constante, e dois campos de que o serde precisa para distinguir os formatos de erro da API.

**O que o usuário pode notar**

- Uma quebra em uma thread de segundo plano com um cadeado na mão não derruba mais a janela.
- Um endereço de mídia com um caractere NUL mostra "endereço do vídeo inválido" em vez de derrubar o app.
- `--net-check` mostra um erro em vez de entrar em pânico se o cliente HTTP não puder ser criado.

**Não exercitado:** login de verdade, reprodução, leitura de mangá, downloads do servidor real e Discord.
