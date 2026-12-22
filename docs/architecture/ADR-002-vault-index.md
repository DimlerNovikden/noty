# ADR-002: Markdown — источник истины, SQLite + FTS5 — индекс

## Контекст

Нужна совместимость с Obsidian vault (Markdown + YAML frontmatter + `[[wikilinks]]` + вложения), офлайн-работа, быстрый поиск, backlinks и граф. Пользователь должен владеть данными и иметь возможность восстановить индекс из файлов.

## Решение

1. **Vault = папка на диске.** Источник истины — `.md` (UTF-8), вложения и `.noty/` (служебная папка NotY). Никаких проприетарных форматов для заметок.
2. **Атомарная запись**: запись во временный файл в той же директории → `sync_all` → rename поверх целевого; при ошибке временный файл удаляется, целевой не повреждается. Блокировка на путь в рамках процесса.
3. **Индекс**: SQLite в `<vault>/.noty/index.db`, режим WAL. Схема (миграции через `PRAGMA user_version`):

```sql
notes(id INTEGER PRIMARY KEY, path TEXT UNIQUE NOT NULL, title TEXT NOT NULL,
      mtime INTEGER NOT NULL, size INTEGER NOT NULL, hash TEXT,
      frontmatter TEXT, content TEXT NOT NULL);
links(id INTEGER PRIMARY KEY, source_id INTEGER NOT NULL, target TEXT NOT NULL,
      alias TEXT, kind TEXT NOT NULL);            -- wikilink | embed | markdown
tags(id INTEGER PRIMARY KEY, name TEXT UNIQUE NOT NULL);
note_tags(note_id INTEGER, tag_id INTEGER, PRIMARY KEY(note_id, tag_id));
notes_fts USING fts5(title, content, tokenize='unicode61 remove_diacritics 2');
```

`notes_fts.rowid = notes.id`; обновляется в той же транзакции, что и `notes`.

4. **Парсинг** (`noty-core::markdown`): YAML frontmatter (между `---`), заголовок (первый `# ` или имя файла), `[[target#anchor|alias]]`, `![[embed]]`, Markdown-ссылки, `#теги` (вне кода/ссылок), fenced code blocks (исключаются из поиска тегов). Парсер устойчив к битым конструкциям и покрыт property-based тестами.
5. **Индексация**: полная при открытии vault и по требованию (`reindex`); инкрементальная при сохранении через NotY (по пути) и при внешних изменениях (watcher `notify` с debounce ~300 мс). Удалённые файлы удаляются из индекса.
6. **Поиск**: FTS5 `MATCH` + `bm25()`; парсер запросов поддерживает `AND/OR/NOT`, фразы в кавычках, префиксы `слово*`, фильтры `path:`, `tag:`, `title:`. Спецсимволы FTS экранируются; SQL — только параметризованный. Для русской морфологии используется префиксный поиск и `remove_diacritics`; полная лемматизация — вне MVP.
7. **Граф и backlinks**: строятся SQL-запросами по `links`/`notes`; `target` сопоставляется по пути, имени файла без `.md` и алиасам; неразрешённые ссылки — узлы-заглушки (как в Obsidian). Backlinks — входящие ссылки; unlinked mentions — вхождение заголовка в текст других заметок (по FTS/`LIKE`).
8. **Восстановление индекса**: удаление `.noty/index.db` → полная переиндексация из файлов; тест проверяет эквивалентность.

## Последствия

- **+** Данные переживают удаление приложения; vault открывается Obsidian; индекс — расходный кэш.
- **−** FTS5 не стеммит русский язык (компенсация: префиксы/trigram при необходимости).
- **−** Watcher может пропускать события на некоторых ФС — периодическая/ручная переиндексация как страховка.
- **−** Изменения извне во время редактирования: при сохранении проверяется mtime/hash; при расхождении UI предупреждает и предлагает перезагрузить/перезаписать.

## Статус

Принято, 2026-12-23.
