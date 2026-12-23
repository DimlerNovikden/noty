# NotY 0.1.0 — статус реализации матрицы функций

Легенда: ✅ реализовано и покрыто тестами/e2e · 🟡 частично (указано ограничение) · ❌ не входит в 0.1.0 (задел/следующая итерация).
Матрица и приоритеты: `docs/recon/feature-matrix.md`, `docs/recon/features.csv`.

## M1/M3 — редактор, vault, ссылки, знания

| ID | Функция | Статус | Где / ограничение |
| --- | --- | --- | --- |
| F01 | Markdown — источник истины | ✅ | `crates/noty-core/src/vault.rs`, `markdown.rs`; e2e проверяет файлы на диске |
| F02 | Атомарная запись | ✅ | `Vault::write_atomic` (tmp + sync_all + rename), тесты |
| F03 | File watcher | ✅ | `notify` в `src-tauri`, debounce, событие `vault-changed` → `vault_sync` (полная переиндексация); e2e «внешняя заметка» |
| F04 | Vault: дерево, создание/переименование/удаление | ✅ | `vault.rs`, сайдбар, кнопки «Переименовать»/«Удалить»; path traversal/symlink тесты |
| F05 | YAML frontmatter и свойства | ✅ | парсинг/обновление в `markdown.rs`; свойства отображаются в панели; строки БД редактируются через frontmatter |
| F06 | Блочный редактор (базовые блоки) | ✅ | `src/editor.ts`, `src/blocks.ts`: p, h1–h3, списки, чеклисты, цитата, код, разделитель, таблица; e2e |
| F07 | Вложенные блоки, toggle, drag, slash | 🟡 | toggle (details), slash-меню `/`, перемещение кнопками ↑/↓; drag-and-drop блоков и произвольная вложенность не сделаны |
| F08 | Callout, код, embed | ✅ | callout `> [!TYPE]`, fenced code, embeds парсятся; подсветка синтаксиса не подключена |
| F09 | Wikilinks, алиасы, якоря, embed | ✅ | `markdown.rs` + property-тесты; разрешение целей в `index.rs` |
| F10 | Backlinks, unlinked mentions, исходящие | ✅ | `Index::backlinks`, панель контекста; e2e |
| F11 | Теги и панель | ✅ | парсер (исключает код), чипы в контексте; панель всех тегов — API `tags` есть, UI-панель не выведена |
| F12 | Graph View (глобальный/локальный) | ✅ | `index.rs::graph`, `src/graph.ts` (force layout, canvas, клик → заметка); e2e |
| F13 | Вкладки/split/workspaces | ❌ | следующая итерация |
| F14 | Восстановление файлов/снапшоты | ❌ | следующая итерация |
| F15 | Canvas `.canvas` | ❌ | Could |
| F16 | Math/Mermaid | ❌ | Should |
| F17 | Режимы чтения/исходника, Outline | ❌ | Should |
| F18 | Вложения: превью PDF/аудио | 🟡 | вложения импортируются и хранятся; встроенный просмотр — нет |
| F33 | Ежедневные заметки | ✅ | `Vault::daily_note`, `Daily/YYYY-MM-DD.md`, шаблон, кнопка/`Ctrl+Shift+D`; e2e |
| F34 | Шаблоны заметок | ✅ | `Templates/*.md`, `{{title}}/{{date}}/{{time}}`, создание из шаблона; e2e |
| F35 | Галерея встроенных шаблонов | ❌ | есть 4 базовых шаблона (Note/Meeting/Project/Daily), галереи нет |
| F36 | Quick switcher | ✅ | `Ctrl+O` — быстрый переход (палитра, поиск по заметкам) |
| F37 | Command palette и хоткеи | ✅ | `Ctrl+K/P`, команды, `Ctrl+N/S/D/G/O`; переназначение хоткеев — нет |
| F38 | Закладки | ❌ | Could |

## M2 — базы данных

| ID | Функция | Статус | Где / ограничение |
| --- | --- | --- | --- |
| F19 | База поверх заметок | ✅ | схема `.noty/databases/<id>.json`; строка — `.md` с `noty_db`; тесты + e2e |
| F20 | Table | ✅ | inline-редактирование, формула, добавление/удаление строк и свойств; e2e |
| F21 | Board/Kanban | ✅ | колонки по статусу/выбору, drag&drop + select (клавиатурная альтернатива); e2e |
| F22 | Calendar | ✅ | месячная сетка, чипы, добавление по «+»; e2e |
| F23 | List | ✅ | e2e |
| F24 | Gallery | ✅ | карточки с цветной обложкой; e2e |
| F25 | Timeline | ✅ | полосы по датам; e2e |
| F26 | Типизированные свойства | ✅ | text, number, select, multi_select, status, date, checkbox, url, email, tags, relation, rollup, formula; `created_time/person` — нет |
| F27 | Relations (1- и 2-сторонние) | 🟡 | движок и двустороннее обновление покрыты тестами; в UI таблицы связь отображается read-only, редактирование значения — через API/JSON |
| F28 | Rollups | ✅ | `aggregate_rows`: count_all/count_values/sum/average/min/max/range/median/show_unique/show_original/percent_empty/checked/unchecked; тесты |
| F29 | Формулы | ✅ | `formula.rs`: свой лексер/парсер/интерпретатор, 9 тестов; вычисление в `db_get` |
| F30 | Фильтры/сортировки/группировки | 🟡 | группировка (board), сортировка по умолчанию; UI сортировок/фильтров и сохранённых конфигов нет |
| F31 | Inline-редактирование, редактор схемы | 🟡 | inline-редактирование и добавление свойств (включая формулу/rollup/relation); удаление/переименование свойств — нет |
| F32 | Экспорт базы в CSV | ❌ | Should |

## M4/M5 — поиск, импорт/экспорт

| ID | Функция | Статус | Где / ограничение |
| --- | --- | --- | --- |
| F39 | FTS5 + инкрементальное обновление | ✅ | `index.rs`; e2e обновляет заметку и ищет |
| F40 | Язык запросов | ✅ | `AND/OR/NOT`, `"фраза"`, `слово*`, `path:`, `tag:`, `title:`; e2e `tag:работа` |
| F41 | UI поиска | ✅ | палитра с сниппетами/`<mark>`, пустым состоянием; e2e |
| F42 | Импорт Obsidian vault | ✅ | `import.rs`, UI-диалог; тест + e2e-подобное покрытие в unit |
| F43 | Импорт Notion ZIP (MD/HTML/CSV) | ✅ | zip-slip защита, HTML→MD, CSV→база, вложения; тест |
| F44 | Экспорт vault в ZIP/HTML | ❌ | Should |
| F45 | Импорт HTML-шаблонов | ❌ | Should |

## M6/M7 — AI, плагины, платформы

| ID | Функция | Статус | Где / ограничение |
| --- | --- | --- | --- |
| F46 | WASM-плагины | ❌ | ADR-004; в 0.1.0 не поставлено |
| F47 | Plugin API + пример плагина | ❌ |同上 |
| F48 | AI-панель (Q&A/сводка/черновик) | ✅ | `ai.rs` + `src/main.ts`; consent-диалог, источники, e2e проверяет согласие/disabled без ключа |
| F49 | Настройки AI, keychain, Ollama | 🟡 | desktop: keyring (Windows Credential Manager), OpenAI-совместимый API и Ollama; Android: только env `NOTY_AI_API_KEY` |
| F50 | Эмбеддинги/семантический поиск | ❌ | Could |
| F51 | Синхронизация (CRDT/E2EE) | ❌ | Could |
| F52 | Realtime-коллаборация | ❌ | Out |
| F53 | Шифрование at rest | ❌ | Could |
| F54 | Android-сборка | ✅ | APK собран (30 МБ, debug-подпись) и **проверен на реальном устройстве realme RMX3085 (Android 13, arm64)**: установка, запуск, демо-хранилище, редактор, создание заметки, поиск, граф, 6 представлений базы, офлайн-режим (авиарежим: бейдж + локальная работа), ландшафт, kill/restart-персистентность — **10/10 шагов Android e2e** (`tests/e2e/android.mjs`, WebView CDP). Детали: safe-area topbar; `ACCESS_NETWORK_STATE` + JNI `ConnectivityManager`/`Settings.Global.AIRPLANE_MODE_ON` для индикатора офлайна (`network_online`), т.к. `navigator.onLine` в Android WebView остаётся `true` в авиарежиме. Сборка из ASCII-копии `C:\noty-build`; в релизе v0.1.2 — финальный APK |
| F55 | Desktop Windows/Linux | 🟡 | Windows: release-сборка (NSIS 2.66 МБ, MSI 3.5 МБ, exe 6.8 МБ), e2e 19/19; Linux: сборка в CI; macOS — нет |
| F56 | Мобильный UI: bottom nav, quick capture | ✅ | bottom nav, drawer, адаптив; e2e на 390×844; отдельной шторки Quick capture нет (новая заметка через `+`) |
| F57 | Офлайн-режим и индикатор | ✅ | всё локально; бейдж «Офлайн» при `navigator.onLine=false` |
| F58 | Android back/поворот/kill recovery | ❌ | системная кнопка «Назад» не обрабатывается; поворот — адаптивным CSS; сохранение при kill — автосейв 700 мс (может потерять последние <1 с) |
| F59 | Камера/файлы как вложения | ❌ | Should |
| F60 | Автообновление | ❌ | Should |

## Сквозные требования

| ID | Функция | Статус | Где / ограничение |
| --- | --- | --- | --- |
| F61 | Capabilities/CSP/path traversal | ✅ | `src-tauri/capabilities/default.json`, CSP в `tauri.conf.json`, валидация путей + zip-slip тесты |
| F62 | Нет телеметрии, сеть по согласию | ✅ | сеть только `ai_generate`; consent-диалог; e2e |
| F63 | audit/deny/SBOM/подписи | 🟡 | `deny.toml`, `cargo-deny` в CI — **success**; обновлены `rusqlite 0.44` (SQLite ≥3.54, закрыт CVE-2026-119375) и `zip 9.10.1` (закрыты RUSTSEC-2026-0367/0368/0369/0429/0545/0548); `chrono` RUSTSEC-2026-0543 (unmaintained) — явный ignore с обоснованием; SBOM `docs/sbom.cdx.json` (CycloneDX 1.5, 468 компонентов); `SHA256SUMS.txt` в релизе; криптоподпись установщика не настроена |
| F64 | Дизайн-система, WCAG 2.2 AA | ✅ | `tokens.json` + `check_contrast.py` (все пары), темы, фокус, `aria`; скриншоты |
| F65 | Локализация ru/en | ❌ | интерфейс на русском |
| F66 | CI | ✅ | `.github/workflows/ci.yml`: Core (fmt/clippy/tests/контраст), cargo-deny, Desktop (Windows/Linux), E2E (Windows WebView2 CDP, e2e-config с `additionalBrowserArgs`), Android debug APK — **все 6 job'ов success** на run [51309804214](https://github.com/DimlerNovikden/noty/actions/runs/51309804214) |

## Публикация v0.1.3 (актуальный релиз)

- Релиз: https://github.com/DimlerNovikden/noty/releases/tag/v0.1.3 — Windows-бинарники пересобраны с актуальными зависимостями (`rusqlite 0.44`, `zip 9.10.1`, закрыты advisories), обновлён SBOM и `SHA256SUMS.txt`; Android APK — без изменений с v0.1.2 (digest `04efe4c5…`).
- Проверка установщика (Windows 10 Pro 19045): тихая установка NSIS (`/S`) → `%LOCALAPPDATA%\NotY\noty.exe`, запись в «Установка и удаление программ» (NotY 0.1.0); **установленный exe прошёл 19/19 desktop e2e**; удаление через `uninstall.exe /S` чистое (папка и запись реестра удалены).
- CI run 51309804214 (main, dfb30bd): Core, cargo-deny, Desktop (Windows + Ubuntu), E2E (Windows WebView2 CDP), Android APK — все 6 job'ов success (https://github.com/DimlerNovikden/noty/actions/runs/51309804214).
- E2E на раннере: env `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS` игнорировался, поэтому e2e-сборка передаёт `--remote-debugging-port=9223` через `src-tauri/tauri.e2e.conf.json` (`additionalBrowserArgs`).

## Публикация v0.1.2

- Релиз: https://github.com/DimlerNovikden/noty/releases/tag/v0.1.2 — Android: нативный детектор офлайна (`network_online` через JNI + `ACCESS_NETWORK_STATE`), проверено 10/10 шагов Android e2e на realme RMX3085, включая авиарежим; обновлённый APK и `SHA256SUMS.txt`. Windows-бинарники без изменений (от v0.1.0).
- Android e2e: `adb forward tcp:9225 localabstract:webview_devtools_remote_$(adb shell pidof app.noty.desktop)` → `node tests/e2e/android.mjs`.

## Публикация v0.1.1

- Релиз: https://github.com/DimlerNovikden/noty/releases/tag/v0.1.1 — Android-фиксы (safe-area topbar, мобильный offline-бейдж, сид демо-хранилища, landscape/клавиатура в e2e), обновлённый APK (`SHA256 60ae6f7d…`) и `SHA256SUMS.txt`; 6 ассетов, latest.
- Android e2e: `tests/e2e/android.mjs` (adb forward WebView DevTools → Playwright CDP), 9/10 шагов на realme RMX3085; offline-шаг перепроверить при повторном подключении устройства (команда: `adb shell cmd connectivity airplane-mode enable/disable`, ожидается видимый бейдж `#status-offline`).
- Сборка APK: `tools/repack_android.py` (strip debug-символов + zipalign + подпись debug-ключом, 179 МБ → 30 МБ).

## Публикация v0.1.0

- Репозиторий: https://github.com/DimlerNovikden/noty (public, создан через веб-интерфейс GitHub в подключённом браузере; PAT не имел scope `workflow`, поэтому `.github/workflows/ci.yml` добавлен через веб-интерфейс).
- Релиз: https://github.com/DimlerNovikden/noty/releases/tag/v0.1.0 — 6 ассетов (NSIS, MSI, portable exe, Android debug APK, SBOM, SHA256SUMS), все в состоянии `uploaded`.
- CI: workflow `CI` запущен на push; статус на момент отчёта — `in_progress` (см. https://github.com/DimlerNovikden/noty/actions).

## Итог 0.1.0

- **Реализовано полностью или с покрытием тестами:** 36 функций (включая все пункты Definition of Done: блочный редактор, Markdown-vault, backlinks/граф, БД с 6 представлениями, FTS5, импорт Obsidian/Notion, шаблоны, дневные заметки, AI по согласию, отсутствие телеметрии, e2e, CI, SBOM/checksums).
- **Частично:** 9 (F07, F18, F27, F30, F31, F49, F54, F55, F63, F56-нюанс, F54/55 — см. таблицы).
- **Вне 0.1.0:** 21 (F13–F17, F32, F35, F38, F44–F47, F50–F53, F58–F60, F65 и др.) — зафиксировано в матрице и README.
