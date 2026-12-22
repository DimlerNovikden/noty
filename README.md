# NotY

Кроссплатформенное офлайн-приложение для заметок и баз знаний на Rust + Tauri 2: Markdown-vault как источник истины, блочный редактор, базы данных с представлениями, `[[wikilinks]]`, backlinks, граф связей, полнотекстовый поиск FTS5, шаблоны, ежедневные заметки, импорт Obsidian/Notion, расширения WASM и AI-ассистент только с явного согласия.

> **Clean-room.** NotY воспроизводит функциональность и сценарии, но не использует код, логотипы, шрифты, тексты и палитры Notion или Obsidian. Подробнее: [`docs/recon/clean-room-policy.md`](docs/recon/clean-room-policy.md).

## Статус

| Фаза | Статус | Артефакты |
| --- | --- | --- |
| 0. Окружение | ✅ выполнено | [`docs/00-environment.md`](docs/00-environment.md) |
| A. Recon и дизайн | ✅ выполнено | [`docs/recon/notion-features.md`](docs/recon/notion-features.md), [`docs/recon/obsidian-features.md`](docs/recon/obsidian-features.md), [`docs/recon/feature-matrix.md`](docs/recon/feature-matrix.md), [`docs/design/design-system.md`](docs/design/design-system.md) |
| B. Архитектура | ⏳ следующий шаг | `docs/architecture/` |
| C. Реализация | ⏳ | — |
| D. Отладка на платформах | ⏳ | — |
| E. Публикация | ⏳ | — |

## Структура репозитория

- `docs/` — среда, recon, дизайн-система, архитектура (далее).
- `tools/recon/notion_scrape.py` — воспроизводимый Playwright-recon `notion.org.ru` (скриншоты, DOM, интерактивные сценарии → `docs/recon/artifacts/notion-org-ru/`).
- `tools/recon/matrix_to_csv.py` — экспорт матрицы функций в `docs/recon/features.csv`.
- `tools/design/check_contrast.py` — проверка контраста токенов WCAG 2.2 AA.
- `docs/design/tokens.json` — дизайн-токены NotY.

## Быстрый старт (recon-инструменты)

```powershell
python -m pip install playwright
python tools/recon/notion_scrape.py
python tools/recon/matrix_to_csv.py
python tools/design/check_contrast.py
```

Сборка приложения появится в Фазе C (Tauri 2 + Rust).

## Лицензия

Будет добавлена в Фазе C/E (планируется MIT/Apache-2.0 — решение фиксируется в ADR).
