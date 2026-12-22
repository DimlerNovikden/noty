# Obsidian — recon архитектуры и функций

Установленная версия: **Obsidian 1.15.1** (`%LOCALAPPDATA%\Programs\Obsidian`).
Метод: анализ установленных ресурсов **без исполнения кода приложения** — распаковка `obsidian.asar` и `app.asar` через `@electron/asar`, просмотр структуры, i18n-строк, CSS-токенов, встроенных sandbox-заметок; плюс публичные описания плагинов. Код не копируется (см. `clean-room-policy.md`).

Ограничение: профиль `%APPDATA%\obsidian` чистый — `obsidian.json` и vault отсутствуют, community-плагины не установлены. Поведение плагинов ниже — из публичной документации/общеизвестных сведений, помечено **[внешн.]**.

## 1. Хранилище: vault = локальная папка

- **Vault — обычная папка на диске** (sandbox-заметка «Vault is just a local folder.md»): её можно копировать, архивировать, открыть проводником; аккаунт не требуется.
- **Markdown — источник истины**: заметки `.md` в UTF-8; вложения (изображения, PDF, аудио, видео) лежат рядом в vault.
- **YAML frontmatter** — свойства заметки: `aliases`, `tags`, `cssclasses`, произвольные поля. В приложении есть UI «Свойства» с режимами отображения (видимый/исходный/скрытый), типы свойств хранятся в `.obsidian/types.json` (в `app.js` встречаются имена `types.json`, `parseYaml`, `stringifyYaml`, команда `app:migrate-frontmatter`).
- **Конфигурация vault** — папка `.obsidian/`: `workspace.json`, `app.json`, `appearance.json`, `core-plugins.json`, `community-plugins.json`, `hotkeys.json`, `types.json` (имена файлов подтверждены строками `app.js`); для плагинов — `plugins/<id>/` (`manifest.json`, `main.js`, `styles.css`), для тем — `themes/<name>/theme.css`, для CSS-сниппетов — `snippets/`. [внешн. для структуры плагинов/тем]
- **Canvas** — файлы `.canvas` (JSON): бесконечная доска с карточками текста, заметками, медиа, ссылками и связями. В `app.js` 165 упоминаний `.canvas`, команды `canvas:new-file`, `canvas:convert-to-file`, `canvas:export-as-image`.
- **Bases** — новый встроенный тип: базы данных поверх свойств заметок (строка i18n: «Базы данных — Создавайте базы данных, запрашивая свойства заметок»; команды `bases:new-file`, `bases:add-view`, `bases:change-view`, `bases:add-item`, `bases:copy-table`, `bases:insert`). Представления: table, cards/gallery, list, map (по публичным релизам 1.9+). [частично внешн.]

## 2. Ссылки, граф, метаданные

- **Wikilinks**: `[[Заметка]]`, `[[Заметка|алиас]]`, ссылка на заголовок `[[Заметка#Заголовок]]`, на блок `[[Заметка#^id]]`; **embed**: `![[Заметка]]`, `![[image.png]]`, `![[Заметка#^id]]`. Regex из `app.js`: `^(!?\[\[)(.*?)(\|(.*))?(\]])$`; Markdown-ссылки `[text](url)` поддерживаются наравне.
- **Block ID**: `^id` в конце блока (8 упоминаний `blockId`, 142 — `embed`).
- **Обратные ссылки**: панель «Обратные ссылки», команда `backlink:open`, «Показать обратные ссылки в документе» (`backlink:toggle-backlinks-in-document`); также «Исходящие ссылки» и «Упоминания без ссылки» (unlinked mentions).
- **Теги**: `#тег`, вложенные `#родитель/ребёнок`, панель тегов (`tagPane`).
- **Граф**: глобальный и локальный граф связей; команда `graph:open` с хоткеем `Mod+G`, иконка `git-fork`; настройки связей с соседними заметками.
- **Поиск**: глобальный поиск по всем файлам с операторами (`path:`, `file:`, `tag:`, `line:`, regex, `OR`/`-`), панель поиска; результаты с контекстом.
- **Метаданные**: `metadataCache` — кэш заголовков, ссылок, блоков, тегов и frontmatter; `metadataCache.getFileCache(file)` (наблюдается в `app.js`).

## 3. Синтаксис Markdown, поддержанный приложением

По встроенному sandbox-vault (`Formatting/*.md`): заголовки, выделение (bold/italic/strike/highlight `==`), inline code, блоки кода, цитаты, **callout** (`> [!NOTE]`, `> [!WARNING]`, 12+ типов), списки и чеклисты (`- [ ]`, `- [x]`, любой символ в скобках), таблицы, горизонтальная линия, сноски, комментарии `%%…%%`, математика (`$…$`, `$$…$$`, MathJax), диаграммы Mermaid, изображения/вложения, внутренние ссылки и embed'ы. В `app.js`: `callout` (66), `mermaid` (16).

## 4. Встроенные (core) плагины

Подтверждены строками i18n и id команд в `app.js` (названия — по русскому i18n):

| Плагин | Наблюдаемые команды/факты |
| --- | --- |
| Проводник файлов | `file-explorer:new-file`, дерево папок, контекстные действия |
| Глобальный поиск | поиск по vault, замена, операторы |
| Быстрый переход (Quick switcher) | `switcher:open`, fuzzy-поиск заметок |
| Граф связей | `graph:open` (Mod+G) |
| Обратные ссылки | `backlink:open`, `backlink:open-backlinks`, панель |
| Исходящие ссылки | панель связей |
| Теги | `tagPane`, панель тегов |
| Свойства | UI свойств, режимы отображения, `app:migrate-frontmatter` |
| Просмотр по наведению (Page preview) | `page-preview` |
| Ежедневные заметки | `daily-notes`, `daily-notes:goto-next`, `daily-notes:goto-prev`, шаблон и папка |
| Шаблоны | «Шаблоны», «Расположение шаблона», вставка `{{title}}`, `{{date}}`, `{{time}}` |
| Note composer | `note-composer` (извлечь/объединить заметки) |
| Палитра команд | `command-palette:open` |
| Slash-команды | `slash-command` |
| Структура (Outline) | `outline` |
| Счётчик слов | `word-count` |
| Slides | `slides` |
| Аудиозапись | `audio-recorder` |
| Workspaces | `workspaces` (сохранённые раскладки) |
| Восстановление файлов | `file-recovery` — снимки файлов настроек/заметок |
| Случайная заметка | `random-note` |
| Canvas | `canvas:new-file`, `canvas:convert-to-file`, `canvas:export-as-image` |
| Bases | `bases:new-file`, `bases:add-view`, `bases:change-view`, … |
| Закладки | `bookmarks:bookmark-current-heading`, `bookmarks:open`, … |
| Веб-вьюер | `webviewer:open` |
| Zettelkasten prefixer | `zk-prefixer` |
| Markdown importer | `markdown-importer` |
| Sync / Publish | строки `sync` (1485), `publish` (102) — опциональные платные сервисы |

## 5. Плагинная система и популярные community-плагины

**API-концепции Obsidian** [внешн. / по строкам app.js]: плагин — папка в `.obsidian/plugins/<id>/` с `manifest.json` (`id`, `name`, `version`, `minAppVersion`, `description`, `author`, `isDesktopOnly`), `main.js` (класс `Plugin`: `onload`/`onunload`), `styles.css`. Хост предоставляет: `registerCommand`, `registerEvent`, `registerView`, `registerMarkdownPostProcessor`, `addSettingTab`, `addRibbonIcon`, `vault` (read/create/modify/delete/adapter), `metadataCache`, `workspace` (события `file-open`, `layout-change`), `requestUrl` (HTTP в обход CORS). Community-плагины отключаются в «Режиме ограничений» (Restricted mode); мобильные плагины ограничены при `isDesktopOnly`.

Популярные плагины (только поведение, без кода):

| Плагин | Наблюдаемое поведение / концепция |
| --- | --- |
| **Templater** | Шаблоны с JS-выражениями `<% tp.* %>`, папки-шаблоны по правилам, пользовательские функции, автозаполнение при создании заметки, команды вставки |
| **Dataview** | Язык запросов (DQL) по frontmatter/inline-полям: `TABLE`, `LIST`, `TASK`, `CALENDAR`; вычисляемые поля, `FROM`/`WHERE`/`SORT`/`GROUP BY`; DataviewJS для скриптовых таблиц |
| **Smart Connections** | Локальные эмбеддинги заметок → панель семантически связанных заметок, чат по vault, поиск по смыслу |
| **Tasks** | Запросы по чеклистам (`- [ ]`), даты (`📅 due`, `⏳ scheduled`, `🔼 priority`), повторения, кастомные статусы, панель запросов |
| **Calendar + Daily Notes** | Календарная сетка месяца, клик → ежедневная заметка, точки на днях с заметками, шаблоны и форматы дат; связка с Periodic Notes |
| **Excalidraw** | Рисование от руки, фигуры/стрелки/текст, встраивание рисунков в заметки, файлы `.excalidraw` / `.excalidraw.md` |

Вывод для NotY: минимальное ядро + **песочница расширений** с манифестом разрешений (WASM), командами, панелями и доступом к vault через хост-API; шаблоны, задачи, календарь и базы — встроенные (core), чтобы не зависеть от community-плагинов.

## 6. Приватность и локальность

- Локальное хранение по умолчанию, аккаунт не обязателен; сеть нужна только для опциональных Sync/Publish, обновлений, веб-вьюера и плагинов.
- «Режим ограничений» отключает community-плагины; настройки — per-vault.
- В `app.js` есть `requestUrl` для плагинов и сетевые вызовы Sync/Publish; телеметрия в объёме recon не подтверждена и не исследуется.
- NotY: **никакой телеметрии по умолчанию**, сеть — только по явному действию (Sync, AI по ключу, плагины с сетевым разрешением).

## 7. UI-паттерны и дизайн-токены (наблюдаемые)

- **Каркас**: слева ribbon (вертикальные иконки), рядом file explorer; сверху вкладки; центр — редактор; справа — панель (backlinks, outline, tags, properties); снизу статус-бар; модальные окна настроек, quick switcher, command palette; слева-снизу на мобильных — toolbar и quick action.
- **Режимы редактора**: Live Preview (WYSIWYG-подобный), Reading view, Source mode (`markdown:toggle-preview`, `editor:toggle-source`).
- **Команды**: `editor:toggle-bold/italics/code/blockquote/numbered-list/checklist-status/…`, `editor:insert-link/wikilink/tag/embed/callout/codeblock/footnote`, `app:toggle-left-sidebar`, `app:toggle-right-sidebar`, `app:open-settings`, `app:increase/decrease-font-size`, `file-explorer:new-file`, `workspace:new-tab`.
- **Наблюдаемые CSS-токены** (значения из `app.css`; использовать как ориентир для функциональных возможностей темизации, **не копировать палитру**):
  - базовая шкала `--color-base-00 … --color-base-100` (light: `#ffffff … #222222`; dark: `#1e1e1e … #dadada`), `--interactive-accent`, `--text-normal`, `--text-muted`, `--background-primary`, `--background-secondary`;
  - типографика: `--font-text-size: 16px`, `--line-height-normal: 1.5`, `--h1-size: 1.618em`, `--h2-size: 1.462em`, `--h3-size: 1.318em`; `--font-text`, `--font-monospace` с override-переменными;
  - размеры: `--file-line-width: 700px`, `--radius-s: 4px`, `--radius-m: 8px`, `--radius-l: 12px`, `--font-ui-small: 13px`, `--font-ui-medium: 15px`.
- Темизация через CSS-переменные и сниппеты — сильный паттерн, который NotY воспроизводит своими токенами (`docs/design/tokens.json`).

## 8. Ограничения recon

1. Нет живого vault и community-плагинов — их поведение не запускалось; таблица плагинов основана на публичных описаниях.
2. Точный JSON-формат `.canvas` и Bases-файлов (`.base`) не извлекался; для совместимости потребуется отдельный ADR и фикстуры.
3. Список core-плагинов актуален для 1.15.1 и может отличаться в других версиях.
