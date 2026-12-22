# NotY — сводная матрица функций

Источники: `docs/recon/notion-features.md`, `docs/recon/obsidian-features.md`.
Приоритеты: **Must** (без этого нет DoD / MVP), **Should** (целевая полнота, делаем после Must), **Could** (задел, если останется время), **Out** (сознательно вне MVP).
Колонка «Реализация в NotY» — предлагаемая реализация на Rust/Tauri/SQLite; окончательные решения фиксируются в ADR Фазы B.

## 1. Редактор, vault, ссылки (M1 + M3)

| ID | Функция | Источник | Приоритет | Реализация в NotY | Риски / примечания |
| --- | --- | --- | --- | --- | --- |
| F01 | Markdown-файлы — источник истины, совместимость с Obsidian vault | Obsidian | Must | `noty-vault`: чтение/запись `.md` UTF-8; индекс восстанавливается из файлов | Расхождение канонического Markdown и внешних редакторов; решается golden-тестами |
| F02 | Атомарная запись файлов | Obsidian | Must | Temp-файл в той же папке + `fsync` + rename; блокировка на файл | Windows rename поверх существующего; откат при сбое |
| F03 | File watcher и внешние изменения | Obsidian | Must | `notify` + debounce 300 мс; очередь переиндексации; reload открытой заметки | Шторм событий при массовом импорте; нужен batch-режим |
| F04 | Vault: открытие папки, дерево файлов, создание/переименование/удаление, вложения | Obsidian | Must | Tauri dialog scope + `noty-vault`; путь валидируется (canonicalize, запрет выхода за root) | Path traversal, symlink-побег, права Windows |
| F05 | YAML frontmatter и типизированные свойства | Obsidian | Must | `serde_yaml` + нормализация типов; типы в SQLite (`types.json`-совместимость) | YAML-крайние случаи (даты, многострочность); редактирование сохраняет порядок ключей |
| F06 | Блочный редактор: заголовки, абзацы, списки, чеклисты, цитата, разделитель, таблица | Notion + Obsidian | Must | CodeMirror 6 Live Preview + блочные виджеты; блоки-узлы хранятся как Markdown; сериализация в Rust | Round-trip Markdown; производительность длинных заметок |
| F07 | Вложенные блоки, toggle, drag-reorder, slash-команды | Notion | Must | Структура списков/цитат в Markdown; toggle — callout-подобный блок; slash-menu в редакторе | Toggle не имеет стандарта Markdown → свой синтаксис + обратимость |
| F08 | Callout, блок кода с подсветкой, embed | Notion + Obsidian | Must | `> [!TYPE]` callout; fenced code; embed `![[...]]`/изображения; подсветка через CodeMirror | 12 типов callout; безопасный рендер HTML |
| F09 | Wikilinks, алиасы, ссылки на заголовки/блоки, embed | Obsidian | Must | Парсер `[[target#heading\|alias]]`, `^block-id`; таблица `links` в SQLite | Дубликаты имён заметок; регистр; unicode-нормализация |
| F10 | Backlinks, исходящие ссылки, unlinked mentions | Obsidian | Must | Запросы к `links`; поиск упоминаний по FTS5; панель в UI | Точность unlinked mentions (ложные срабатывания) |
| F11 | Теги `#tag`, вложенные теги, панель тегов | Obsidian | Must | Парсинг тегов вне кода/ссылок; таблица `tags` + `note_tags` | Теги в frontmatter и в тексте |
| F12 | Graph View (глобальный и локальный) | Obsidian | Must | `petgraph` в Rust (степени, соседи, кластеры) + Canvas/SVG-рендер в UI; LOD для больших vault | Производительность >5k заметок; layout на фронтенде |
| F13 | Вкладки, split-панели, сохранённые раскладки | Obsidian | Should | Состояние workspace в JSON (per-vault), вкладки/панели в UI | Сложность состояния; не блокирует MVP |
| F14 | Восстановление файлов (снимки) | Obsidian | Should | Снапшоты в SQLite/папке `.noty/snapshots` перед перезаписью; diff-просмотр | Рост диска; политика ротации |
| F15 | Canvas (бесконечная доска) | Obsidian | Could | Совместимый `.canvas` JSON + рендер карточек/связей | Большой объём работ; не входит в DoD |
| F16 | Математика (KaTeX) и диаграммы Mermaid | Obsidian | Should | Рендер на фронтенде (MIT-библиотеки), исходник в Markdown | Размер бандла; безопасность Mermaid |
| F17 | Режимы чтения/исходника, Outline | Obsidian | Should | Preview-режим, source mode, панель заголовков | Дублирование рендера |
| F18 | Вложения: изображения, PDF, аудио, превью | Obsidian | Should | Хранилище в vault, `<img>`/pdf.js, drag&drop; лимиты размера | Мобильная память; безопасность путей |
| F33 | Ежедневные заметки | Obsidian | Must | Команда «Открыть/создать дневную заметку»; шаблон, формат даты, папка; навигация prev/next | Часовые пояса; локализация формата даты |
| F34 | Шаблоны заметок | Notion + Obsidian | Must | Папка шаблонов; плейсхолдеры `{{title}}`, `{{date}}`, `{{time}}`, `{{cursor}}`; вставка из палитры | Конфликт с Templater-синтаксисом (не поддерживаем JS-шаблоны в ядре) |
| F35 | Галерея встроенных шаблонов (стиль Notion-заготовок) | Notion | Should | Набор Markdown-шаблонов (планирование, учёба, творчество, личное) + мастер создания | Контент пишем сами (clean-room), не копируем тексты сайта |
| F36 | Quick switcher (fuzzy-поиск заметок) | Obsidian | Must | Fuzzy-матчер (Rust `nucleo`/свой) или SQLite prefix + ранжирование; горячая клавиша `Ctrl/Cmd+O` | Скорость на 10k+ заметок |
| F37 | Command palette и горячие клавиши | Notion + Obsidian | Must | Реестр команд в Rust/UI, настраиваемые биндинги, `Ctrl/Cmd+P`, `Ctrl/Cmd+K` | Конфликты платформенных шорткатов; доступность |
| F38 | Закладки | Obsidian | Could | Таблица `bookmarks`, панель | Низкий приоритет |

## 2. Базы данных (M2)

| ID | Функция | Источник | Приоритет | Реализация в NotY | Риски / примечания |
| --- | --- | --- | --- | --- | --- |
| F19 | База данных поверх заметок: схема, строки, связь строки со страницей | Notion + Obsidian Bases | Must | SQLite-таблицы `databases`, `db_properties`, `db_rows`, `db_views`, `db_cells`; конфиг базы в `.noty/databases/*.json` или frontmatter-блоке | Единый источник истины: значения свойств в `.md` frontmatter, SQLite — индекс; синхронизация |
| F20 | Представление Table | Notion | Must | Виртуальная таблица: сортировка/фильтры/группировка, inline-редактирование, виртуализация строк | Производительность 10k+ строк |
| F21 | Представление Board / Kanban | Notion | Must | Группировка по select/status, drag&drop карточек между колонками | Доступность drag&drop (альтернатива с клавиатуры) |
| F22 | Представление Calendar | Notion | Must | Месячная сетка по date-свойству, карточки по дням, создание по клику | Даты без времени, таймзоны |
| F23 | Представление List | Notion | Must | Компактный список строк с настраиваемыми полями | — |
| F24 | Представление Gallery | Notion | Should | Карточки с обложкой/превью и свойствами | Цель — 6 представлений; DoD минимум 4. Официально у Notion также Chart, Dashboard (Business/Enterprise), Form — вне MVP |
| F25 | Представление Timeline | Notion | Should | Гант по start/end датам, зум | Цель — 6 представлений; DoD минимум 4. Официальный список Notion: Table, Board, Timeline, Calendar, List, Gallery, Chart, Dashboard, Form (подтверждено help, 2026-12-23) |
| F26 | Типизированные свойства | Notion | Must | Rust-enum `PropertyType`: text, number, select, multi_select, status, date, checkbox, url, email, tags, created_time, updated_time, relation, rollup, formula | Валидация значений на границе; миграция типов |
| F27 | Relations (односторонние/двусторонние) | Notion | Must | `db_relations` (from_row, to_row, property_id) + обратные ссылки | Каскадное удаление; производительность |
| F28 | Rollups | Notion | Must | Rust-движок агрегатов: show original, show unique values, count all, count values, sum, average, min, max, range, median, list, percent_empty, checked/unchecked | Циклы связей; лимит глубины; rollup поверх rollup запрещён (как в Notion) |
| F29 | Формулы | Notion | Must | Крейт `noty-formula`: лексер + Pratt-парсер + интерпретатор `Value`; функции if, concat, date*, prop(), relation; без `eval` | Безопасность (нет произвольного кода), понятные ошибки, кэш значений |
| F30 | Фильтры, сортировки, группировки, конфигурация представлений | Notion | Must | JSON-конфиг view; параметризованные SQL-запросы; фильтры в Rust | SQL-инъекции исключены плейсхолдерами; сложные фильтры |
| F31 | Inline-редактирование, страница строки, редактор схемы | Notion | Must | UI-компоненты; открытие заметки-строки; добавление/удаление/переименование свойств | Согласованность с Markdown |
| F32 | Экспорт базы в CSV | Notion | Should | Сериализация view в CSV (RFC 4180) | Кодировка UTF-8 BOM для Excel |

## 3. Поиск (M4)

| ID | Функция | Источник | Приоритет | Реализация в NotY | Риски / примечания |
| --- | --- | --- | --- | --- | --- |
| F39 | Полнотекстовый индекс SQLite FTS5 + инкрементальное обновление | Obsidian + Notion | Must | `rusqlite` (bundled SQLite с FTS5), таблица `notes_fts` (unicode61 + trigram), триггеры/переиндексация из файлов | Русская морфология: FTS5 не стеммит русский — использовать prefix-запросы/trigram; скорость переиндексации |
| F40 | Язык запросов: AND/OR/NOT, фразы, фильтры `path:`, `tag:`, `title:` | Obsidian | Must | Парсер запроса в Rust → безопасный FTS5 MATCH + SQL-фильтры | Инъекции в MATCH; экранирование спецсимволов |
| F41 | UI поиска: сниппеты, подсветка, пустое состояние, горячие клавиши | Obsidian + Notion | Must | Панель поиска с `bm25()`-ранжированием, `<mark>`-подсветкой, группировкой по файлам | XSS при подсветке (экранировать) |

## 4. Импорт / экспорт (M5)

| ID | Функция | Источник | Приоритет | Реализация в NotY | Риски / примечания |
| --- | --- | --- | --- | --- | --- |
| F42 | Импорт Obsidian vault | Obsidian | Must | Копирование папки (или импорт в текущий vault) + разбор frontmatter/wikilinks/embeds/вложений; отчёт о пропущенных файлах | Большие vault, конфликты имён, не-UTF8 файлы, zip-slip |
| F43 | Импорт экспорта Notion (Markdown/HTML/CSV, zip) | Notion | Must | Распаковка zip с защитой от path traversal; HTML→блоки (без выполнения скриптов; callout в экспорте Notion — HTML); CSV→база; ссылки Notion → wikilinks | Официальный экспорт: Markdown & CSV (база → CSV + .md подстраниц), HTML, PDF; CSV-связи экспортируются как URL-текст и не восстанавливаются — честный отчёт импорта |
| F44 | Экспорт vault в Markdown/ZIP и HTML | Obsidian + Notion | Should | ZIP-архив `.md` + вложения; HTML-экспорт заметки | Размер архива; потоковая запись |
| F45 | Импорт HTML-шаблонов (формат заготовок notion.org.ru) | Notion | Should | Парсер HTML-таблиц/заголовков → Markdown-шаблон + база | Только собственные тестовые фикстуры, не контент сайта |

## 5. Плагины, AI, синхронизация (M6)

| ID | Функция | Источник | Приоритет | Реализация в NotY | Риски / примечания |
| --- | --- | --- | --- | --- | --- |
| F46 | Плагинная система: WASM-песочница, манифест разрешений | Obsidian | Must | `wasmi` (чистый Rust, работает на Android) + манифест `noty-plugin.json` (разрешения: notes.read/write, network, ui); плагины в `.noty/plugins/<id>/`; выключены по умолчанию | Безопасность host-функций; лимиты памяти/времени; отсутствие WASI FS по умолчанию |
| F47 | Plugin host API + пример плагина (задачи/шаблоны) | Obsidian | Must | Host-функции: чтение заметок, список тегов, регистрация команд, запись в текущую заметку; пример `example-tasks` (собрать задачи из заметок) на Rust→wasm32 | Размер и сложность SDK; документация API |
| F48 | AI-панель: суммаризация, черновики, Q&A по vault | Notion AI + Smart Connections | Must | UI-панель; retrieval: FTS5 top-k чанков → провайдер (OpenAI-совместимый API или локальный Ollama); всегда показывать, какие заметки отправляются | Официальный Notion AI: Agent, Enterprise Search с цитированием, Notetaker, AI-блоки, Autofill, формулы, MCP — в MVP берём только суммаризацию/черновики/Q&A с согласием; галлюцинации, приватность |
| F49 | Настройка AI-провайдера, ключи в OS keychain, локальная модель | Notion AI | Must | `keyring` crate (Windows Credential Manager / Android Keystore через плагин), base URL, модель; ключ не пишется в файлы; без ключа AI выключен | Совместимость keychain на Android; таймауты/ошибки сети |
| F50 | Локальные эмбеддинги / семантический поиск | Smart Connections | Could | Опционально: внешний Ollama embeddings или ONNX-модель; хранение векторов в SQLite | Размер модели, мобильная производительность — вне MVP |
| F51 | Опциональная синхронизация (CRDT, E2EE) | Notion/Obsidian Sync | Could | Automerge/Yrs поверх файлов + E2EE; транспорт — папка/WebDAV/свой сервер | Не входит в MVP; не блокирует локальную работу |
| F52 | Realtime-совместная работа, комментарии, публикация | Notion | Out | В MVP отсутствует; обмен через файлы/экспорт | Требует сервер и аккаунты; противоречит локально-первичному MVP |
| F53 | Шифрование данных at rest | Obsidian (плагины) | Could | Опционально: шифрование `.noty` индекса/снимков; vault остаётся открытым Markdown | Компромисс с совместимостью Obsidian |

## 6. Мобильность и платформы (M7)

| ID | Функция | Источник | Приоритет | Реализация в NotY | Риски / примечания |
| --- | --- | --- | --- | --- | --- |
| F54 | Android-сборка (Tauri 2, WebView) | Obsidian mobile | Must | `tauri android init` / `tauri android build`; NDK 27; подпись debug APK для устройства | WebView-отличия, размер APK, Gradle-зависимости |
| F55 | Desktop-сборки: Windows 10/11, Linux; macOS — best effort | Obsidian desktop | Must | Tauri 2 (MSVC / WebKitGTK); CI-матрица; артефакты NSIS/MSI, AppImage/deb | Linux-зависимости WebKitGTK в CI; macOS без подписи |
| F56 | Мобильный UI: нижняя навигация, быстрый захват, touch-цели ≥44px | Notion mobile + Obsidian mobile | Must | Адаптивная раскладка (compact <640px), bottom nav: Файлы/Поиск/Дневник/AI/Ещё; Quick capture | Клавиатура и safe-area insets |
| F57 | Офлайн-режим и индикатор офлайна | Obsidian + Notion | Must | Всё локально; сеть только для AI; баннер «Офлайн» при отсутствии сети | Никаких блокировок функциональности без сети |
| F58 | Android: back button, поворот, восстановление после kill | — | Must | Обработка `back`, сохранение состояния workspace, автосейв атомарной записью | Потеря несохранённого ввода; debounce+flush при `pause` |
| F59 | Камера/файлы как вложения | Obsidian mobile | Should | Tauri file picker / camera intent, вставка в `attachments/` | Разрешения Android, большие файлы |
| F60 | Автообновление подписанных релизов | Obsidian desktop | Should | Tauri updater с подписанным manifest; проверка только по действию «Проверить обновления» | Сеть по согласию; подпись ключами |

## 7. Безопасность, качество, дизайн

| ID | Функция | Источник | Приоритет | Реализация в NotY | Риски / примечания |
| --- | --- | --- | --- | --- | --- |
| F61 | Tauri capabilities/scopes, CSP, allowlist IPC, защита от path traversal | требование | Must | Минимальные capabilities (dialog открытие vault, fs только scope), `dangerousDisableAssetCspModification` не использовать; CSP `default-src 'self'`; валидация путей в Rust | Случайно широкие scopes; XSS в рендере Markdown → экранирование/санитайзинг |
| F62 | Нет телеметрии; сетевые вызовы только по явному согласию | требование | Must | В коде нет аналитики; сеть только в AI-модуле (кнопка) и updater (кнопка); журнал исходящих запросов в настройках | Плагины с network-разрешением — только после подтверждения |
| F63 | `cargo audit`, `cargo deny`, SBOM, подписанные релизы | требование | Must | CI-джобы; `cargo-cyclonedx` SBOM; подписи артефактов/checksums в GitHub Release | Ложные срабатывания advisory; время CI |
| F64 | Дизайн-система: light/dark, адаптивность, WCAG 2.2 AA, клавиатура | требование | Must | `docs/design/tokens.json` → CSS-переменные; проверка контраста скриптом; фокус-кольца, skip-links, aria | Контраст на кастомных темах |
| F65 | Локализация ru/en | требование | Should | i18n-словари UI; язык по системе + переключатель | Плюрализация, формат дат |
| F66 | CI: fmt, clippy -D warnings, тесты, покрытие, сборки desktop/APK | требование | Must | GitHub Actions: Linux/Windows/Android; кэш cargo; загрузка артефактов | Время сборки Android; лимиты бесплатных минут |

## 8. Сводка

| Приоритет | Количество | Комментарий |
| --- | --- | --- |
| Must | 46 | Ядро MVP и DoD |
| Should | 14 | Полнота целевого продукта (6 представлений, экспорт, вложения, i18n и т.п.) |
| Could | 5 | Canvas, закладки, embeddings, синхронизация, шифрование at rest |
| Out | 1 | Realtime-совместная работа/публикация |
| **Всего** | **66** | F01–F66 |

Машиночитаемая версия — `docs/recon/features.csv` (генерируется из этой матрицы скриптом `tools/recon/matrix_to_csv.py`, проверяет уникальность и полноту ID).

## 9. Соответствие вехам B3

| Веха | Функции |
| --- | --- |
| M1 Редактор + Markdown | F01–F18, F33–F37 |
| M2 Базы данных | F19–F32 |
| M3 Ссылки/граф/теги/daily/шаблоны | F09–F12, F33–F35 |
| M4 Поиск + command palette | F36–F41 |
| M5 Импорт/экспорт | F42–F45 |
| M6 Плагины, AI, синхронизация | F46–F53 |
| M7 Мобильная адаптация | F54–F60 |
| Сквозные требования | F61–F66 |

## 10. Clean-room обоснование

- В NotY нет логотипов, иконок, шрифтов, текстов, шаблонов и кода Notion/Obsidian.
- Названия функций и форматы (Markdown, YAML frontmatter, wikilinks, `.canvas`) — открытые или общеупотребительные концепции; реализации пишутся с нуля на Rust/TypeScript.
- Иконки — Lucide (ISC) или собственные; типографика — системный стек шрифтов; палитра — собственная (тёплая бумага + бирюзовый акцент), проверенная на контраст.
- Импорт Notion понимает формат экспорта как формат данных, но не переносит проприетарные формулы/автоматизации и не использует приватные API.
