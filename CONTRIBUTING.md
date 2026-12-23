# Как внести вклад в NotY

Спасибо за интерес! NotY — clean-room проект: мы воспроизводим **функциональность и сценарии** Notion/Obsidian, но не копируем их код, логотипы, шрифты, тексты, палитры и приватные API. Перед PR прочитайте `docs/recon/clean-room-policy.md`.

## Требования

- Rust stable (1.85+; проверено на 1.100.1), компоненты `rustfmt`, `clippy`.
- Node.js 20+ и npm.
- Windows: MSVC Build Tools + Windows SDK (для Tauri).
- Linux: `libwebkit2gtk-4.1-dev`, `libayatana-appindicator3-dev`, `librsvg2-dev`, `libdbus-1-dev`, `patchelf`.
- Android (опционально): Android SDK, NDK 27.1.12297006, JDK 17–21, Rust-таргеты `aarch64-linux-android` и др.
- Python 3.10+ для вспомогательных скриптов (`tools/`).

## Быстрый старт

```bash
npm ci
npm run build                 # tsc --noEmit + vite build
cargo test -p noty-core       # unit + property-based тесты ядра
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all -- --check
npm run tauri dev             # запуск приложения в dev-режиме
```

E2E (реальное Tauri-приложение через WebView2 CDP, Windows):

```bash
npx tauri build --debug --no-bundle --config src-tauri/tauri.e2e.conf.json
node tests/e2e/run.mjs
```

Скриншоты для README обновляются автоматически в `docs/screenshots/`.

## Архитектура и правила

- `crates/noty-core` — вся логика (vault, Markdown, SQLite+FTS5, поиск, граф, базы, формулы, импорт, AI). Не зависит от Tauri; новые функции сначала покрываются тестами здесь.
- `src-tauri` — тонкий IPC-слой. Новые команды регистрируются в `invoke_handler`, аргументы валидируются в ядре.
- `src/` — TypeScript без фреймворка; стили — в `src/styles.css` на CSS-переменных из `docs/design/tokens.json`.
- Никаких сетевых вызовов и телеметрии без явного действия пользователя.
- Дизайн-токены: меняете цвет — обновите `docs/design/tokens.json` и прогоните `python tools/design/check_contrast.py` (WCAG 2.2 AA).
- Коммиты — Conventional Commits (`feat:`, `fix:`, `docs:`, `test:`, `chore:`).

## Definition of Done для PR

- [ ] `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test -p noty-core` зелёные.
- [ ] `npm run build` зелёный; при изменении UI — обновлён/добавлен шаг в `tests/e2e/run.mjs` и он проходит.
- [ ] Новые функции покрыты тестами (unit/integration; для парсеров — property-based).
- [ ] Нет секретов, телеметрии, скрытых сетевых вызовов.
- [ ] Документация/ADR обновлены, если изменилось архитектурное решение.

## Сообщения об уязвимостях

См. `SECURITY.md` — не открывайте публичные issues для уязвимостей.
