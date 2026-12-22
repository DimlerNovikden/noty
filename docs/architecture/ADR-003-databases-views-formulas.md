# ADR-003: Базы данных, представления, формулы и rollups

## Контекст

Нужны базы данных в духе Notion (свойства, представления, relations, rollups, формулы) при сохранении принципа «Markdown — источник истины». Официальная справка Notion (2026-12-23) подтверждает: Table, Board, Timeline, Calendar, List, Gallery, Chart, Dashboard, Form; rollup поверх rollup запрещён; CSV-связи не восстанавливаются.

## Решение

1. **Схема базы** — JSON-файл `<vault>/.noty/databases/<id>.json`:
   `{id, name, properties: [{name, type, options?, relation?, rollup?, formula?}], views: [{id, name, type, config}]}`.
   Типы свойств MVP: `text`, `number`, `select`, `multi_select`, `status`, `date`, `checkbox`, `url`, `email`, `tags`, `relation`, `rollup`, `formula`.
2. **Строка базы = заметка** в папке `databases/<slug>/` с frontmatter `noty_db: <id>` и значениями свойств (ключ = имя свойства). Значения хранятся в YAML, поэтому база остаётся читаемой в Obsidian и восстанавливаемой из Markdown.
3. **Проекция в SQLite**: `db_rows(note_id, db_id)` и `db_cells(note_id, db_id, prop, value_json)` заполняются при индексации из frontmatter заметок с `noty_db`. Представления читают проекцию; фильтры/сортировки — в Rust (параметризованные запросы), с последующим вычислением formula/rollup значений.
4. **Представления** (MVP — 4 обязательных, цель — 6):
   - Table: колонки-свойства, сортировка, inline-редактирование ячейки, добавление строки;
   - Board: группировка по `select`/`status`-свойству, перемещение карточки меняет свойство;
   - Calendar: по `date`-свойству, месячная сетка;
   - List: компактный список;
   - Gallery (Should): карточки с обложкой/превью;
   - Timeline (Should): полосы по `start`/`end` датам.
   Конфиг представления: `{group_by, date_property, start_property, end_property, sort: {property, direction}, filter, visible_properties}`.
5. **Relations**: значение свойства `relation` — список путей заметок-целей (или заголовков, разрешаемых в путь). Двусторонняя связь (опция `two_way_property`) при сохранении ячейки обновляет и обратное свойство у целевых строк (в рамках одного frontmatter-обновления). Циклы допустимы, но rollup формул ограничен глубиной 8.
6. **Rollups**: агрегаты над свойством связанных строк: `show_original`, `show_unique`, `count_all`, `count_values`, `sum`, `average`, `min`, `max`, `range`, `median`, `percent_empty`, `checked`, `unchecked`. Rollup поверх rollup запрещён (ошибка валидации) — как в Notion.
7. **Формулы**: собственный крейт `formula` — лексер + рекурсивный спуск (Pratt) + интерпретатор над `Value` (`Number`, `String`, `Bool`, `Date`, `List`, `Null`), без `eval` и без доступа к I/O. Синтаксис: `prop("Имя")`, литералы, арифметика `+ - * /`, сравнения `== != < <= > >=`, `&& || !`, `if(cond, a, b)`, `concat(...)`, `length`, `lower`, `upper`, `contains`, `dateAdd(date, n, "days"|"months")`, `formatDate(date, "YYYY-MM-DD")`, `now()`. Ошибка формулы показывается в ячейке, не роняет представление. Синтаксис Notion-формул не совместим 1:1 (clean-room, осознанный компромисс).
8. **Импорт/экспорт**: CSV — RFC 4180, UTF-8; импорт CSV создаёт базу с text-свойствами; связи из CSV не восстанавливаются (отчёт импорта это фиксирует).

## Последствия

- **+** Базы остаются plain-text (frontmatter), индекс пересобирается, нет отдельной БД-истины.
- **−** Переименование свойства = миграция frontmatter всех строк; в MVP — явная операция с предупреждением.
- **−** Большие базы (10k+ строк) требуют виртуализации таблицы и пагинации; MVP оптимизирован до разумных размеров.
- **−** Двусторонние связи обновляют два файла — нет транзакции на ФС; применяется порядок «сначала вторичный, затем первичный» + переиндексация.

## Статус

Принято, 2026-12-23.
