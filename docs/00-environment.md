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
| Obsidian | 1.15.1 (`%LOCALAPPDATA%\Programs\Obsidian`), запущен; `resources/obsidian.asar` 24.7 МБ, `app.asar` 73 КБ; в `%APPDATA%\obsidian` скачан `obsidian-1.16.2.asar` (обновление при следующем запуске) | установлен |
| Obsidian vault | `C:\Users\Дима\Documents\Obsidian Vault` (1 заметка, `.obsidian/*`, community-плагинов нет) | живой vault (2026-12-23) |
| Notion desktop | `com.notion.app.desktop.notion 7.48.0.0` (MSIX, WindowsApps), `resources/app.asar` = Notion 7.48.0, `resources/version` 45.3.1, запущен (окно «Welcome to Notion») | установлен (2026-12-23) |
| Сеть | rustup/pip/notion.org.ru/obsidian.md/notion.com/notion.so доступны (2026-12-23) | ок |

## 3. Скиллы, агенты, MCP

- **Скиллы OpenCode** (`~/.config/opencode/skills`, 98 шт.): доступен пакет `replica-*` (`replica-recon`, `replica-architect`, `replica-design`, `replica-build`, `replica-test`, `replica-diff`, `replica-entrepreneur`, `replica-brand`, `replica-launch`, `replica-deploy`), а также `design-*`, `wcag-accessibility`, `editor-workspace-patterns`, `accessibility-audit` и др.
- **`website-clone-skill` / `openreplica` под этими именами отсутствуют.** Их роль выполняют `replica-*` + собственный Playwright-скрипт `tools/recon/notion_scrape.py`.
- **Субагенты** настроены в `~/.config/opencode/opencode.jsonc`: `researcher`, `coder`, `designer`, `planner`, `architect`, `code-reviewer`, `security-reviewer`, `tdd-guide`, `rust-reviewer`, `rust-build-resolver`, `e2e-runner` и др. В этой сессии субагенты не запускались: глобальное правило пользователя запрещает фоновые субагенты/процессы.
- **MCP**: `claude-mobile`, `deskdive`, `browse` (**подключён 2026-12-23**: Chromium on this computer, CDP-extension), `uiautomator2` (disabled). **`yandex-browser-mcp` не настроен.** DeskDive при попытке наблюдения вернул ошибку блокировки (`runtime.lock` занят другим acting-процессом) — для скриншотов использовался захват окна через GDI.
- Автоматизация браузера: browse MCP работает (навигация, скриншоты; файловые пути скриншотов ограничены `%TEMP%` — затем копируются в репозиторий). Yandex Browser в headless-режиме зависает на этой машине (процесс остановлен); Playwright + Edge использован для notion.org.ru. Для Фазы E (создание репозитория через Яндекс Браузер) нужно подключить browse-расширение к Яндекс Браузеру или выполнить шаги в управляемом браузере вручную/через CDP.

## 4. Ограничения и риски

1. **Rust-тулчейн поставлен с нуля** в Фазе 0; `tauri-cli` и Android-таргеты ещё не установлены — это первый шаг Фазы C.
2. **`notion.org.ru` — не приложение Notion.** Его `llms.txt` прямо сообщает: сайт неофициальный, интерактивные интерфейсы учебные, кнопки «Попробовать» ведут на сторонний продукт `slidy.ai`, 24 ZIP-шаблона — HTML-заготовки без формул и связей. **2026-12-23:** официальные `notion.com`/`notion.so` стали доступны; 35 статей Help Center сохранены в `docs/recon/artifacts/notion-official/`, факты сведены в §5 `notion-features.md`. Официальное desktop-приложение Notion 7.48.0 установлено и запущено, но оставалось на экране онбординга «Welcome to Notion» (без авторизованного workspace) — интерактивные сценарии внутри рабочего пространства не проверялись.
3. **Obsidian**: приложение запущено, создан живой vault `C:\Users\Дима\Documents\Obsidian Vault` (1 заметка, `.obsidian/*`, граф открыт, core-плагины по умолчанию); community-плагины/темы не установлены, их поведение не исполнялось. Дополнительно проанализирован `obsidian.asar` и `obsidian-1.16.2.asar` (обновление скачано). См. §9 `obsidian-features.md`.
4. **Яндекс Браузер**: headless-режим не отработал (завис), MCP для него нет; browse MCP подключён к Chromium. Скриншоты notion.org.ru сняты в Edge, официальной справки Notion — через browse MCP; это не влияет на clean-room выводы, но влияет на план Фазы E.
5. **Windows 10 VM**: отдельная VM не поднималась; хост сам является Windows 10 Pro 19045 и используется как desktop-цель.
6. **Дисковое пространство**: на старте ~37 ГБ свободно; после установки Rust и MSVC Build Tools запас уменьшился (контролировать при сборке Tauri/Android).
7. **Clean-room**: исходники Obsidian (`app.js`, `app.css`, `sandbox/*`), `app.asar` Notion и логика `pages.js` notion.org.ru использованы только для наблюдения поведения и извлечения фактов (названия команд, токены, форматы), код не копируется. См. `docs/recon/clean-room-policy.md`.
8. **DeskDive**: MCP-сервер вернул ошибку `runtime.lock` (занят другим acting-процессом) — скриншоты окон сделаны через GDI-захват; на скриншоте Obsidian видна плавающая панель DeskDive «Готово / Стоп».

## 5. Что сделано в Фазе 0

- Проверены скиллы, агенты, MCP, компиляторы, SDK, браузеры, Obsidian, ADB-устройство.
- Установлены: Rust 1.100.1 + MSVC Build Tools 2022 (VCTools, Windows SDK 10.0.22621), Playwright 1.66.1 (Python).
- Инициализирован git-репозиторий `main`.
- Создана структура `docs/`, `tools/`.
- Проверена компиляция и линковка Rust под MSVC.

## 6. Следующий шаг

Фаза B — зафиксировать ADR по стеку (Tauri 2 + Rust-ядро, фронтенд, SQLite+FTS5, Markdown-источник истины, плагины WASM, AI consent), безопасности и функциональной карте M1–M7. Затем Фаза C: установка `tauri-cli`, каркас, vault, индекс.
