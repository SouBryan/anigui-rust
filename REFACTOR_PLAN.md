# Refactor plan: `desktopApp/src`

Status: **done** (results in section 10). Organized by feature, as agreed after the first version (which used four global layers). Work happens on branch `refactor/modulos`.

Line numbers refer to commit `305234a`.

## 0. Baseline

| Check | Result |
|---|---|
| `cargo build --locked` | OK, 0 compiler warnings |
| `cargo test --locked` | **267 passed, 0 failed, 0 ignored** on Linux. 7 runs (6 parallel, 1 serial), all identical |
| `cargo clippy --locked --all-targets` | Exit 0, **66 unique warnings**: 58 in the app, 8 more in test code |
| `cargo fmt --check` | Fails: 1,002 differences across 32 files. There is no `rustfmt.toml` |

- Toolchain: rustc/cargo 1.101.0. There was none on this machine, so I installed one in a temporary folder.
- The source has 268 `#[test]` functions. `openfilenamew_matches_win32_layout` only compiles on Windows.
- Tests ran with an isolated `HOME`, `XDG_DATA_HOME` and `TMPDIR`, and without D-Bus or a display.
- 36 of the 66 clippy warnings are "this `if` can be collapsed". `main.rs` has the most (22), then `player_ui.rs` (12).
- Windows and macOS were not built here. CI covers them, so `cfg` code for those systems is only checked after a push.

**Size:** the brief says "about a dozen files". There are **34 files and 22,986 lines** (18,248 production, 4,738 tests). `main.rs` alone has 4,577 production and 1,644 test lines. 50 functions are longer than 60 lines, and 9 are longer than 100.

## 1. What each file does today

"Mixed" lists responsibilities that don't belong together.

| File | Does | Mixed |
|---|---|---|
| `main.rs` | `App`, `Msg`, startup, frame loop | Nearly everything: session, navigation, download workers, playback queue, manga reader, remote ZIP access, cache pruning, presence, notices, layout, widgets, image decoding, native file dialogs, 8 diagnostic commands, CLI parsing, screenshot harness |
| `anitsu.rs` | Cloud API client | Wire types, HTTP, retries, sequential and parallel resumable downloads |
| `auth.rs` | Discord/Supabase login | OAuth, cookies, opening URLs in the OS, and UI state (`SessionState` holds a texture) |
| `vault.rs` | Encrypted session file | Also owns `data_dir()`, used by every other store |
| `config.rs` | Embedded client config | – |
| `cache.rs` | Versioned JSON cache | – |
| `settings.rs` | Preferences | Schema, validation, disk I/O, modal state, theme transition |
| `progress.rs` | Reading progress file | – (its tests are in `main.rs`) |
| `history.rs` | Back/forward history | – (its tests are in `main.rs`) |
| `media.rs` | File names, extensions, sorting, formatting | Pure rules plus reader-cache paths. Tests mostly in `main.rs` |
| `downloads.rs` | Download queue | Queue rules, persistence, concurrency gate, **favorites**, **cover LRU cache** |
| `catalog.rs` | Anime catalog | `Entry`, search rules, HTTP, disk cache, threads, UI state |
| `manga.rs` | Manga catalog | HTTP and cache plus pure lookup rules |
| `chapter.rs` | ZIP/RAR/image pages | Listing, extraction and decoding (cohesive) |
| `external.rs` | MPV/VLC | Process launch, playlist building, and a local HTTP proxy |
| `player.rs` | Embedded mpv | FFI, library loading, OpenGL rendering, control API, UI state |
| `presence.rs` | Discord presence | Title/episode parsing, card building, IPC thread |
| `playlist.rs` | Playlists | Model, persistence, UI state with textures |
| `reader.rs` | Reader state | State only; the types it uses are in `main.rs` |
| `*_ui.rs`, `explorer`, `header`, `sidebar`, `modals`, `transfer` | Screens | Mostly a good pattern already: `draw` returns an action, `apply` changes state. `explorer` and `header` also define state or menus |
| `ui_kit`, `icons`, `theme`, `theme_transition`, `gallery` | Drawing helpers | – |

## 2. Dependencies and global state

**The crate is effectively one module.** Twelve files (`catalog_ui`, `connect_ui`, `explorer`, `header`, `modals`, `player_ui`, `playlist_ui`, `reader`, `reader_ui`, `sidebar`, `transfer`, `ui_kit`) start with `use super::*`. `main.rs` re-exports six modules by glob, plus two only for tests. Any file can therefore use anything without declaring it.

Circular dependencies:

- `main` ↔ all twelve files above
- `main` ↔ `auth` (`Msg`, `refresh_shared`)
- `main` ↔ `catalog` (`Msg`, `decode_cover`)
- `main` ↔ `settings` (`Modal`, `downloads_dir`)
- `main` ↔ `playlist` (`decode_tex`)
- `catalog` ↔ `manga` (`Entry`)
- `player` ↔ `player_ui` (`VolumeKeys`)
- `media` → `player` (`Chapter`): not circular, but a pure module depends on FFI

Global state:

| Item | Proposal |
|---|---|
| `downloads::NEXT_JOB_ID` | Remove; the queue owns the counter |
| `theme::MODE` | Keep. Every color function reads it, so passing it explicitly would touch every draw call |
| `vault::SAVE_LOCK`, lock in `refresh_once` | Keep. They protect process-wide resources: the session file and the single-use refresh token |
| `config::CONFIG`, mpv `API`, GL loaders, AniList icon | Keep. Write-once caches |

## 3. Main problems, by impact

1. **`App` does everything** (`main.rs:143-2640`): about 35 fields and 90 methods covering UI, I/O and business rules.
2. **No module boundaries**: the glob imports and cycles above.
3. **One message type for everything**: `Msg` mixes session, search, catalog, manga and folder scans. Handlers contain arms that never run (`App::apply`, `poll_session`).
4. **I/O workers written inside UI methods**: `start_job`, `reader_open_inner`, `open_reader`, `go_internal`, `ensure_cover`. They can't be tested without an `App`.
5. **Errors as strings**: cancellation is the text `"__cancelled__"` (`start_job`, `finish_job`), and an expired session is found with `contains("HTTP 401")` (`apply_failed`).
6. **Misplaced responsibilities**: `data_dir` in `vault`, favorites and covers in `downloads`, UI state in `auth`, `catalog`, `playlist`, `player` and `settings`.
7. **Duplication**:
   - `poll_catalog` / `poll_mangas`, and `App::apply` / `CatalogState::apply_*`
   - `catalog_content` / `mangas_content`
   - Two full `Reader { .. }` literals and three `Job { .. }` literals
   - Parallel download with fallback in `start_job` and `dl_cmd`
   - Three `now()` functions
   - Session loading repeated in four diagnostic commands
   - Popup panel frame and click-outside code in five menus
8. **Oversized functions**: `profile_menu_draw` (155), `icons::draw` (141), `reader_draw` (129), `icons::path` (129), `cover_picker_draw` (128), `Player::render` (125), `header_modes` (108), `player_transport` (103), `connect_draw` (102). `icons::draw` is a flat table of icons and should stay as it is.
9. **Panics on realistic failures**: `lock().unwrap()` at `main.rs:342, 386, 803, 1385` and `downloads.rs:233, 242`, and `CString::new(..).unwrap()` in `Player::new` and `Player::command`.
10. **Tests away from their code**: `main.rs` holds tests for `media`, `history`, `progress`, `downloads`, `reader_ui` and `player_ui`.
11. **Hidden or unused code**: a file-wide `#![allow(dead_code)]` in `anitsu.rs`, two test-only functions in `auth.rs`, ignored parameters (`gradient_rect` radius, `CheckSpec.checked`) and an unused variable in `extract_episode`.

## 4. Proposed structure

One crate, **grouped by feature**. Inside each feature, the file separates the concern: rules, I/O, state or UI.

**Dependency rules**

1. Rule files (`queue`, `modes`, `entry`, `model`, `files`, ...) use no egui, network or disk.
2. Only `ui`, `state` and `app` files use egui. Exception: `player/mpv`, whose job is to draw in egui's OpenGL context.
3. A feature may use the shared modules (`cloud`, `platform`, `ui`, `config`) and another feature's rules or data, never its UI.
4. Only `app` connects whole features. `impl App` blocks live in the feature they serve.
5. No traits for services: each has one implementation, and tests already replace the network with a local server.

```text
desktopApp/
├── src/
│   ├── main.rs          windows_subsystem attribute + call to run()
│   ├── lib.rs           module list; run() is the only public item
│   ├── config.rs        embedded client config
│   ├── cli.rs           arguments and dispatch; cli/diagnostics.rs has the commands
│   ├── app.rs           App and its construction
│   ├── app/             frame loop, messages, navigation, canvas, notices, screenshot
│   ├── cloud/           Anitsu client: types, client, download
│   ├── session/         auth, vault, profile, refresh, state, login card
│   ├── library/         file rules, history, favorites, explorer, header, sidebar
│   ├── catalog/         entry and search, anime/manga APIs, covers, state, screens
│   ├── downloads/       queue rules, gate, worker, folder scan, store, state, panel
│   ├── player/          mpv, external players, proxy, chapters, playback, controls
│   ├── playlist/        model, store, state, screen and pickers
│   ├── reader/          modes, archives, remote ZIP, cache, progress, state, screen
│   ├── presence/        title/episode parsing, Discord card and connection
│   ├── settings/        model and file, state, modals
│   ├── platform/        folders, clock, JSON cache, open URL, image picker
│   └── ui/              theme, icons, widgets, images, text formatting
└── tests/
    └── cli.rs           runs the real binary in an isolated folder
```

Each `foo.rs` with tests gets a `foo/tests.rs`. Screens keep the `draw → action → apply` pattern.

**What goes in `tests/`:** the only public function is `run()`, and nothing should become public just for tests, so `tests/` holds command-line tests.

**What must not change:** binary name `anigui-desktop`, every CLI flag and `ANIGUI_*` variable, file names and formats in the data folder, keyring entry, egui widget ids, and all visible text.

## 5. Where existing code goes

| Today | New location |
|---|---|
| `main.rs`: `main`, `arg_value`, diagnostic commands | `lib.rs`, `cli.rs`, `cli/diagnostics.rs` |
| `main.rs`: `App`, frame loop, `Msg`, `apply*`, `go*`, `canvas`, notices | `app.rs`, `app/*` |
| `main.rs`: session loading and refresh, profile fields, login | `session/*` |
| `main.rs`: `start_job`, `scan_folder`, `queue_plan` | `downloads/*` |
| `main.rs`: playback, queue, external player | `player/*` |
| `main.rs`: reader types, `RemoteZip`, cache pruning, `reader_*` | `reader/*` |
| `main.rs`: explorer content and footer, table columns | `library/*` |
| `main.rs`: catalog and manga screens, `split_hits`, `filter_mangas`, links | `catalog/*` |
| `main.rs`: `update_presence` | `presence/*` |
| `main.rs`: `decode_*`, `draw_cover`, pills, buttons | `ui/*` |
| `main.rs`: `pick_image`, `downloads_dir`; `auth::open_url`; `vault::data_dir` | `platform/*` |
| `anitsu.rs` | `cloud/*` |
| `auth.rs`, `vault.rs`, `connect_ui.rs` | `session/*` |
| `media.rs`, `history.rs`, `explorer.rs`, `header.rs`, `sidebar.rs`, favorites from `downloads.rs` | `library/*` |
| `catalog.rs`, `manga.rs`, `catalog_ui.rs` | `catalog/*` |
| `downloads.rs`, `transfer.rs` | `downloads/*`; `CoverCache` goes to `catalog/` |
| `player.rs`, `external.rs`, `player_ui.rs` | `player/*` |
| `playlist.rs`, `playlist_ui.rs` | `playlist/*` |
| `chapter.rs`, `progress.rs`, `reader.rs`, `reader_ui.rs` | `reader/*` |
| `presence.rs` | `presence/*` |
| `settings.rs`, `modals.rs` | `settings/*` |
| `cache.rs` | `platform/` |
| `theme*.rs`, `gallery.rs`, `icons.rs`, `ui_kit.rs` | `ui/*` |

The 77 tests in `main.rs` move next to the code they cover. Tests that need a whole `App` go to `app/tests.rs`.

## 6. Important behavior without tests

**Will get tests before the code is restructured:**

- Back/forward/up navigation through `App`, including skipping deleted playlists
- What logout clears
- Playback queue: next, previous, end of file, shuffle
- `start_job`: fallback from parallel to sequential, cancellation, and error text
- `scan_folder` over a local server: order, filtering and nested paths
- `finish_job` and which jobs are written to `queue.json`
- Opening a chapter from a ZIP or RAR container
- Settings, queue, progress, favorites and playlist JSON: field names and defaults, so stored files stay compatible
- `Presence::update`: which changes are sent and which are ignored
- CLI: exit code and message without a session

**Can't be covered automatically here:** mpv/OpenGL rendering, the OS keyring, real login, live Discord, native file dialogs, and the exact look of each screen. Screens are compared by screenshot (section 9).

## 7. Bugs and doubts found

None of these were fixed during the refactor, except 13. File and line references are to the old layout. "Confirmed" means I ran a small reproduction outside the project; "by reading" means I followed the code but did not reproduce it.

| # | Problem | Evidence |
|---|---|---|
| 1 | **Enter never opens the search page.** `header.rs:448` checks `has_focus()`, but egui removes focus on the same frame Enter is pressed. The app tells the user to press Enter (`header.rs:594`). `lost_focus()` is the documented check. | Confirmed with egui 0.37 |
| 2 | **Episodes 20 and 200–209 get no number on the Discord card**, for names like `Anime - 20.mkv`. The filter meant for years also rejects anything starting with "20" (`presence.rs:331`). `S01E20` works. | Confirmed |
| 3 | **A cancelled download can come back after a restart.** Cancelling a running job doesn't save the queue after it stops, and the periodic save only runs while something is active (`main.rs:3849`, `transfer.rs:130`). | By reading |
| 4 | **"Buscando…" can get stuck.** Opening a folder during a search replaces the shared `self.rx`, so the search result is lost and `search_loading` stays on until the text changes. | By reading |
| 5 | **Opening the search page while a folder loads can lose that folder's result**, for the same reason. Bug 1 currently hides this, so fixing 1 exposes it. | By reading |
| 6 | **Logging out doesn't stop work in progress.** A load or token refresh that finishes afterwards can restore the session or save it again. | By reading |
| 7 | **Any keyring read error replaces the encryption key** (`vault.rs:78`). If the keyring fails to read but accepts the write, the saved session becomes unreadable and the user must log in again. | By reading |
| 8 | **Wrong playlist cover or series name for similar titles.** `starts_with(folder)` has no trailing slash, so `Naruto` matches `Naruto Shippuden` (`playlist_ui.rs:138, 328, 419`). `presence.rs` already avoids this. | By reading |
| 9 | **Webtoon mode loads the first page twice.** It is cached and then the cache is cleared in the same handler (`apply_reader_msg`, `Opened`). | By reading |
| 10 | **Closing the reader doesn't cancel a RAR container download**, because its cancel flag is local and never set (`reader_open_inner`). | By reading |
| 11 | **An HTTP error page can be saved as a cover**, because the status isn't checked (`catalog.rs:262`). That cover stays broken until the file is deleted. | By reading |
| 12 | **Cancelling settings right after picking a theme can leave the new theme on screen**, within about 0.15 s: `finish()` applies the pending theme after the cancel. | By reading |
| 13 | **`parses_content_range` never ran**: it had no `#[test]` (`anitsu.rs:810`). **Fixed in this refactor.** | By reading |
| 14 | **`parses_range_header` can't fail**: it asserts in a thread nobody checks (`external.rs`). | By reading |

Smaller notes: `settings.json`, `queue.json` and the catalog cache are not written atomically, unlike playlists and progress. The folder prompt says "Só os vídeos", but audio and manga are downloaded too.

## 8. Migration steps

One commit per step; "several" means one commit per item. Every commit must build, pass the tests, add no clippy warnings and keep every baseline test name.

**Safety net**
1. Apply `cargo fmt` alone, so later diffs show only real changes.
2. Move inline tests to `foo/tests.rs`, unchanged.
3. Add tests for the behavior in section 6, and `tests/cli.rs`.

**Boundaries**
4. Create `lib.rs` with `run()` and reduce `main.rs` to the launch call.
5. Replace `use super::*` and the glob re-exports with explicit imports.

**Moves only**
6. Move the shared modules, then each feature, out of the flat folder and `main.rs` (several).

**Improvements**
7. Typed errors instead of `"__cancelled__"` and `contains("HTTP 401")`, with the same messages.
8. Remove the duplication from section 3 (several).
9. Replace `lock().unwrap()` and the `CString` unwraps; give the job counter to the queue.
10. Break up oversized functions (several).
11. Remove `#[allow(dead_code)]` and code confirmed unused.
12. Tighten visibility, add docs, clear clippy, update the paths in `THIRD-PARTY.md`.

**Visible effect of step 9:** if a background thread crashes while holding a lock, the app currently crashes too; afterwards it keeps running. A media path containing a NUL character shows an error instead of crashing.

## 9. Decisions

1. Organized by feature, without traits for single implementations.
2. rustfmt's default style.
3. Screens are compared with `--demo` screenshots before and after.
4. The bugs wait for separate work, except the missing `#[test]` (13), which only affects tests.
5. Commit messages and code comments stay in Portuguese.

## 10. Results

| Check | Before | After |
|---|---|---|
| Build | 0 warnings | 0 warnings |
| Tests | 267 passed | 286 unit + 2 command-line, all passed; every original test name is still there |
| Clippy (all targets) | 66 warnings | 0 |
| `cargo fmt --check` | fails in 32 files | passes |
| Windows and macOS | not checked | `cargo check --all-targets` passes; not linked or run |
| Largest production file | `main.rs`, 4,577 lines | `settings/form.rs`, 697 lines |

14 `--demo` screenshots match the original binary. The dark TWICE list and playlist differ by up to 3/255 in color, and they already did between two runs of the original.

**Deviations**

- The global job counter (`NEXT_JOB_ID`) stays. An id must not be reused while an old thread still holds it, and moving the counter would mean changing the shared queue type without fixing a problem.
- 19 functions still have 100 lines or more, up to 161. They are linear drawing code (two are icon tables), and rustfmt's default style makes them longer.
- `start_job` has no test of its own. The part with logic, falling back when the server ignores `Range`, moved to `Client::download_ranges` and is tested.
- Two `#[allow]` remain, each explained in the code: theme colors named like constants, and two fields that serde needs to tell API error formats apart.

**What the user can notice**

- A crash in a background thread that holds a lock no longer takes the window down.
- A media address containing a NUL character shows "endereço do vídeo inválido" instead of crashing.
- `--net-check` prints an error instead of panicking if the HTTP client can't be created.

**Not exercised:** real login, playback, manga reading, downloads against the real server, and Discord.
