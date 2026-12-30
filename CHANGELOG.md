# Changelog

Formato baseado em [Keep a Changelog](https://keepachangelog.com/pt-BR/1.1.0/); o projeto usa
versionamento semântico a partir da 0.3.0. O texto publicado de cada release fica em
[Releases](https://github.com/SouBryan/anigui-rust/releases).

## [Não lançado]

## [0.7.6] — 2026-12-30

### Adicionado

- **Botão 0–9** no filtro do catálogo, para as obras que não têm letra, como 11eyes e 20th Century Boys.

### Alterado

- Downloads que ficaram **pela metade na 0.7.5** recomeçam do zero, porque não dá para saber se o pedaço salvo é
  do mesmo arquivo.

### Corrigido

- **Downloads dentro da pasta de dados do app** não são mais apagados pelo desinstalador, por "Apagar meus
  dados" nem pelos limites das capas e do leitor. O AniGUI agora só apaga ali os arquivos que ele mesmo criou.
- **Filtro A–Z do catálogo** encontra as obras com ano ou número no começo do nome, como
  `[1981] Dr. Slump`: vale a letra da pasta em que a obra está.
- **Capítulo decimal** não é mais pulado: depois do 10 o leitor abre o 10.5, e só então o 11. Vale também para
  a ordem das páginas, das filas e dos downloads de pasta.
- **Capítulo ou vídeo corrompido** ao fechar e abrir de novo, ou cancelar e retomar, enquanto o download
  anterior ainda estava parando.
- **Baixar de novo depois de cancelar** continua de onde parou, em vez de recomeçar em `nome (1)`.
- **Download em 1 parte** não falha mais ao passar de 1 hora. Agora só falha após 2 minutos sem receber nada.
- **Erro 416 repetido** quando o arquivo no servidor ficou menor que o pedaço já baixado.
- **Falha ao juntar as partes** não descarta mais o que já tinha sido baixado.

### Segurança

- **Playlist temporária do MPV e do VLC** só pode ser lida pelo dono e é apagada ao fechar o app. No Linux,
  outro usuário do mesmo computador conseguia ler o arquivo e acessar os vídeos da fila.

## [0.7.5] — 2026-12-29

### Adicionado

- **Versões portáteis de verdade**: `.zip`, `.tar.gz` e AppImage guardam os dados na pasta `AniGUI-dados`, ao
  lado do programa. Na primeira abertura, o que a versão anterior guardava na pasta do sistema é copiado para
  lá, e o original fica. Em outro computador é preciso entrar de novo.
- **Apagar meus dados** nas Configurações, em todas as plataformas, e a mesma opção em uma caixinha no
  desinstalador do `setup.exe`. Os downloads ficam.
- **Limite de 500 MB para as capas.** As do catálogo mais antigas saem primeiro; as que você escolheu para
  playlists nunca são apagadas.

### Alterado

- **Um AniGUI só no Windows**: `setup.exe` e `.msi` substituem um ao outro, inclusive vindo de versões
  anteriores, em x64 e ARM64.
- A release só é publicada depois de os testes passarem, incluindo instalação e player nos pacotes.

### Corrigido

- **AppImage e `.tar.gz` sem o FFmpeg**: o player embutido não carregava em Linux sem o mpv instalado. Os
  pacotes agora levam as dependências e por isso ficaram maiores.
- **MPV, VLC e navegador** abertos pelo AppImage ou `.tar.gz` não herdam mais as bibliotecas do pacote.
- **`.rpm`** agora instala o libmpv junto.
- **Tela preta piscando ao entrar em tela cheia** no player embutido, no Windows. Sair da tela cheia também
  ficou mais suave.
- **Enter na busca** agora abre a página com todos os resultados, como a tela já prometia.
- **"Buscando…" preso na tela** ao abrir uma pasta antes de a busca terminar.
- **Sair da conta** agora interrompe o que estava em andamento. Antes, uma pasta ou renovação que terminasse
  depois podia entrar na conta de novo. Os downloads ficam pausados na fila, para retomar depois do login.
- **Falha ao ler o cofre do sistema** não apaga mais a sessão salva.
- **Download cancelado** não volta mais para a fila depois de fechar e abrir o app.
- **Fechar o leitor** agora interrompe o download de um volume em RAR.
- **Modo contínuo do leitor** não carrega mais a primeira página duas vezes.
- **Fechar o app no meio de uma gravação** não deixa mais fila, preferências, capa ou capítulo pela metade.
- **Episódios 20 e 200 a 209** voltam a aparecer com número no Discord.
- **Capa e nome da obra errados** quando um título começa igual a outro, como Naruto e Naruto Shippuden.
- **Capa quebrada para sempre** quando o servidor respondia com erro. As que já estavam quebradas são baixadas
  de novo.
- **Cancelar as configurações** logo depois de escolher um tema não deixa mais o tema novo na tela.
- O aviso de **baixar a pasta** agora diz que leva vídeos, áudios e mangás.

## [0.7.3] — 2026-12-27

### Adicionado

- **Organização dos downloads** em **Configurações**: **Pasta do anime** (`Naruto/01.mkv`),
  **Como no acervo** (todas as subpastas da nuvem) ou **Sem pasta** (padrão, como era antes: episódio solto no
  destino). Vale para episódio avulso, "Baixar selecionados" e pasta inteira.
  Contribuição de [lucabarbos](https://github.com/lucabarbos) ([#23](https://github.com/SouBryan/anigui-rust/pull/23)).

### Corrigido

- **Botão do AniList abria página 404**: o link levava o id interno do app, que é negativo
  (`anilist.co/manga/-158536`). Afetava todas as séries com o botão.
- As Configurações rolam quando a janela é baixa, em vez de os botões cobrirem os últimos campos.
- **Capítulo de contêiner que sumia do cache** ([#29](https://github.com/SouBryan/anigui-rust/issues/29)):
  a limpeza do cache do leitor podia apagar o `.zip`/`.rar` baixado logo depois de listar os capítulos
  dele, e abrir o capítulo falhava com arquivo não encontrado. Acontecia com contêiner acima de 2 GiB,
  ou mais antigo que o resto de um cache cheio. O contêiner listado agora fica até você sair dele.

## [0.7.2] — 2026-12-27

### Adicionado

- **Botão do AniList no leitor**: quando a série não tem par no MyAnimeList — oito títulos do catálogo
  de mangá, como `Senya Ichiya Monogatari` e `Umineko no Naku Koro ni` —, o botão do cabeçalho leva à
  página do AniList em vez do MAL, com a marca do AniList no lugar do texto, no mesmo tamanho e na
  mesma cor da pílula `MAL`.
- **Página por `Range` no leitor**: `.zip`/`.cbz` de capítulo único — zip com as páginas dentro, e não
  com capítulos dentro — agora entrega as páginas uma a uma, sem baixar o arquivo inteiro. Abrir um
  `.cbz` de 230 MB cai de 230 MB para uns 2 a 3 MB, e cada página custa o trecho dela mais um bloco de
  256 KB. `.rar`, contêiner de capítulos e servidor sem `Range` continuam baixando o arquivo.
- **Barra de progresso ao abrir capítulo**: enquanto o arquivo desce para o cache do leitor, o lugar do
  "Abrindo mangá…" mostra a mesma barra do download de anime — centrada, cores do tema e `baixado /
  total` embaixo —, e o texto normal volta quando a primeira página está na tela. Vale para contêiner e
  para `.rar` de capítulo único.

### Corrigido

- **O app pedia login sem precisar**: um `403` passageiro apagava a sessão salva, duas renovações ao
  mesmo tempo podiam derrubar uma à outra e uma falha ao gravar o cofre passava calada. Agora só o
  **Logout** apaga a sessão e as renovações acontecem uma por vez.
- **Player embutido dava erro depois de 1 hora aberto**: o proxy guardava o cookie do momento em que
  subiu. Agora, num `401`, a sessão é renovada e o pedido é repetido.
- **Player externo podia perder a conexão** no Windows e no macOS quando o pedido do MPV/VLC demorava
  um instante a chegar.
- **Login podia não concluir** no Windows e no macOS quando o retorno do navegador demorava um
  instante a chegar.
- **Conta sem acesso ao acervo ficava presa** na tela de erro. Agora volta ao login com o motivo, e a
  tela de erro tem o botão **Sair**.
- **Fila de downloads**: pausar agora vale também para quem espera a vez (a fila restaurada não ficava
  presa em "Pausar fila"), e cancelar tudo não mexe no que já terminou ou falhou.
- **Capítulo de dentro de um contêiner `.rar` remoto não abria** ("invalid Zip archive").
- **Preferências zeradas** quando faltava um campo antigo no `settings.json`.
- **Player com tarja preta sobrando**: o quadro agora segue o formato do vídeo.
- **Nome de pasta com a fonte errada** fora do tema TWICE escuro.
- **Capítulo com páginas AVIF dizia "Capítulo sem imagens dentro"**: o leitor agora abre `.avif`
  avulso ou dentro de `.zip`/`.cbz`/`.rar`/`.cbr`. A decodificação usa a dav1d, ligada ao executável.
- **Série em pasta acima de subpastas ficava sem nome, capa e botão do site** (relato do
  `Bocchi the Rock`, cujo capítulo mora em `Bocchi the Rock/[2022] Bocchi the Rock!/<release>/`): a
  série só era reconhecida quando o nome da pasta terminava o caminho, então o player e o Rich
  Presence ficavam com o nome do arquivo. Agora vale a pasta de série mais funda que começa o caminho,
  sem sequestrar a série cujo nome é prefixo de outra (`Naruto` x `Naruto Shippuden`).
- **Abrir o app direto no player ou no leitor deixava a série sem os dados do catálogo**: quem clica
  num episódio e cai no login, ou abre o app já no player, nunca carregava o catálogo, e a série
  ficava sem o botão do site e o Rich Presence sem a capa. O catálogo de anime passou a carregar antes
  de retomar o clique pendente, e o de mangá também carrega quando o capítulo é aberto por uma
  playlist.
- **Capítulo com a extensão trocada agora abre**: parte do acervo tem `.cbr` que é zip por dentro
  (`Tokyo Summer of the Dead 01.cbr` é o caso relatado) e o leitor confiava só no nome do arquivo,
  então esses capítulos morriam em "rar inválido". Agora são os primeiros bytes do arquivo que decidem,
  localmente e também no caminho remoto — ali com um pedido de 8 bytes, sem baixar o capítulo —, e vale
  nos dois sentidos (`.cbr` que é zip e `.cbz` que é rar).
- **Página que falhava ficava presa em "carregando"** até reabrir o capítulo. Agora passar por ela de
  novo tenta outra vez, tanto na virada quanto na rolagem do modo contínuo.
- **Token vencido com o capítulo aberto**: a página seguinte falhava até reabrir. Agora o cliente é
  renovado e a página é pedida de novo.
- **Fechar o leitor no meio de uma leitura remota** agora cancela o que estava descendo, em vez de
  deixar a thread terminar sozinha.
- **Cancelar nas configurações agora desfaz a troca de tema**: o seletor gravava o tema no disco no
  próprio clique e o **Cancelar** só voltava os outros campos, então sair sem salvar deixava o tema
  novo, na tela e no arquivo. Agora a troca só aplica na hora, quem grava é o **Salvar**, e o
  cancelar devolve o modo e as cores do que estava salvo.

### Interno

- **Telas fora do `main.rs`**: a grade do catálogo e a busca foram para `catalog_ui.rs`, o menu da
  conta para o `header.rs` (onde o chip do perfil já morava), o menu de botão direito para o
  `explorer.rs` (onde o alvo já morava) e o cartão de login para `connect_ui.rs`. Cada uma devolve
  uma ação (`CatalogAction`, `ProfileAction`, `CtxAction`, `ConnectAction`) que um `apply_*` do
  próprio módulo aplica, como as outras telas. No `main.rs` ficou só o quadro, o despacho das
  mensagens e a interação.
- **Assinaturas com struct no lugar de parâmetros soltos**: `BarView`, `HeaderSpace`, `RowSpec`,
  `RowsSpec`, `HeadSpec`, `ButtonSpec`/`CheckSpec`, `PillSpec`, `VolumeSpec`, `MenuSpec`,
  `ModesSpec`, `CardSpec`, `NameSpec`, `ChipSpec`, `PlaylistSpec`, `TreeSpec`, `BalloonSpec`,
  `ArcSeg`, `LoadingNote`, `ParallelSpec`, `Relay` e `Loaded` aposentaram as funções de sete
  parâmetros ou mais. O ganho não é só a contagem: em pares do mesmo tipo, como os dois
  `&AtomicBool` do download e o par `Socket`/`Cookie`, trocar de lugar compilava calado.

## [0.7.1] — 2026-12-23

### Adicionado

- **Aviso do acervo**: card no canto do explorador lembrando que o AniGUI não conta como acesso ao
  acervo e que é preciso abrir o site no navegador com a conta do Discord a cada dois meses para não
  perder o acesso. O botão **Abrir o acervo** leva ao endereço do `client.config.json` e o aviso
  volta a cada **1 semana**, **2 semanas** ou **1 mês**, escolhido em **Configurações > Aviso do
  acervo** (padrão: 2 semanas). O prazo conta pelo relógio do sistema, então vale mesmo com o PC
  desligado no meio.

## [0.7.0] — 2026-12-22

### Adicionado

- **Leitor de mangá**: abre capítulos do acervo de mangás em `.zip` (lido por `Range`, sem baixar
  o arquivo inteiro), `.rar`/`.cbz` e pastas de imagens; navegação por teclado (setas, espaço,
  PageUp/PageDown, Home/End), modos de leitura **LTR**, **RTL** e **webtoon** em coluna contínua,
  zoom e encaixe pela largura, progresso salvo por capítulo e passagem automática para o próximo.
- **Seção Mangás** com catálogo próprio: capa, ano, volumes e nota, busca e filtro A–Z.
- **Contêineres no acervo**: pasta que guarda os capítulos num `.zip` abre como lista de capítulos,
  e o selo de volumes mostra quanto a pasta tem em relação ao catálogo (`8/26 volumes`).
- **Rich Presence**: cartão genérico, sem a marca do AniGUI (com aplicativo próprio quando a
  atividade é mangá), capa do mangá vinda do MyAnimeList durante a leitura e botão
  **Ver no MyAnimeList**.
- **Tema `TWICE escuro`**: quarta opção em **Configurações > Tema**, com paleta escura, fontes
  Bricolage Grotesque/Karla e fundo animado; o tema escolhido passa a ser aplicado na hora, com
  transição circular a partir do clique (contribuição de Saitama).
- **Aviso de estrela**: card dispensável no canto do explorador convidando a dar uma estrela no
  repositório; depois do primeiro clique ele não aparece mais.

### Corrigido

- Paginação do acervo quando o servidor não informa o total de páginas.
- Listagem e busca repetem a tentativa em `429`/`503`, respeitando o `Retry-After`.
- Cache dos catálogos grava a versão do formato e é ignorado quando o formato muda (cache antigo,
  sem `mal_id`, carregava a lista pela metade).
- Grade de mangás filtra e ordena pelo cache em vez de refazer o trabalho a cada quadro.
- Cache do leitor de mangá com teto de memória, e fim da página que falhava em laço.
- Listagem de pastas mostra todas as entradas, sem corte em 200.
- Selo de volumes ignora `.zip` que é contêiner de capítulos, em vez de contar como volume.

## [0.6.12] — 2026-12-10

### Adicionado

- **Colunas da lista redimensionáveis (acervo)**: arrastar a divisória entre Nome/Tamanho e
  Tamanho/Modificado no cabeçalho muda a largura de cada coluna (cursor de resize, estilo
  Explorer); o Nome absorve o resize da janela. Vale só na sessão atual.
- **Player: clique no vídeo pausa/continua também fora da tela cheia**, **duplo clique entra/sai
  da tela cheia** e **clicar fora do card fecha o player** (para o carregamento em fundo).

## [0.6.11] — 2026-12-07

### Adicionado

- **Tema `TWICE` (Twice Stans Galeria)** ([DESIGN-TWICESTANS.md](DESIGN-TWICESTANS.md)): terceira
  opção em **Configurações > Tema** (à direita de **Claro**), com paleta clara `#fff4ec` /
  `#2a0f22` / `#ff5fa2` / `#fcc89b`, papel pontilhado na área central, cards de pasta com aba e
  cores alternadas, contornos e sombras rígidas neo-brutalistas, busca/toggle em pílula e logo
  oficial (`twice.png`) com título `anigui galeria`.

## [0.6.10] — 2026-12-07

### Segurança

- **Dependabot Alerts + Security/Version Updates**: adicionado `.github/dependabot.yml` monitorando
  `/desktopApp` (`cargo`) e ações do GitHub (`github-actions`).

- **Dependências atualizadas via `cargo audit`** (0 vulnerabilidades restantes no `Cargo.lock`):
  - `serde_json`: `1.0.154` → `1.0.157` (`RUSTSEC-2026-0649`, `RUSTSEC-2026-0650`).
  - `url`: `2.5.8` → `2.5.9` (`RUSTSEC-2026-0592`).
  - `zip`: `2.6.1` → `9.9.0` (`RUSTSEC-2026-0367`, `0368`, `0369`, `0429`, `0545`, `0548`).
  - `pin-project-lite`: `0.2.17` (yanked) → `0.2.19`.

## [0.6.9] — 2026-12-07

### Adicionado

- **Toggle do Discord Rich Presence nas configurações**: nova opção `Ligado` / `Desligado` em
  **Configurações** (entre **Tema** e **Player**, ligada por padrão). Ao desligar, a atividade
  atual é limpa imediatamente do perfil do Discord.

## [0.6.8] — 2026-12-07

### Adicionado

- **Discord Rich Presence** (`#10` por `KingTimer12`, expandido na `main`): exibe no perfil do
  Discord o título oficial do anime e a capa pela AniAPI (`catalog`), temporada/subpasta quando
  aplicável, número do episódio extraído do arquivo, barra de progresso real (`start`/`end`) no
  player embutido, acompanhamento de processo para MPV/VLC externos e áreas de navegação
  separadas (**Acervo**, **Catálogo**, **Busca** e **Playlists**), com carregamento automático do
  cache do catálogo no startup.

## [0.6.7] — 2026-12-06

### Segurança

- **Dependência `webbrowser >= 1.2.2` com `hardened` (`RUSTSEC-2026-0257` / `GHSA-2ph8-5cr8-hr33`)**:
  atualizada a restrição mínima em `Cargo.toml` de `"1"` para `1.2.2` com a feature `hardened`
  (restringe abertura de navegador apenas a URLs `http://`/`https://`, sem afetar o login no
  Windows, macOS ou Linux).

## [0.6.6] — 2026-12-06

### Adicionado

- **Velocidade de download em tempo real**: cada transferência ativa exibe o progresso em MB e a taxa
  real em `MB/s` e `Mbps`, calculada por janela deslizante sobre bytes efetivamente baixados (sem
  inflar com dados de retomada em disco).
- **Streamar pasta em sequência**: botão `Streamar pasta` na barra inferior da pasta para iniciar a
  reprodução de todos os vídeos/áudios da pasta atual em ordem natural.

### Corrigido

- **Favoritos não persistiam**: a lista de favoritos passa a ser salva atomicamente em
  `favorites.json` no diretório de dados do app e recarregada ao iniciar.
- **Playlists e pastas em MPV/VLC externos**: `external::launch_queue` sobe um proxy multi-item e
  gera playlist temporária `.m3u8` para que MPV (`--playlist-start`) e VLC externos consigam avançar
  e alternar entre episódios de playlists e pastas.

## [0.6.5] — 2026-12-03

### Corrigido

- **Player embutido transparente/piscando em monitores de alta taxa de atualização e múltiplos
  monitores**: `QUAD_FS` passa a forçar `alpha = 1.0` ao blitar o FBO do `libmpv` para a tela,
  `App::clear_color` mantém o backbuffer opaco desde o `glClear` (em vez de `alpha 180/255`), e
  `RepaintSignal` só limpa e chama `mpv_render_context_render` quando há quadro novo do `mpv` (ou
  resize/comando), reutilizando a textura pronta nos repaints de cursor/foco sem martelar o
  `libmpv` a 360 Hz e restaurando o estado OpenGL após o render.

## [0.6.4] — 2026-12-03

### Alterado

- **URLs base em `desktopApp/client.config.json` e migração para `twicestans.moe`**: nuvem
  (`https://nuvem.twicestans.moe`), autenticação Supabase (`https://auth.twicestans.moe`) e
  `siteUrl` (`https://twicestans.moe`, reservado para uso futuro) passam a ser lidos em tempo de
  compilação pelo módulo `config`, substituindo as URLs fixas de `anitsu.moe` que não resolvem
  mais (#9 por @KingTimer12, com validação e limpeza das URLs no carregamento).
- **Pipeline de release (`release.yml`)**: o passo `Notas da release` agora passa
  `--repo "$GITHUB_REPOSITORY"` para o `gh release edit`, evitando erro de repositório ausente no
  job de publicação sem `checkout`.

## [0.6.3] — 2026-12-02

### Corrigido

- **Retomada paralela após trocar `threads` não corrompe mais o arquivo**: `download_parallel`
  grava `<destino>.part.meta` (`path`, `total`, `chunks`); ao retomar com outra contagem de
  threads, reaproveita `.part.0` se `path` e `total` baterem (truncando se encolheu), descarta
  `.part.1+` cujo intervalo mudou e remove sobras `.part.*`. Trocar para download sequencial (ou
  cair em `RangeIgnored`) também aproveita `.part.0` compatível e limpa os parciais paralelos.
- **Downloads simultâneos com o mesmo nome não se sobrescrevem mais**: `unique_dest_with` reserva
  o destino consultando disco, jobs ativos na fila (case-insensitive no Windows) e parciais
  órfãos (`.part`, `.part.0..7`, `.part.meta`, `.part.final`). Duplicatas exatas do mesmo
  `remote` já ativo na fila são ignoradas, e o mesmo controle de colisão cobre download de pasta
  (`queue_plan`) e recarga do `queue.json`.
- **Limpar concluídos (✓) não desloca mais progresso nem conclusão entre jobs**: cada `Job` recebeu
  um `id` monotônico usado por `pump_queue`, `start_job` e pelos botões individuais do painel.
- **Leitor `.cbz` não mistura capítulos homônimos de pastas diferentes**: o arquivo em `leitor/`
  agora leva um prefixo SHA-256 do caminho remoto (`reader_cache_file`), limitado para caber no
  `MAX_PATH` do Windows.
- **Respostas atrasadas do leitor `.cbz` não sobrescrevem outro capítulo**: `Reader` e
  `ReaderMsg` (`Opened`, `Page`, `Failed`) carregam o `id` da sessão do leitor; mensagens antigas
  são descartadas em `poll_reader`, e fechar ou trocar de capítulo cancela o download em curso.
- **Busca local e filtro A–Z reconhecem acentos latinos**: `catalog::normalize` e
  `catalog::initial_letter` dobram acentos/macrons latinos (`Pokémon` → `pokemon`, `Tōkyō` →
  `tokyo`) preservando kanas japoneses (`が` ≠ `か`).
- **Texto dos campos single-line alinhado ao centro vertical**: `TextEdit::singleline` na busca
  ("Buscar pastas…" e texto digitado), renomear playlist e caminhos em Configurações passam a usar
  `Align2::LEFT_CENTER` em vez do `LEFT_TOP` padrão do `egui 0.37`.

## [0.6.2] — 2026-11-30

### Adicionado

- **Volume pelas setas**: ↑/↓ mudam o volume do player — toque muda 5%, segurando 1 s passa a
  mudar 10% a cada 0,25 s. Um balão mostra a porcentagem por 1,6 s acima do ícone/painel.
- **Volume salvo por tipo**: `settings.volume_video` e `settings.volume_audio` (padrão 70) são
  aplicados ao abrir cada arquivo, então o ajuste de um episódio vale para os seguintes.
- **Linux arm64 no pipeline principal**: a matriz do job `linux` passou a ser `x64` + `arm64`
  (`ubuntu-22.04-arm`), então todo release sai com os 18 pacotes. O workflow manual
  `release-linux-arm64` (usado na 0.6.1) foi removido.

### Corrigido

- **O controle de volume não fecha mais no meio do caminho**: fica aberto com o mouse no ícone
  ou no próprio controle (antes só o ícone contava, e o slider sumia ao subir o mouse).
## [0.6.1] — 2026-11-30

### Adicionado

- **Pacotes de Linux arm64**: `.AppImage`, `.deb`, `.rpm` e `.tar.gz`, gerados no runner
  `ubuntu-22.04-arm` do GitHub Actions (build nativo, mesma glibc 2.35 da x64).

### Notas

- O código é o mesmo da 0.6.0: os 14 pacotes daquela release seguem **byte por byte iguais** e o
  número dentro do app continua 0.6.0. Esta release existe para acrescentar os quatro pacotes de
  `arm64`.
- O `BuildArch` do `.spec` do RPM virou `%{?anigui_arch}%{!?anigui_arch:x86_64}`, para o mesmo
  arquivo gerar `aarch64` quando o workflow passa `--define "anigui_arch aarch64"`.

## [0.6.0] — 2026-11-29

### Adicionado

- **Pular abertura e encerramento.** O player lê os capítulos do arquivo (`chapter-list` do mpv) e,
  quando um deles é a abertura ou o encerramento — aceitando os nomes que as fontes usam (`OP 1`,
  `Opening`, `Abertura`, `ED`, `Ending`, `Encerramento`, `Créditos`, kanas etc., de 15 s a 7 min) —,
  mostra a pílula **Pular abertura** / **Pular encerramento** acima da barra, à direita. Ela aparece
  só enquanto o vídeo está dentro do capítulo e some junto com a interface (volta se o mouse voltar,
  enquanto o capítulo durar). Pular o encerramento leva ao fim do arquivo, então a fila já avança.
  Depende de o arquivo ter capítulos.

### Corrigido

- **+10 s / −10 s imprecisos.** O mpv pulava para o keyframe mais próximo, então o salto variava de
  8 a 12 s conforme o GOP do arquivo. Agora usa busca exata: pausado em 1,250 s, o salto de 10 s
  para em 11,250 s. Arrastar a linha do tempo continua respondendo na hora (keyframe) e a posição
  exata é aplicada ao soltar; clicar busca direto no ponto exato.

### Alterado

- **Cores do player na paleta do app** (`DESIGN.md`): o trilho, o volume e o destaque dos menus usam
  o vermelho `#C41E3A` do resto da interface, não mais o laranja do player de referência; trilho de
  fundo `#27272A`, cache `#71717A` e menu `#121215` com borda.
- **Legendas sobem enquanto a barra está visível** e voltam ao normal quando ela some, para não
  ficarem atrás dos controles. Calibrado na tela (`sub-pos` em % da altura, 7 px de folga em janela
  e 11 px em tela cheia).
- **Player com o desenho do player da Crunchyroll.** A barra deixou de ser um painel embaixo do vídeo
  e virou overlay por cima dele, com degradê preto em 116 px: transporte em ícones (`play/pause`,
  próximo, volume, −10 s, +10 s) à esquerda, `fechar`, engrenagem e tela cheia à direita, tempos em
  14 px peso 700 nas pontas e trilho de 4 px (acento da paleta no tocado, cinza claro em cache, cinza
  escuro no resto) com balão de tempo no hover. As medidas são as do player de referência (1889×816)
  e estão num teste.
- **Menu da engrenagem** no formato do player de referência: cartão escuro de 320 px colado acima da
  barra, linhas de 50 px com valor à direita; Áudio, Legendas/CC e Velocidade abrem a lista de opções
  no mesmo cartão. **Episódio anterior** virou uma linha do menu (o player de referência não tem esse
  botão e o recurso não podia sumir). Volume passou a ser um controle vertical no hover do ícone.
- **Tela cheia esconde barra e cursor** depois de 3 s com o mouse parado e traz de volta no primeiro
  movimento — como nos streamings. A janela mantém a barra sempre visível e o card do player no
  mesmo tamanho de antes.

## [0.5.7] — 2026-11-28

### Corrigido

- **Voltar e Avançar funcionam com playlist, catálogo e busca.** O histórico guardava só o caminho da
  pasta, então dentro de uma playlist o **Avançar** consumia um passo do histórico e recarregava uma
  pasta por trás da tela (parecia que nada acontecia, e depois o **Voltar** caía em outro lugar). Com
  o catálogo como tela inicial, o **Voltar** de uma pasta ia para o Acervo em vez do catálogo. Agora
  o histórico guarda a tela (`Spot::{Folder, Playlist, Catalog, Search}`): voltar de uma playlist sai
  dela e avançar volta para dentro, o catálogo entra como tela inicial, e a busca volta com a mesma
  consulta. Tela que deixou de existir (playlist excluída) é pulada.

### Interno

- **Storage do GitHub Actions de volta ao zero.** O repositório é privado e artifact entra no
  **storage compartilhado** cobrado (o plano Free dá 500 MB): cada build de release deixava ~400 MB
  por 90 dias, e dez builds acumulados passaram de 3,6 GB — era isso que tinha zerado a cota. O
  pipeline deixou de usar `upload-artifact`: cada job anexa os próprios pacotes a um **rascunho** da
  release e o job `release` só publica, então o build não consome storage de artifacts. (Cache tem
  cota própria de 10 GB por repositório, então não era o vilão.)

## [0.5.6] — 2026-11-26

### Adicionado

- **Leitor de mangá `.cbz`**: clicar num capítulo `.cbz` do acervo abre o leitor embutido — página
  ajustada à janela, ← / → (ou clique na metade esquerda/direita) viram a página e Esc fecha. Só
  `.cbz`; PDF/EPUB não abrem por enquanto.
- **"Baixar a pasta" leva áudio e mangá**: a árvore enfileirada agora inclui `.mp3`/`.flac`/… e
  `.cbz` além dos vídeos, então baixar uma OST ou um mangá deixou de vir vazio. Legendas e imagens
  soltas continuam de fora.
- **"Baixar selecionados" funciona**: o botão do rodapé enfileira os itens marcados no checkbox (era
  desabilitado).
- **Playlists aceitam áudio**: "Adicionar episódios" e "Adicionar pasta" usam `is_media` (vídeo e
  áudio).
- **Login: "Copiar link" na tela de espera.** Se o navegador não abrir, o link de autorização fica
  visível para copiar e colar — o app segue esperando o callback, então o login conclui igual.

### Corrigido

- **O player não tocava mais nada remoto.** O `libmpv-2.dll` empacotado não traz CA store no Windows,
  então qualquer HTTPS falhava com `SSL peer certificate or SSH remote key was not OK` — não era a
  nuvem. O player embutido agora passa pelo proxy HTTP local que já existia para MPV/VLC externo: o
  mpv fala HTTP em `127.0.0.1` e quem valida o TLS é o reqwest.
- **Episódio terminava em `00:00` preto e a fila não andava.** Com `keep-open=no` o mpv descarrega o
  arquivo no fim e a propriedade `eof-reached` some junto (medido: `None` no instante do fim), então
  o app nunca via o fim. Agora o fim vem do evento `end-file` (motivo EOF) e a playlist anda sozinha,
  inclusive em áudio.
- **Login não abria o navegador e ficava em "Aguardando autorização".** O crate `webbrowser` executa
  a linha de comando da associação do protocolo `http` (não a do URL) e pode devolver sucesso sem
  abrir nada; `cmd /c start` corta o URL no `&`. Agora abre por `rundll32 url.dll,FileProtocolHandler`,
  que entrega o link inteiro.
- **"refresh recusado" prendia o app no erro.** Token recusado pelo servidor agora apaga a sessão
  salva (`vault`), descarta a sessão em memória e volta para o login com o motivo na tela, em vez de
  oferecer só "Tentar de novo" para sempre.
- **Aviso de erro falso no player** (`element 0x… not found`): era log de nível error do demuxer de
  MKV num arquivo que tocava normal, e qualquer linha assim virava toast. O aviso agora só sai quando
  o `end-file` diz que falhou, e mostra a causa (ex.: o motivo do TLS).
- **"libmpv não encontrado" quando o app era aberto de outra pasta.** A procura do libmpv olhava a
  pasta do exe e o **diretório atual**; um exe em `target/release` só achava o `libmpv-2.dll` quando
  o app era iniciado da raiz do repositório. Agora ele procura também até três pastas acima do exe,
  então `target/debug` e `target/release` acham o `desktopApp/libmpv-2.dll` de qualquer lugar. Para
  um exe copiado para fora do projeto, mantenha o `libmpv-2.dll` ao lado dele ou defina
  `ANIGUI_LIBMPV`.
- **O player agora diz por que não abriu.** Erros do mpv (TLS, HTTP, codec) viram aviso no rodapé e
  linha no `stderr` em vez de um player parado em `00:00` sem explicação.
- **`ytdl` desligado no player embutido**: a URL da nuvem é `/api/download?path=…` (sem extensão no
  caminho) e o mpv entregava o link ao yt-dlp, que falhava e enchia o log de erro.
- **A busca agora consulta o acervo.** O campo do cabeçalho usa a API do Anitsu e mostra o nome da
  pasta com o tipo (`anime`, `manga`, `dorama`, `ost`…). Antes quem respondia era a busca local do
  catálogo (nomes do Jikan), que errava a consulta: `attack on titan` não achava nada e `re:zero`
  listava "Radiant". Os que casam com a consulta vêm primeiro e o resto fica em "Outros resultados
  (por aproximação)"; se o servidor falhar ou voltar vazio, o catálogo local cobre a consulta.
- **O X de remover episódio não some mais ao clicar** (o id do botão colidia com o da playlist na
  barra lateral, e o hover era perdido junto).
- **Voltar dentro de uma playlist sai dela** em vez de andar pelas pastas atrás.
- **Clicar no overlay do player não atravessa mais para a interface** (o clique caía no acervo
  escondido atrás).
- **O campo de busca não perde mais o clique para o breadcrumb**: a área de clique do cabeçalho é
  recortada pelo clip, como manda a regra de recorte (§8 da documentação interna).
- **`.cbz` não cai mais no player**: antes o mpv abria o zip como se fosse vídeo.
- **Vazamento de mpv por episódio**: `Player` agora implementa `Drop` e libera o render context e o
  handle do mpv.
- **Fim do episódio com o player fechado não troca de episódio** por trás da interface.
- **Popover de busca**: mostra "Buscando…" enquanto a resposta não chega, em vez de "Nenhum
  resultado" e sem exibir a lista da consulta anterior.

### Interno

- Dependência `zip` (só `deflate`) e `image` com `webp`, para o leitor de mangá.
- `--cbz <caminho na nuvem>` abre o leitor direto; `ANIGUI_SHOT_STATE=search` +
  `ANIGUI_SHOT_QUERY` capturam a tela de busca.
- `auth::login` virou `login_begin` + `login_wait`, para a URL de autorização existir na UI enquanto
  o callback é aguardado (botão "Copiar link").
- Testes de 52 para 58: extensões de mídia/download, separação dos resultados da busca, leitura de
  cbz (ordem natural das páginas e filtro de não-imagem), token recusado pedindo login e sessão
  salva sem `refresh_token`.

### Documentação

- Documentação de desenvolvimento (arquitetura, módulos, fluxos, persistência, CI,
  testes, limitações e convenções).
- `CHANGELOG.md`: histórico de versões que antes só existia nas notas do GitHub.
- `THIRD-PARTY.md`: corrige o build do libmpv em uso (2026-11-22, x64 e ARM64, com SHA-256 de cada
  arquivo) e documenta o libmpv/dependências embutidos nos pacotes de macOS e Linux.
- Capturas do README seguem as da 0.5.5: a aparência não mudou nesta versão (só o cartão de login,
  que ganhou o botão "Copiar link", e ele não aparece nas capturas).

### Interno

- `ANIGUI_SHOT_STATE`/`ANIGUI_SHOT_AT`/`ANIGUI_SHOT_FRAMES`: forçam o estado inicial e o momento da
  captura no modo `--smoke`, para regerar as imagens do README de forma reproduzível.

## [0.5.5] — 2026-11-24

### Corrigido

- **macOS: o player embutido funciona.** As funções OpenGL passaram a ser resolvidas no
  `OpenGL.framework` (o render API do libmpv só precisa de `get_proc_address`, não de
  `CGLContextObj`). Antes o `resolve_gl` devolvia nulo e nada era desenhado.
- **O `.app` do macOS agora é autossuficiente.** O script de bundle fazia só duas passadas atrás das
  dependências e deixava 6 dylibs de fora (`libintl`, `libpng16`, `libglib`, `libgraphite2`,
  `libbrotlidec`, `libmpg123`), então o libmpv só carregava em Mac com Homebrew instalado. O bundle
  passou de 42 para 50 dylibs nas duas arquiteturas.

### Adicionado

- Validação no build do macOS: se faltar uma dylib ou sobrar caminho para fora do `.app`, o job
  falha em vez de sair verde. O script também imprime o `minos` exigido pelas dylibs.
- Aviso acionável quando o player embutido não carrega ("macOS 15+ tem player embutido: use MPV ou
  VLC externo").

### Alterado

- Documentado que o player embutido dos pacotes macOS exige **macOS 15+** (README e notas da
  release); do 11 ao 14 o app abre normalmente com player externo.
- Busca de dylibs `@rpath` também em `opt/<formula>/lib` do Homebrew, e validação cobre o executável
  além das dylibs.

Contribuição de [@KingTimer12](https://github.com/KingTimer12) (PR [#1](https://github.com/SouBryan/anigui-rust/pull/1)).

## [0.5.4] — 2026-11-23

### Adicionado

- Clique simples no episódio abre o player; **duplo clique** baixa.
- Duplo clique numa pasta baixa a pasta inteira (subpastas preservadas, ordem natural dos episódios),
  pedindo confirmação.
- Menu de botão direito no episódio ("Baixar episódio", "Reproduzir no player") e na pasta ("Baixar a
  pasta", "Baixar somente pastas", "Abrir pasta").
- A fila baixa de cima para baixo; o ✓ no cabeçalho limpa os concluídos; o player passa sozinho para o
  próximo episódio.
- Excluir playlist pelo **X** que aparece no hover (com confirmação).

### Corrigido

- Clique na barra A–Z do catálogo não era capturado pelos cards sobrepostos.
- Windows: o app não abre mais uma janela de terminal junto.

## [0.5.3] — 2026-11-22

### Adicionado

- Instaladores Windows (Inno Setup e MSI/WiX) e build oficial de Windows ARM64.

### Corrigido

- Correções do pipeline de release: WiX e runners do macOS, `libxkbcommon-x11` no smoke e no `.deb`.

## [0.5.2] — 2026-11-21

### Segurança

- Nome de arquivo do download passa por sanitização: sem `..`/caminho absoluto e sem caracteres
  proibidos no Windows.

## [0.5.1] — 2026-11-21

### Adicionado

- Playlists: renomear pelo lápis e escolher capa (anime da playlist ou PNG/JPG do computador).

### Corrigido

- Capas não esticam mais fora de proporção.

## [0.5.0] — 2026-11-21

### Adicionado

- Playlists: vários animes numa mesma fila, "Adicionar pasta" e "Adicionar episódios", tocar em ordem
  ou aleatória, anterior/próximo no player.
- README novo com tutorial de build e capturas; documentação interna passou a ficar fora do
  repositório.

## [0.4.0] — 2026-11-19

### Adicionado

- Ícone nativo do app, player com tela cheia e controles completos, cabeçalho limpo e rolagem.

## [0.3.0] — 2026-11-19

### Adicionado

- Tema claro/escuro, menu de perfil, catálogo local (capas, ano, episódios, nota), players externos
  (MPV/VLC) com proxy local, pausa real dos downloads.
- Documentação do player embutido.

### Corrigido

- Timeout de streaming para downloads e proxy durarem arquivos grandes.

## [0.2.0-alpha.1] — 2026-11-19

### Adicionado

- Player embutido com libmpv, tela de configurações e downloads paralelos por faixa.

## [0.1.0-alpha.1] — 2026-11-19

### Adicionado

- Primeira versão: login pelo Discord (OAuth PKCE), navegação do acervo e downloads com retomada.
