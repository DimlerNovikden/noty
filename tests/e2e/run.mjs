/**
 * NotY end-to-end test: launches the real Tauri app, attaches via WebView2 CDP
 * and exercises notes, blocks, search, backlinks, graph, daily notes, databases,
 * AI consent, settings, theme, mobile layout, watcher and restart persistence.
 *
 * Usage: node tests/e2e/run.mjs   (after `npm run tauri build -- --debug` or `npm run tauri build`)
 */
import { chromium } from "@playwright/test";
import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const ROOT = path.resolve(__dirname, "../..");
const EXE = process.env.NOTY_E2E_EXE || path.join(ROOT, "target", "debug", "noty.exe");
const PORT = Number(process.env.NOTY_E2E_PORT || 9223);
const SHOTS = path.join(ROOT, "docs", "screenshots");
fs.mkdirSync(SHOTS, { recursive: true });

const results = [];
let pageErrors = [];
let app = null;

function log(...args) {
  console.log(...args);
}

async function step(name, fn) {
  try {
    await fn();
    results.push({ name, ok: true });
    log(`PASS  ${name}`);
  } catch (e) {
    results.push({ name, ok: false, error: String(e && e.stack ? e.stack : e) });
    log(`FAIL  ${name}\n      ${String(e && e.message ? e.message : e).split("\n")[0]}`);
    try {
      if (page) await page.screenshot({ path: path.join(SHOTS, `fail-${results.length}.png`) }).catch(() => {});
    } catch { /* ignore */ }
  }
}

function killApp() {
  if (!app) return;
  try {
    spawnSync("taskkill", ["/PID", String(app.pid), "/T", "/F"], { stdio: "ignore" });
  } catch { /* ignore */ }
  app = null;
}

async function waitForCdp(timeoutMs = 30000, hasExited = () => false) {
  const start = Date.now();
  while (Date.now() - start < timeoutMs) {
    if (hasExited()) return false;
    try {
      const res = await fetch(`http://127.0.0.1:${PORT}/json/version`);
      if (res.ok) return true;
    } catch { /* retry */ }
    await new Promise((r) => setTimeout(r, 400));
  }
  return false;
}

let browser = null;
let page = null;

async function launch(vault) {
  pageErrors = [];
  let diag = "";
  let exitCode = null;
  app = spawn(EXE, [], {
    env: {
      ...process.env,
      NOTY_VAULT: vault,
      WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${PORT}`,
    },
    stdio: ["ignore", "pipe", "pipe"],
  });
  app.stdout?.on("data", (d) => { if (diag.length < 6000) diag += d.toString(); });
  app.stderr?.on("data", (d) => { if (diag.length < 6000) diag += d.toString(); });
  app.on("exit", (code) => { exitCode = code; });
  const ok = await waitForCdp(30000, () => exitCode !== null);
  if (!ok) {
    const runtimePaths = ["C:\\Program Files (x86)\\Microsoft\\EdgeWebView\\Application", "C:\\Program Files\\Microsoft\\EdgeWebView\\Application"];
    const runtime = runtimePaths.map((p) => `${p}:${fs.existsSync(p)}`).join(";");
    const tl = spawnSync("tasklist", ["/FI", `PID eq ${app.pid}`, "/FO", "CSV", "/NH"], { encoding: "utf8" }).stdout?.trim() ?? "";
    const title = spawnSync("powershell", ["-NoProfile", "-Command", `(Get-Process -Id ${app.pid} -ErrorAction SilentlyContinue | Select-Object -First 1 -ExpandProperty MainWindowTitle)`], { encoding: "utf8" }).stdout?.trim() ?? "";
    assert.fail(`CDP endpoint did not start (exit=${exitCode}, pid=${app.pid}, exe=${EXE}, exists=${fs.existsSync(EXE)}); webview2=[${runtime}]; tasklist=[${tl}]; window=[${title}]; output=[${diag.slice(-1200)}]`);
  }
  browser = await chromium.connectOverCDP(`http://127.0.0.1:${PORT}`);
  // The DevTools endpoint can answer before the WebView page is created (especially right after a restart).
  page = null;
  const pageDeadline = Date.now() + 20000;
  while (!page && Date.now() < pageDeadline) {
    const pages = browser.contexts().flatMap((c) => c.pages());
    page = pages.find((p) => p.url().includes("tauri.localhost") || p.url().startsWith("http://localhost")) || pages[0] || null;
    if (!page) await new Promise((r) => setTimeout(r, 300));
  }
  assert.ok(page, "no webview page");
  page.on("pageerror", (e) => pageErrors.push(String(e)));
  page.on("console", (msg) => {
    if (msg.type() === "error") pageErrors.push(`console: ${msg.text()}`);
  });
  await page.waitForSelector("#file-tree .tree-file", { state: "attached", timeout: 20000 });
  await page.waitForTimeout(300);
}

async function closeBrowser() {
  if (browser) {
    await browser.close().catch(() => {});
    browser = null;
    page = null;
  }
  killApp();
  await new Promise((r) => setTimeout(r, 800));
}

async function submitModal() {
  await page.locator(".modal button[type=submit]").first().click();
}

async function closeModal() {
  const btn = page.locator(".modal button[aria-label='Закрыть']").first();
  if (await btn.count()) await btn.click();
  else await page.keyboard.press("Escape");
  await page.waitForTimeout(150);
}

const vault = fs.mkdtempSync(path.join(os.tmpdir(), "noty-e2e-"));
fs.writeFileSync(
  path.join(vault, "Проект.md"),
  "---\ntitle: Проект Альфа\ntags: [работа, проект]\n---\n# Проект Альфа\n\nСвязан с [[Идеи]] и [[Дизайн|дизайном]]. #работа\n\n- [ ] Первый шаг\n- [x] Второй шаг\n\n```js\nconst x = 1;\n```\n",
  "utf8",
);
fs.writeFileSync(path.join(vault, "Идеи.md"), "# Идеи\n\nСсылка на [[Проект]] и немного текста про космос.\n", "utf8");
fs.writeFileSync(path.join(vault, "Дизайн.md"), "# Дизайн\n\nОписание дизайна и ссылка на [[Проект]].\n", "utf8");

log("NotY e2e — vault:", vault);
log("EXE:", EXE);

try {
  await launch(vault);

  await step("initial load: vault opens, tree and templates render", async () => {
    const title = await page.title();
    assert.ok(title.includes("NotY"), `title = ${title}`);
    assert.equal(await page.locator("#file-tree .tree-file").filter({ hasText: "Проект" }).count(), 1);
    assert.equal(await page.locator("#file-tree .tree-file").filter({ hasText: "Идеи" }).count(), 1);
    const tpl = await page.locator("#template-list .template-chip").allInnerTexts();
    for (const name of ["Note", "Meeting", "Project", "Daily"]) assert.ok(tpl.includes(name), `missing template ${name}`);
    const status = await page.locator("#status-counts").innerText();
    assert.ok(status.includes("заметок"), `status = ${status}`);
  });

  await step("open note: blocks, backlinks, outgoing links and tags render", async () => {
    await page.locator("#file-tree .tree-file").filter({ hasText: "Проект" }).click();
    await page.waitForSelector("#note-view:not(.hidden)");
    assert.equal(await page.locator("#note-title").innerText(), "Проект Альфа");
    assert.ok((await page.locator(".block").count()) >= 5, "expected several blocks");
    assert.equal(await page.locator(".block-h1").count(), 1);
    assert.equal(await page.locator(".block-todo").count(), 2);
    assert.equal(await page.locator(".block-code").count(), 1);
    const backlinks = await page.locator("#backlinks-list .link-item-title").allInnerTexts();
    assert.ok(backlinks.includes("Идеи") && backlinks.includes("Дизайн"), `backlinks = ${backlinks}`);
    assert.equal(await page.locator("#backlinks-count").innerText(), "2");
    const outgoing = await page.locator("#outgoing-list .link-item-title").allInnerTexts();
    assert.ok(outgoing.length >= 2, `outgoing = ${outgoing}`);
    const tags = await page.locator("#note-tags .chip").allInnerTexts();
    assert.ok(tags.includes("#работа"), `tags = ${tags}`);
    const props = await page.locator("#properties-list").innerText();
    assert.ok(props.includes("title") && props.includes("Проект Альфа"), `props = ${props}`);
  });

  await step("block editor: typing saves Markdown atomically and preserves frontmatter", async () => {
    const h1 = page.locator(".block-h1 .block-content").first();
    await h1.click();
    await page.keyboard.press("End");
    await page.keyboard.type("!");
    await page.locator(".block-h2 .block-content, .block-p .block-content").first().click();
    await page.keyboard.press("End");
    await page.keyboard.press("Enter");
    await page.keyboard.type("Новый абзац из теста");
    await page.waitForTimeout(1500);
    const raw = fs.readFileSync(path.join(vault, "Проект.md"), "utf8");
    assert.ok(raw.startsWith("---\n"), "frontmatter must stay first");
    assert.ok(raw.includes("title: Проект Альфа"), "frontmatter preserved");
    assert.ok(raw.includes("# Проект Альфа!"), `h1 edit not saved:\n${raw}`);
    assert.ok(raw.includes("Новый абзац из теста"), `new paragraph not saved:\n${raw}`);
    assert.ok(raw.includes("[[Идеи]]"), "wikilinks preserved");
    const saveStatus = await page.locator("#status-save").innerText();
    assert.ok(saveStatus.includes("Сохранено"), `save status = ${saveStatus}`);
  });

  await step("checklist toggle persists to Markdown", async () => {
    const cb = page.locator(".block-todo input[type=checkbox]").first();
    await cb.check();
    await page.waitForTimeout(1300);
    const raw = fs.readFileSync(path.join(vault, "Проект.md"), "utf8");
    assert.ok(raw.includes("- [x] Первый шаг"), `todo not saved:\n${raw}`);
  });

  await step("create note via Ctrl+N and autosave", async () => {
    await page.keyboard.press("Control+n");
    await page.waitForSelector(".modal input[type=text]");
    await page.locator(".modal input[type=text]").fill("E2E Заметка");
    await submitModal();
    await page.waitForSelector("#note-view:not(.hidden)");
    await page.waitForFunction(() => document.querySelector("#note-title")?.textContent === "E2E Заметка");
    const first = page.locator(".block-p .block-content, .block-h1 .block-content").first();
    await first.click();
    await page.keyboard.type("Привет из e2e");
    await page.waitForTimeout(1600);
    const file = path.join(vault, "E2E Заметка.md");
    assert.ok(fs.existsSync(file), "new note file exists");
    assert.ok(fs.readFileSync(file, "utf8").includes("Привет из e2e"), "text saved to disk");
    assert.equal(await page.locator("#file-tree .tree-file").filter({ hasText: "E2E Заметка" }).count(), 1);
  });

  await step("templates: create note from Meeting template with placeholders", async () => {
    await page.locator("#template-list .template-chip").filter({ hasText: "Meeting" }).click();
    await page.waitForSelector(".modal input[type=text]");
    await page.locator(".modal input[type=text]").fill("Синк команды");
    await submitModal();
    await page.waitForFunction(() => document.querySelector("#note-title")?.textContent === "Синк команды");
    await page.waitForTimeout(1500);
    const raw = fs.readFileSync(path.join(vault, "Синк команды.md"), "utf8");
    assert.ok(raw.includes("# Синк команды"), "title placeholder replaced");
    assert.ok(/\d{4}-\d{2}-\d{2}/.test(raw), "date placeholder replaced");
    assert.ok(!raw.includes("{{"), "placeholders replaced");
  });

  await step("daily note button creates Daily/YYYY-MM-DD.md", async () => {
    await page.locator("#btn-daily").click();
    await page.waitForFunction(() => (document.querySelector("#note-path")?.textContent || "").startsWith("Daily/"));
    const notePath = await page.locator("#note-path").innerText();
    assert.match(notePath, /^Daily\/\d{4}-\d{2}-\d{2}\.md$/);
    assert.ok(fs.existsSync(path.join(vault, notePath)), "daily file exists");
    assert.ok((await page.locator("#file-tree").innerText()).includes("Daily"));
  });

  await step("search palette (Ctrl+K) with FTS5 and open hit", async () => {
    await page.keyboard.press("Control+k");
    await page.waitForSelector(".palette-input");
    await page.locator(".palette-input").fill("космос");
    await page.waitForFunction(() => document.querySelectorAll(".palette-results .palette-item").length >= 1, null, { timeout: 6000 });
    const items = await page.locator(".palette-results .palette-item-title").allInnerTexts();
    assert.ok(items.includes("Идеи"), `search items = ${items}`);
    await page.locator(".palette-results .palette-item").filter({ hasText: "Идеи" }).first().click();
    await page.waitForFunction(() => document.querySelector("#note-title")?.textContent === "Идеи");
    assert.equal(await page.locator(".palette-input").count(), 0, "palette closes after opening a hit");
  });

  await step("search filters: path: and tag:", async () => {
    await page.keyboard.press("Control+k");
    await page.waitForSelector(".palette-input");
    await page.locator(".palette-input").fill("tag:работа");
    await page.waitForFunction(() => document.querySelectorAll(".palette-results .palette-item").length >= 1, null, { timeout: 6000 });
    const items = await page.locator(".palette-results .palette-item-title").allInnerTexts();
    assert.ok(items.includes("Проект Альфа"), `tag filter items = ${items}`);
    assert.ok(!items.includes("Идеи"), "tag filter excludes notes without the tag");
    await page.keyboard.press("Escape");
    await page.waitForSelector(".palette-input", { state: "detached" });
  });

  await step("graph view: whole graph and local graph render on canvas", async () => {
    await page.locator("#btn-graph").click();
    await page.waitForSelector("#graph-view:not(.hidden) .graph-canvas");
    const summary = await page.locator(".graph-summary").innerText();
    assert.ok(summary.includes("узлов"), `graph summary = ${summary}`);
    const box = await page.locator(".graph-canvas").boundingBox();
    assert.ok(box && box.width > 300 && box.height > 300, "canvas has size");
    // local graph of the current note (Идеи)
    await page.locator("#btn-graph-local").click();
    await page.waitForFunction(() => (document.querySelector(".graph-summary")?.textContent || "").includes("Локальный граф"));
    await page.screenshot({ path: path.join(SHOTS, "desktop-graph.png") });
  });

  await step("database: create with 6 views, add row, edit status, switch views", async () => {
    await page.locator("#btn-new-db").click();
    await page.waitForSelector(".modal input[type=text]");
    await page.locator(".modal input[type=text]").fill("Задачи");
    await submitModal();
    await page.waitForSelector(".db-view:not(.hidden) .db-title");
    assert.equal(await page.locator(".db-title").innerText(), "Задачи");
    const tabs = await page.locator(".view-tab").allInnerTexts();
    for (const t of ["Таблица", "Доска", "Календарь", "Список", "Галерея", "Таймлайн"]) assert.ok(tabs.includes(t), `missing view ${t}: ${tabs}`);
    assert.equal(tabs.length, 6);

    await page.locator(".db-actions button", { hasText: "+ Строка" }).click();
    await page.waitForSelector(".modal input[type=text]");
    await page.locator(".modal input[type=text]").fill("Первая задача");
    await submitModal();
    await page.waitForFunction(() => [...document.querySelectorAll(".db-table tbody tr")].some((tr) => tr.textContent.includes("Первая задача")), null, { timeout: 8000 });
    assert.ok((await page.locator(".db-table tbody tr").first().innerText()).includes("Первая задача"));
    // formula cell is computed and read-only (new row has empty status/date → "·")
    const formulaText = await page.locator(".readonly-formula").first().innerText();
    assert.ok(formulaText.includes("·"), `formula = ${formulaText}`);

    // fill date + change status via table controls
    const statusSelect = page.locator(".db-table select[aria-label='Статус']").first();
    await statusSelect.selectOption("В работе");
    await page.waitForFunction(() => (document.querySelector(".readonly-formula")?.textContent || "").includes("В работе"));
    const dateInput = page.locator(".db-table input[type=date]").first();
    await dateInput.fill("2026-12-30");
    await dateInput.dispatchEvent("change");
    await page.waitForTimeout(400);
    const formulaAfter = await page.locator(".readonly-formula").first().innerText();
    assert.ok(formulaAfter.includes("2026-12-30"), `formula after date = ${formulaAfter}`);

    // board
    await page.locator(".view-tab", { hasText: "Доска" }).click();
    await page.waitForSelector(".db-board .board-column");
    assert.equal(await page.locator(".board-column").count(), 4, "3 status columns + Без значения");
    assert.equal(await page.locator(".board-card").count(), 1);
    assert.ok((await page.locator(".board-column").filter({ hasText: "В работе" }).innerText()).includes("Первая задача"));
    await page.screenshot({ path: path.join(SHOTS, "desktop-db-board.png") });

    // calendar
    await page.locator(".view-tab", { hasText: "Календарь" }).click();
    await page.waitForSelector(".calendar-grid");
    assert.ok((await page.locator(".calendar-chip").allInnerTexts()).includes("Первая задача"));

    // list
    await page.locator(".view-tab", { hasText: "Список" }).click();
    await page.waitForSelector(".db-list-row");
    assert.equal(await page.locator(".db-list-row").count(), 1);

    // gallery
    await page.locator(".view-tab", { hasText: "Галерея" }).click();
    await page.waitForSelector(".gallery-card");
    assert.equal(await page.locator(".gallery-card").count(), 1);

    // timeline
    await page.locator(".view-tab", { hasText: "Таймлайн" }).click();
    await page.waitForSelector(".timeline-row");
    assert.equal(await page.locator(".timeline-row").count(), 1);
    await page.screenshot({ path: path.join(SHOTS, "desktop-db-timeline.png") });

    // add property ("Оценка", number) via UI
    await page.locator(".view-tab", { hasText: "Таблица" }).click();
    await page.waitForSelector(".db-table");
    await page.locator(".db-actions button", { hasText: "+ Свойство" }).click();
    await page.waitForSelector(".add-property-panel");
    await page.locator(".add-property-panel input[placeholder='Имя свойства']").fill("Оценка");
    await page.locator(".add-property-panel select[aria-label='Тип свойства']").selectOption("number");
    await page.locator(".add-property-panel button[type=submit]").click();
    await page.waitForFunction(() => [...document.querySelectorAll(".db-table th")].some((th) => th.textContent.includes("Оценка")), null, { timeout: 6000 });

    // adding one more row + delete it
    await page.locator(".db-actions button", { hasText: "+ Строка" }).click();
    await page.waitForSelector(".modal input[type=text]");
    await page.locator(".modal input[type=text]").fill("Временная строка");
    await submitModal();
    await page.waitForFunction(() => document.querySelectorAll(".db-table tbody tr").length === 2, null, { timeout: 6000 });
    page.once("dialog", () => {});
    await page.locator(".db-table tbody tr").filter({ hasText: "Временная строка" }).locator(".row-delete").click();
    await page.waitForSelector(".modal .btn-primary");
    await page.locator(".modal .btn-primary").click();
    await page.waitForFunction(() => document.querySelectorAll(".db-table tbody tr").length === 1, null, { timeout: 6000 });
  });

  await step("database source of truth is Markdown frontmatter", async () => {
    const rowFile = path.join(vault, "databases", "задачи", "Первая задача.md");
    assert.ok(fs.existsSync(rowFile), `row note missing: ${rowFile}`);
    const raw = fs.readFileSync(rowFile, "utf8");
    assert.ok(raw.includes("noty_db:"), "row has noty_db frontmatter");
    assert.ok(raw.includes("Статус: В работе"), `status saved in frontmatter:\n${raw}`);
    assert.ok(raw.includes("Срок: 2026-12-30"), `date saved in frontmatter:\n${raw}`);
  });

  await step("AI panel: consent preview lists sources and send stays disabled without key", async () => {
    await page.locator("#btn-ai").click();
    try {
      await page.waitForSelector(".modal h2");
      assert.equal(await page.locator(".modal h2").innerText(), "AI-ассистент");
      await page.locator(".modal textarea").fill("Что известно про космос?");
      await page.locator(".modal button", { hasText: "Подготовить запрос" }).click();
      await page.waitForSelector(".consent-box");
      const consent = await page.locator(".consent-box").innerText();
      assert.ok(consent.includes("Подтверждение отправки"));
      assert.ok(consent.includes("Идеи"), `consent should list source Идеи: ${consent}`);
      assert.ok(consent.includes("фрагментов"), "consent shows fragment count");
      const send = page.locator(".consent-box button", { hasText: "Отправить" });
      assert.equal(await send.isDisabled(), true, "send disabled without configured provider");
    } finally {
      await closeModal();
    }
  });

  await step("settings: provider form, privacy note, theme switch", async () => {
    await page.locator("#btn-settings").click();
    try {
      await page.waitForSelector(".modal h2");
      const text = await page.locator(".modal").innerText();
      assert.ok(text.includes("AI-провайдер") && text.includes("телеметрия: нет"), `settings text: ${text.slice(0, 200)}`);
      assert.equal(await page.locator(".modal select").count(), 2);
      await page.locator(".modal select").nth(1).selectOption("dark");
      assert.equal(await page.locator("html").getAttribute("data-theme"), "dark");
      await closeModal();
    } finally {
      if (await page.locator(".modal").count()) await closeModal();
    }
    await page.locator("#btn-theme").click();
    assert.equal(await page.locator("html").getAttribute("data-theme"), "light");
  });

  await step("back to note, screenshot desktop note view", async () => {
    await page.locator("#file-tree .tree-file").filter({ hasText: "Проект" }).click();
    await page.waitForSelector("#note-view:not(.hidden)");
    await page.waitForTimeout(400);
    await page.screenshot({ path: path.join(SHOTS, "desktop-note.png") });
  });

  await step("external file is picked up by the watcher", async () => {
    fs.writeFileSync(path.join(vault, "Внешняя заметка.md"), "# Внешняя\n\nСоздана вне NotY.\n", "utf8");
    await page.waitForFunction(
      () => [...document.querySelectorAll("#file-tree .tree-file")].some((el) => el.textContent.includes("Внешняя заметка")),
      null,
      { timeout: 12000 },
    );
  });

  await step("mobile layout: bottom nav, search, files drawer", async () => {
    await page.setViewportSize({ width: 390, height: 844 });
    await page.waitForTimeout(300);
    assert.equal(await page.locator(".bottom-nav").isVisible(), true, "bottom nav visible");
    assert.equal(await page.locator(".sidebar").evaluate((el) => getComputedStyle(el).position), "fixed");
    await page.locator(".bottom-nav-btn[data-mobile='search']").click();
    await page.waitForSelector(".palette-input");
    await page.keyboard.press("Escape");
    await page.locator(".bottom-nav-btn[data-mobile='files']").click();
    await page.waitForFunction(() => document.querySelector("#sidebar")?.classList.contains("open"));
    await page.screenshot({ path: path.join(SHOTS, "mobile-files.png") });
    await page.locator("#sidebar .tree-file").filter({ hasText: "Идеи" }).click();
    await page.waitForFunction(() => document.querySelector("#note-title")?.textContent === "Идеи");
    assert.equal(await page.locator("#sidebar").evaluate((el) => el.classList.contains("open")), false, "sidebar closes after opening note");
    await page.setViewportSize({ width: 1280, height: 820 });
    await page.waitForTimeout(300);
  });

  await step("no uncaught page errors during the session", async () => {
    // ignore expected network errors from AI provider (none should happen because send is disabled)
    const relevant = pageErrors.filter((e) => !e.includes("favicon"));
    assert.deepEqual(relevant, []);
  });

  // ---- restart persistence ----
  await closeBrowser();
  await launch(vault);

  await step("restart persistence: notes, database rows and views survive", async () => {
    assert.ok((await page.locator("#file-tree").innerText()).includes("E2E Заметка"));
    assert.ok((await page.locator("#file-tree").innerText()).includes("Внешняя заметка"));
    const dbNav = await page.locator("#db-list .db-nav-item").allInnerTexts();
    assert.ok(dbNav.includes("Задачи"), `db nav = ${dbNav}`);
    await page.locator("#db-list .db-nav-item", { hasText: "Задачи" }).click();
    await page.waitForSelector(".db-table tbody tr");
    const tableText = await page.locator(".db-table").innerText();
    assert.ok(tableText.includes("Первая задача") && tableText.includes("В работе") && tableText.includes("2026-12-30"), `table = ${tableText}`);
    const headers = await page.locator(".db-table th").allInnerTexts();
    assert.ok(headers.some((h) => h.includes("Оценка")), `headers = ${headers}`);
  });
} catch (e) {
  results.push({ name: "fatal", ok: false, error: String(e && e.stack ? e.stack : e) });
  log("FATAL:", e);
} finally {
  await closeBrowser();
  try {
    fs.rmSync(vault, { recursive: true, force: true });
  } catch { /* ignore */ }
}

const failed = results.filter((r) => !r.ok);
log(`\n${results.length - failed.length}/${results.length} steps passed`);
if (failed.length) {
  for (const f of failed) log(`--- FAILED: ${f.name}\n${f.error}`);
  process.exit(1);
}
process.exit(0);
