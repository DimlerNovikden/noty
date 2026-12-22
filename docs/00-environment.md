# NotY — окружение разработки (Фаза 0)

Дата проверки: 2026-12-22 / 2026-12-23
Рабочая папка (корень репозитория): `C:\Users\Дима\Desktop\Проекты\NotY`
Git: инициализирован, ветка `main`, remote пока не настроен.

## 1. Хост и целевые платформы

| Параметр | Значение |
| --- | --- |
| ОС хоста | Windows 10 Pro, 10.0.19045, x64 (хост `DESKTOP-4MHGE46`) |
| Роль хоста | одновременно desktop-цель для отладки (Windows 10) |
| Android-устройство | `942cda1c0221`, M2010J19CG (`citrus_ru`), Android 12 (SDK 31), arm64-v8a, 1080×2340, `adb` state = `device` (RSA подтверждён) |
| Android-эмуляторы | AVD: `RuStore_Assistant_API_35`, `focus_api36`, `gymbro_qa`; system-images: `android-30`, `android-35` |
| VirtualBox | каталог `~/VirtualBox VMs/Tests` существует, но `VBoxManage` не в PATH; отдельная Win10 VM не запускалась — используется хост |

## 2. Инструменты (проверено)

| Инструмент | Версия / путь | Статус |
| --- | --- | --- |
| Rust (`rustc`) | 1.100.1 (20ddd0171, 2026-11-25), target `x86_64-pc-windows-msvc` | установлен в Фазе 0 через rustup |
| Cargo | 1.100.1 (3acc79c0d, 2026-11-05) | ок |
| Компоненты Rust | rustfmt, clippy, rust-docs, rust-analyzer | ок |
| MSVC Build Tools | 17.14.47, MSVC 14.44.35207, Windows SDK 10.0.22621.0 | установлены в Фазе 0 (VCTools + Win11 SDK) |
| Проверка линковки | `rustc hello.rs` → `rust-ok` | ок |
| Tauri CLI | — | **не установлен** (поставить `cargo install tauri-cli --version "^2" --locked` в начале Фазы C) |
| Android targets Rust | — | **не добавлены** (`rustup target add aarch64-linux-android armv7-linux-androideabi i686-linux-android x86_64-linux-android`) |
| Node.js | v26.13.0 | ок |
| npm | 11.20.0 (вызывать через `cmd /c npm`, т.к. ExecutionPolicy блокирует `npm.ps1`/`npx.ps1`) | ок |
| pnpm | — | не установлен (не требуется) |
| Python | 3.12.10 | ок |
| Playwright (Python) | 1.66.1; используется системный Microsoft Edge (`channel="msedge"`) | установлен в Фазе 0 |
| Java (JDK) | OpenJDK 21.0.13 LTS (`JAVA_HOME` задан) | ок |
| Android SDK | `%LOCALAPPDATA%\Android\Sdk`: platforms 34/35/36/37.2, build-tools 34/35/36, NDK 27.1.12297006, emulator, platform-tools | ок |
| adb | 1.0.41 (37.0.3) | устройство авторизовано |
| Git | 2.56.1.windows.1 | ок, `user.name=Dmitry`, `user.email=133428290+DimlerNovikden@users.noreply.github.com` |
| Yandex Browser | 26.11.3.960 (`C:\Program Files\Yandex\YandexBrowser\Application\browser.exe`) | установлен |
| WebView2 Runtime | 159.0.4402.78 | установлен |
| Microsoft Edge | установлен (используется Playwright для recon) | ок |
| Obsidian | 1.15.1 (`%LOCALAPPDATA%\Programs\Obsidian`), `resources/obsidian.asar` 24.7 МБ, `app.asar` 73 КБ | установлен |
| Сеть | rustup/pip/notion.org.ru/obsidian.md доступны; `notion.com` и `notion.so` — таймаут | ограничение |

## 3. Скиллы, агенты, MCP

- **Скиллы OpenCode** (`~/.config/opencode/skills`, 98 шт.): доступен пакет `replica-*` (`replica-recon`, `replica-architect`, `replica-design`, `replica-build`, `replica-test`, `replica-diff`, `replica-entrepreneur`, `replica-brand`, `replica-launch`, `replica-deploy`), а также `design-*`, `wcag-accessibility`, `editor-workspace-patterns`, `accessibility-audit` и др.
- **`website-clone-skill` / `openreplica` под этими именами отсутствуют.** Их роль выполняют `replica-*` + собственный Playwright-скрипт `tools/recon/notion_scrape.py`.
- **Субагенты** настроены в `~/.config/opencode/opencode.jsonc`: `researcher`, `coder`, `designer`, `planner`, `architect`, `code-reviewer`, `security-reviewer`, `tdd-guide`, `rust-reviewer`, `rust-build-resolver`, `e2e-runner` и др. В этой сессии субагенты не запускались: глобальное правило пользователя запрещает фоновые субагенты/процессы.
- **MCP**: `claude-mobile`, `deskdive`, `browse` (relay запущен, но браузер `paired-offline`), `uiautomator2` (disabled). **`yandex-browser-mcp` не настроен.**
- Автоматизация браузера: browse MCP недоступен (нет подключённого браузера); Yandex Browser в headless-режиме зависает на этой машине (процесс остановлен). Рабочий путь для recon — Playwright + Edge. Для Фазы E (создание репозитория через Яндекс Браузер) потребуется либо подключить browse/расширение к Яндекс Браузеру, либо выполнить шаги в управляемом Яндекс Браузере вручную/через CDP.

## 4. Ограничения и риски

1. **Rust-тулчейн поставлен с нуля** в Фазе 0; `tauri-cli` и Android-таргеты ещё не установлены — это первый шаг Фазы C.
2. **`notion.org.ru` — не приложение Notion.** Его `llms.txt` прямо сообщает: сайт неофициальный, интерактивные интерфейсы учебные, кнопки «Попробовать» ведут на сторонний продукт `slidy.ai`, 24 ZIP-шаблона — HTML-заготовки без формул и связей. Официальные `notion.com`/`notion.so` из этой сети недоступны. Поэтому функциональный recon Notion разделён на: (а) подтверждённое на `notion.org.ru`, (б) внешние общеизвестные функции Notion, помеченные как «не проверено на целевом сайте». См. `docs/recon/notion-features.md`.
3. **Obsidian установлен «чистым»**: `%APPDATA%\obsidian` не содержит `obsidian.json`/vault, community-плагины не установлены. Анализ выполнен по `obsidian.asar` (строки, i18n, CSS-токены, sandbox-заметки) и публичным описаниям плагинов; поведение плагинов не исполнялось.
4. **Яндекс Браузер**: headless-режим не отработал (завис), MCP для него нет. Скриншоты recon сняты в Edge; это не влияет на clean-room выводы, но влияет на план Фазы E.
5. **Windows 10 VM**: отдельная VM не поднималась; хост сам является Windows 10 Pro 19045 и используется как desktop-цель.
6. **Дисковое пространство**: на старте ~37 ГБ свободно; после установки Rust и MSVC Build Tools запас уменьшился (контролировать при сборке Tauri/Android).
7. **Clean-room**: исходники Obsidian (`app.js`, `app.css`, `sandbox/*`) и логика `pages.js` notion.org.ru использованы только для наблюдения поведения и извлечения фактов (названия команд, токены, форматы), код не копируется. См. `docs/recon/clean-room-policy.md`.

## 5. Что сделано в Фазе 0

- Проверены скиллы, агенты, MCP, компиляторы, SDK, браузеры, Obsidian, ADB-устройство.
- Установлены: Rust 1.100.1 + MSVC Build Tools 2022 (VCTools, Windows SDK 10.0.22621), Playwright 1.66.1 (Python).
- Инициализирован git-репозиторий `main`.
- Создана структура `docs/`, `tools/`.
- Проверена компиляция и линковка Rust под MSVC.

## 6. Следующий шаг

Фаза B — зафиксировать ADR по стеку (Tauri 2 + Rust-ядро, фронтенд, SQLite+FTS5, Markdown-источник истины, плагины WASM, AI consent), безопасности и функциональной карте M1–M7. Затем Фаза C: установка `tauri-cli`, каркас, vault, индекс.
