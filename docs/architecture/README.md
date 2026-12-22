# NotY — архитектура

Статус: принято (Фаза B, 2026-12-23). Решения зафиксированы в ADR:
`ADR-001-stack-tauri.md`, `ADR-002-vault-index.md`, `ADR-003-databases-views-formulas.md`, `ADR-004-plugins-ai-sync.md`, `ADR-005-security-privacy.md`.

## 1. Обзор

```
┌──────────────────────────── Tauri 2 shell ────────────────────────────┐
│  WebView (Windows WebView2 / Android WebView / Linux WebKitGTK)        │
│  Frontend: TypeScript + Vite (vanilla), CSS tokens NotY                │
│   └─ api.ts (invoke) ── UI: Files, Editor, DB views, Graph, Search,    │
│                         Backlinks, Daily, Templates, Import, AI        │
│  ══════════════════════ IPC allowlist (Tauri commands) ══════════════  │
│  Rust: src-tauri (commands, state, watcher, capabilities)              │
│   └─ noty-core (crate): vault · markdown · index(SQLite+FTS5) ·        │
│        graph · databases (schema/views/formula/rollup) · search ·      │
│        import/export · templates/daily · ai client · plugins          │
└────────────────────────────────────────────────────────────────────────┘
        │                                   │
   Vault folder (Markdown = source of truth)   App data: .noty/ (index.db, databases/*.json,
   *.md + attachments + .noty/                   plugins/, settings) + OS keychain (AI keys)
```

- **Rust-ядро** (`crates/noty-core`) — вся работа с файлами, индексом, парсингом, базами, импортом, AI-клиентом. Не зависит от Tauri и тестируется отдельно (`cargo test`).
- **Tauri-оболочка** (`src-tauri`) — тонкий слой IPC-команд, состояния и file watcher; минимальные capabilities.
- **Frontend** (`src/`) — представление и ввод; не хранит бизнес-данные дольше сессии; все изменения идут через команды.

## 2. Структура репозитория

| Путь | Назначение |
| --- | --- |
| `Cargo.toml` | workspace: `crates/noty-core`, `src-tauri` |
| `crates/noty-core/src/` | `lib.rs`, `vault.rs`, `markdown.rs`, `index.rs` (SQLite+FTS5), `search.rs`, `graph.rs`, `databases.rs`, `formula.rs`, `import.rs`, `templates.rs`, `ai.rs`, `plugins.rs`, `error.rs` |
| `src-tauri/` | `tauri.conf.json`, `capabilities/default.json`, `src/lib.rs` (команды), `src/main.rs`, `icons/` |
| `src/` | `main.ts`, `api.ts`, `types.ts`, `editor.ts`, `database.ts`, `graph.ts`, `search.ts`, `ai.ts`, `styles/` |
| `tests/` | Playwright UI-тесты (mock-режим) + `crates/noty-core/tests/` интеграционные |
| `docs/` | среда, recon, дизайн, архитектура |
| `tools/` | recon/контраст-скрипты |

## 3. Потоки данных

1. **Открытие vault**: `vault_open(path)` → `noty-core` сканирует `**/*.md`, парсит frontmatter/ссылки/теги/заголовки, наполняет SQLite (`<vault>/.noty/index.db`) → возвращает дерево и сводку. Индекс всегда можно пересобрать из файлов.
2. **Редактирование заметки**: frontend → `note_save(path, content)` → атомарная запись (tmp + rename) → инкрементальная переиндексация → ответ с обновлёнными ссылками/заголовком. Внешние изменения ловит watcher и шлёт событие `vault-changed`.
3. **Поиск**: `search(query)` → парсер запроса (AND/OR/NOT, фразы, `path:`, `tag:`, `title:`) → FTS5 `MATCH` + SQL-фильтры → сниппеты с подсветкой.
4. **Базы**: схема в `.noty/databases/<id>.json`; строка базы — обычная заметка в `databases/<slug>/` с frontmatter `noty_db: <id>` и значениями свойств. SQLite-проекция `db_rows`/`db_cells` обновляется при индексации; формулы и rollups считаются в Rust при чтении.
5. **Импорт**: `import_obsidian(src)` / `import_notion(zip)` → безопасная распаковка/копирование → запись `.md`/вложений → переиндексация → отчёт (импортировано/пропущено/ошибки).
6. **AI**: `ai_generate(request)` → ретривал top-k фрагментов через FTS5 → подтверждение пользователя в UI (какие заметки уйдут) → HTTP-запрос к OpenAI-совместимому провайдеру/Ollama → ответ. Без согласия запросов нет; без ключа AI выключен.

## 4. Ключевые IPC-команды

`vault_open`, `vault_info`, `vault_tree`, `note_read`, `note_save`, `note_create`, `note_rename`, `note_delete`, `daily_note`, `search`, `graph`, `backlinks`, `tags`, `templates_list`, `template_create`, `db_list`, `db_create`, `db_get`, `db_row_create`, `db_row_set`, `db_row_delete`, `import_obsidian`, `import_notion`, `export_vault`, `ai_config_get`, `ai_config_set`, `ai_generate`, `plugin_list`, `plugin_run`, `app_info`.

Ошибки команд — сериализованный `{code, message}`; сообщения не содержат путей вне vault и секретов.

## 5. Безопасность (сводка)

- Tauri capabilities: только `core:default`, `dialog:allow-open`, минимум; файловые операции — через Rust-команды, а не JS fs API.
- CSP: `default-src 'self'; img-src 'self' asset: data: blob:; style-src 'self' 'unsafe-inline'; connect-src 'self' ipc: http://ipc.localhost` (AI-запросы идут из Rust, не из WebView → ослаблять CSP под провайдеров не нужно).
- Валидация путей: canonicalize + проверка, что путь внутри vault; запрет `..`, абсолютных путей и symlink-побега при импорте/распаковке.
- Сеть: только AI-команда (по кнопке) и updater (по кнопке, Should). Телеметрии нет.
- Ключи AI — OS keychain (`keyring`), не пишутся в vault/настройки; при недоступности keychain — только переменная окружения.
- Markdown рендерится с экранированием HTML; сырой HTML из заметок не исполняется; импорт HTML → текст/Markdown без скриптов.
- `cargo audit`, `cargo deny`, SBOM (CycloneDX), checksums артефактов в релизе.

## 6. Вехи реализации (Фаза C)

| # | Содержимое |
| --- | --- |
| C1 | Каркас Tauri 2, vault, атомарная запись, watcher, SQLite+FTS5, миграции, переиндексация |
| C2 | Парсер Markdown/frontmatter/wikilinks/тегов, backlinks, граф, блочный редактор (CodeMirror-lite / contenteditable-блоки), шаблоны, daily notes |
| C3 | Базы данных: схема, строки-заметки, table/board/calendar/list (+gallery/timeline), свойства, relations, rollups, формулы; импорт Obsidian/Notion |
| C4 | Дизайн-система (light/dark), клавиатура, адаптивность, мобильная навигация, offline-индикатор |
| C5 | WASM-плагины (wasmi) + пример, AI-панель (consent, BYO-key/Ollama) |
| C6 | fmt/clippy/test/audit, покрытие ≥70%, CI (Windows/Linux/Android), e2e |

## 7. Явные компромиссы MVP

- Realtime-коллаборация и сервер отсутствуют (Out). Синхронизация — только файловая.
- Формулы Notion не совместимы 1:1: собственный синтаксис с функциями `prop`, `if`, `concat`, `add`, `dateAdd`, `formatDate` и т.п. (ADR-003).
- Плагины — WASM (не JS как в Obsidian); community-плагины Obsidian не исполняются.
- AI-провайдеры — OpenAI-совместимый `/chat/completions` и локальный Ollama; телеметрии нет.
- Мобильная сборка — Android (Tauri 2); iOS требует macOS-хоста и в рамках этой машины не собирается (best effort в CI не заявляется).
