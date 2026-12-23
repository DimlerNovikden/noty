# NotY

**Локально-первичное офлайн-приложение для заметок, баз знаний и задач** на Rust + Tauri 2. Markdown-файлы — источник истины, совместимый с Obsidian-vault; SQLite + FTS5 — пересобираемый индекс; никакой телеметрии; сеть — только по вашему явному согласию (AI).

> **Clean-room.** NotY воспроизводит функциональность и пользовательские сценарии, но не использует код, логотипы, шрифты, тексты и палитры Notion или Obsidian. Подробнее: [`docs/recon/clean-room-policy.md`](docs/recon/clean-room-policy.md).

![Редактор заметки](docs/screenshots/desktop-note.png)

| Доска базы данных | Граф связей |
| --- | --- |
| ![Доска](docs/screenshots/desktop-db-board.png) | ![Граф](docs/screenshots/desktop-graph.png) |

## Возможности (0.1.0)

- **Vault и Markdown**: открытие любой папки с `.md`, YAML frontmatter, вложения; атомарная запись (tmp → fsync → rename); file watcher; индекс восстанавливается из файлов.
- **Блочный редактор**: заголовки, абзацы, списки, чеклисты, цитаты, callout, код, таблицы, toggle; slash-команды (`/`), меню типа блока, перемещение/удаление блоков; автосохранение и `Ctrl+S`; frontmatter сохраняется нетронутым.
- **Ссылки и знания**: `[[wikilinks]]` с алиасами/якорями, `![[embeds]]`, backlinks, «упоминания без ссылки», исходящие ссылки, теги `#тег`, **граф связей** (глобальный и локальный, canvas, неразрешённые ссылки пунктиром).
- **Поиск FTS5**: `Ctrl+K` / `Ctrl+P` — полнотекстовый поиск с сниппетами и подсветкой; операторы `AND`, `OR`, `NOT`, `"фраза"`, префикс `слово*`, фильтры `path:`, `tag:`, `title:`; fuzzy-переход `Ctrl+O`.
- **Базы данных** (6 представлений): **Таблица, Доска (Kanban), Календарь, Список, Галерея, Таймлайн**. Строка базы — обычная Markdown-заметка с `noty_db` во frontmatter. Типизированные свойства (text, number, checkbox, date, select, status, multi-select, url, email, tags, relation, rollup, formula), inline-редактирование, добавление строк/свойств, двусторонние связи, rollups (`count_all`, `sum`, `average`, `min`, `max`, `range`, `median`, `show_unique`, `percent_empty`, …), собственный безопасный движок формул (`prop()`, `if()`, `concat()`, `dateAdd()`, `formatDate()`, …).
- **Шаблоны и ежедневные заметки**: `Templates/Note|Meeting|Project|Daily.md` с `{{title}}`, `{{date}}`, `{{time}}`; кнопка «Дневник» создаёт `Daily/YYYY-MM-DD.md`.
- **Импорт**: Obsidian vault (папка → `Imported/<name>/`) и экспорт Notion ZIP (`.md`, `.html` → Markdown, `.csv` → база данных, вложения); защита от zip-slip и лимиты размера; отчёт импорта.
- **AI-ассистент (по согласию)**: режимы Q&A по хранилищу, сводка заметки, черновик; ретривал через FTS5; диалог подтверждения показывает провайдера, модель и список отправляемых заметок; отправка только по кнопке «Отправить»; OpenAI-совместимый API (ключ в системном хранилище ключей) или локальный Ollama.
- **Дизайн и доступность**: светлая/тёмная тема (WCAG 2.2 AA, все пары проверены скриптом), клавиатурная навигация, `aria`-атрибуты, мобильная раскладка с нижней навигацией и drawer'ом.
- **Приватность**: телеметрии нет; CSP ограничивает WebView; capabilities Tauri — только `core:default` + `dialog:allow-open`; все файловые операции валидируются в Rust.

### Скриншоты

| Таймлайн | Мобильная раскладка |
| --- | --- |
| ![Таймлайн](docs/screenshots/desktop-db-timeline.png) | ![Mobile](docs/screenshots/mobile-files.png) |

## Архитектура

```
Tauri 2 WebView (TypeScript + Vite, vanilla) ──IPC──► src-tauri (команды, watcher, state)
                                                        └── noty-core (Rust): vault · markdown · index(SQLite+FTS5) ·
                                                            search · graph · databases · formula · import · ai
Vault (Markdown = истина) + <vault>/.noty/{index.db, settings.json, databases/*.json}
```

- ADR-001: стек Tauri 2 + Rust + TypeScript — [`docs/architecture/ADR-001-stack-tauri.md`](docs/architecture/ADR-001-stack-tauri.md)
- ADR-002: Markdown-истина, SQLite/FTS5-индекс, атомарная запись — [`docs/architecture/ADR-002-vault-index.md`](docs/architecture/ADR-002-vault-index.md)
- ADR-003: базы данных, представления, relations/rollups/formulas — [`docs/architecture/ADR-003-databases-views-formulas.md`](docs/architecture/ADR-003-databases-views-formulas.md)
- ADR-004: плагины WASM, AI, синхронизация — [`docs/architecture/ADR-004-plugins-ai-sync.md`](docs/architecture/ADR-004-plugins-ai-sync.md)
- ADR-005: безопасность и приватность — [`docs/architecture/ADR-005-security-privacy.md`](docs/architecture/ADR-005-security-privacy.md)
- Обзор и IPC-команды — [`docs/architecture/README.md`](docs/architecture/README.md)
- Recon и матрица функций (66 функций) — [`docs/recon/`](docs/recon/), дизайн-система — [`docs/design/design-system.md`](docs/design/design-system.md).

### Структура репозитория

```
crates/noty-core/     Rust-ядро и 56 unit/property-тестов
src-tauri/            Tauri 2 оболочка, capabilities, Android-проект (gen/android)
src/                  Frontend: main.ts, editor.ts, database.ts, graph.ts, blocks.ts, api.ts, styles.css
tests/e2e/run.mjs     E2E реального приложения через WebView2 CDP (19 шагов)
tools/                recon-скрипты и проверка контраста
docs/                 среда, recon, дизайн, архитектура, скриншоты
```

## Сборка

### Требования

- Rust stable (проверено на 1.100.1) + `rustfmt`, `clippy`
- Node.js 20+ / npm
- Windows: MSVC Build Tools 2022 + Windows SDK (WebView2 уже в Windows 10/11)
- Linux: `libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libdbus-1-dev patchelf`
- Android (опционально): Android SDK, NDK 27.1.12297006, JDK 17–21, Rust-таргеты (`rustup target add aarch64-linux-android armv7-linux-androideabi i686-linux-android x86_64-linux-android`)

### Desktop (Windows / Linux)

```bash
npm ci
npm run tauri build            # установщик (NSIS/MSI на Windows, AppImage/deb на Linux)
# или только бинарник:
npm run build && cargo build --release -p noty
```

Артефакты: `src-tauri/target/release/bundle/…` (установщики), `target/release/noty.exe|noty` (бинарник).

### Android

```bash
rustup target add aarch64-linux-android
export ANDROID_HOME=.../Android/Sdk NDK_HOME=$ANDROID_HOME/ndk/27.1.12297006
npx tauri android init --ci
npm run build
npx tauri android build --debug --apk --target aarch64 --ci
# APK: src-tauri/gen/android/app/build/outputs/apk/universal/release|debug/app-universal-*.apk
adb install -r <apk>
```

> **Важно (Windows).** NDK-линкер `ld.lld` не открывает пути с кириллицей (`C:\Users\Дима\…`). Если имя пользователя/путь проекта содержит не-ASCII символы, соберите Android-часть из ASCII-пути (например, скопируйте проект в `C:\noty-build`, а SDK/NDK/Cargo/Rustup подключите через junction'ы `C:\noty-env\…`) — см. `docs/00-environment.md`.

### Тесты и проверки

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test -p noty-core                 # 56 тестов: парсер, vault, FTS5, граф, базы, формулы, импорт, AI
python tools/design/check_contrast.py   # WCAG 2.2 AA для всех пар токенов
npm run build                           # tsc --noEmit + vite build
npx tauri build --debug --no-bundle --config src-tauri/tauri.e2e.conf.json
node tests/e2e/run.mjs                  # 19 e2e-шагов на реальном Tauri-приложении (Windows, WebView2 CDP)
```

E2E сам создаёт временный vault, запускает `noty.exe`, подключается по CDP к WebView2, проверяет редактор, поиск, backlinks, граф, 6 представлений баз, AI-согласие, настройки, темы, мобильную раскладку, watcher и перезапуск. Скриншоты сохраняются в `docs/screenshots/`.

## Использование

1. Запустите приложение → «Открыть папку-хранилище» (или «Создать демо-хранилище»).
2. `Ctrl+N` — новая заметка, `Ctrl+Shift+D` — дневная заметка, `Ctrl+K` — поиск/команды, `Ctrl+O` — быстрый переход, `Ctrl+G` — граф, `Ctrl+S` — сохранить.
3. «+» в разделе «Базы данных» создаёт базу «Задачи» с 6 представлениями; «+ Строка» добавляет заметку-строку.
4. AI: «AI» → настроить провайдера в «Настройках» → «Подготовить запрос» → проверить список источников → «Отправить».

## Приватность и безопасность

- Нет телеметрии, аналитики, фоновых сетевых запросов.
- AI-запросы: только по кнопке и после подтверждения; ключ — в системном хранилище ключей (на Android 0.1.0 — переменная `NOTY_AI_API_KEY`).
- Подробности и порядок раскрытия уязвимостей — [`SECURITY.md`](SECURITY.md), [`docs/architecture/ADR-005-security-privacy.md`](docs/architecture/ADR-005-security-privacy.md).

## Известные ограничения 0.1.0

- WASM-плагины (ADR-004) спроектированы, но в 0.1.0 не поставлены; JS-плагины Obsidian не поддерживаются.
- Синхронизация между устройствами и realtime-коллаборация отсутствуют (обмен — файлами/экспортом; экспорт всего vault в ZIP — в планах).
- Canvas `.canvas`, экспорт в HTML, Chart/Dashboard/Form-представления — вне 0.1.0.
- AI на Android: ключ только через переменную окружения; на desktop — системное хранилище ключей.
- Формулы Notion не совместимы 1:1 (собственный синтаксис, см. ADR-003).

## Лицензия

[MIT](LICENSE). Сторонние зависимости — под своими лицензиями (см. SBOM/checksums в релизе). Иконки интерфейса — системные символы/собственные; шрифты — системный стек.
