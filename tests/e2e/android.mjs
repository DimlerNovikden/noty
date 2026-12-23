/**
 * NotY Android e2e: attaches to the WebView DevTools socket via adb forward + Playwright CDP.
 * Prerequisites: app installed and running on a USB device; run
 *   adb forward tcp:9225 localabstract:webview_devtools_remote_$(adb shell pidof app.noty.desktop)
 * Usage: node tests/e2e/android.mjs
 */
import { chromium } from "@playwright/test";
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const ROOT = path.resolve(__dirname, "../..");
const SHOTS = path.join(ROOT, "docs", "screenshots");
const CDP_PORT = Number(process.env.NOTY_ANDROID_CDP_PORT || 9225);
const ADB = process.env.NOTY_ADB || (fs.existsSync("C:\\noty-env\\sdk\\platform-tools\\adb.exe") ? "C:\\noty-env\\sdk\\platform-tools\\adb.exe" : "adb");
const PKG = "app.noty.desktop";

const results = [];
let pageErrors = [];
let page = null;
let browser = null;
const createdNoteTitle = `Android Заметка ${Date.now().toString().slice(-5)}`;

function adb(...args) {
  return execFileSync(ADB, args, { encoding: "utf8" }).trim();
}

async function step(name, fn) {
  try {
    await fn();
    results.push({ name, ok: true });
    console.log(`PASS  ${name}`);
  } catch (e) {
    results.push({ name, ok: false, error: String(e?.stack || e) });
    console.log(`FAIL  ${name}\n      ${String(e?.message || e).split("\n")[0]}`);
    try {
      if (page) await page.screenshot({ path: path.join(SHOTS, `android-fail-${results.length}.png`) }).catch(() => {});
    } catch { /* ignore */ }
  }
}

async function attach() {
  browser = await chromium.connectOverCDP(`http://127.0.0.1:${CDP_PORT}`);
  const pages = browser.contexts().flatMap((c) => c.pages());
  page = pages.find((p) => p.url().includes("tauri.localhost")) || pages[0];
  assert.ok(page, "webview page not found");
  pageErrors = [];
  page.on("pageerror", (e) => pageErrors.push(String(e)));
  await page.waitForSelector("#app", { timeout: 15000 });
  await page.waitForTimeout(500);
}

async function openDrawer() {
  if (!(await page.locator("#sidebar").evaluate((el) => el.classList.contains("open")))) {
    // Blur the editor so the soft keyboard (which shifts WebView coordinates) is dismissed.
    await page.evaluate(() => (document.activeElement instanceof HTMLElement ? document.activeElement.blur() : undefined));
    await page.waitForTimeout(350);
    await page.locator(".bottom-nav-btn[data-mobile='files']").click();
    await page.waitForFunction(() => document.querySelector("#sidebar")?.classList.contains("open"));
  }
}

async function closeDrawer() {
  if (await page.locator("#sidebar").evaluate((el) => el.classList.contains("open"))) {
    await page.locator("#btn-menu").click();
    await page.waitForFunction(() => !document.querySelector("#sidebar")?.classList.contains("open"));
  }
}

async function openNoteFromTree(name) {
  await openDrawer();
  await page.locator("#file-tree .tree-file").filter({ hasText: name }).first().click();
  await page.waitForFunction((n) => (document.querySelector("#note-title")?.textContent || "").includes(n), name, { timeout: 8000 });
  await page.waitForTimeout(300);
}

try {
  await attach();

  await step("android load: demo vault seeds notes and Tasks database", async () => {
    // Fresh install: tap the demo button if the welcome screen is active.
    if (await page.locator("#welcome-view:not(.hidden)").count()) {
      await page.locator("#btn-welcome-demo").click();
    }
    await page.waitForFunction(() => document.title.includes("NotY Demo Vault") || document.querySelectorAll("#db-list .db-nav-item").length > 0, null, { timeout: 15000 });
    await page.waitForTimeout(800);
    await openDrawer();
    const tree = await page.locator("#file-tree").innerText();
    assert.ok(tree.includes("Проект запуска") && tree.includes("Идеи"), `tree = ${tree.slice(0, 200)}`);
    const dbs = await page.locator("#db-list .db-nav-item").allInnerTexts();
    assert.ok(dbs.includes("Задачи"), `db nav = ${dbs}`);
    await closeDrawer();
    assert.equal(await page.locator(".bottom-nav").isVisible(), true);
    assert.equal(await page.locator(".topbar-actions").isVisible(), false, "top actions hidden on mobile");
    const metrics = await page.evaluate(() => ({
      overflow: document.documentElement.scrollWidth > window.innerWidth + 1,
      topbarH: document.querySelector(".topbar").getBoundingClientRect().height,
      vw: window.innerWidth,
    }));
    assert.equal(metrics.overflow, false, "no horizontal overflow");
    assert.ok(metrics.topbarH >= 80, `topbar must include status-bar safe area, got ${metrics.topbarH}`);
    await page.screenshot({ path: path.join(SHOTS, "android-welcome.png") });
  });

  await step("open demo note, editor renders blocks and saves edits", async () => {
    await openNoteFromTree("Проект запуска");
    assert.equal(await page.locator("#note-view").isVisible(), true);
    assert.ok((await page.locator(".block").count()) >= 4);
    assert.equal(await page.locator("#sidebar").evaluate((el) => el.classList.contains("open")), false, "drawer closes after opening a note");
    const h = page.locator(".block-h1 .block-content").first();
    await h.click();
    await page.keyboard.press("End");
    await page.keyboard.type("!");
    await page.waitForTimeout(1500);
    const status = await page.locator("#status-save").innerText();
    assert.ok(status.includes("Сохранено"), `save status = ${status}`);
    await page.screenshot({ path: path.join(SHOTS, "android-note.png") });
  });

  await step("create note from drawer (+), type and autosave", async () => {
    await openDrawer();
    await page.locator("#btn-sidebar-new").click();
    await page.waitForSelector(".modal input[type=text]");
    await page.locator(".modal input[type=text]").fill(createdNoteTitle);
    await page.locator(".modal button[type=submit]").click();
    await page.waitForFunction((n) => document.querySelector("#note-title")?.textContent === n, createdNoteTitle, { timeout: 8000 });
    // New notes contain an H1 block: press Enter to add a paragraph, then type.
    await page.locator(".block-h1 .block-content").first().click();
    await page.keyboard.press("End");
    await page.keyboard.press("Enter");
    await page.keyboard.type("Привет Android");
    await page.waitForTimeout(1700);
    assert.ok((await page.locator("#status-save").innerText()).includes("Сохранено"), "autosave status");
    assert.ok((await page.locator(".block-p .block-content").last().innerText()).includes("Привет Android"));
    await openNoteFromTree("Проект запуска");
    await openDrawer();
    assert.ok((await page.locator("#file-tree").innerText()).includes(createdNoteTitle));
    await closeDrawer();
  });

  await step("search from bottom nav opens note", async () => {
    await page.locator(".bottom-nav-btn[data-mobile='search']").click();
    await page.waitForSelector(".palette-input");
    await page.locator(".palette-input").fill("Идеи");
    await page.waitForFunction(() => [...document.querySelectorAll(".palette-results .palette-item-title")].some((e) => e.textContent.includes("Идеи")), null, { timeout: 6000 });
    await page.locator(".palette-results .palette-item").filter({ hasText: "Идеи" }).first().click();
    await page.waitForFunction(() => document.querySelector("#note-title")?.textContent === "Идеи", null, { timeout: 8000 });
  });

  await step("graph view renders on the device", async () => {
    await openDrawer();
    await page.locator("#btn-graph").click();
    await page.waitForSelector("#graph-view:not(.hidden) .graph-canvas");
    const box = await page.locator(".graph-canvas").boundingBox();
    assert.ok(box && box.width > 300 && box.height > 200);
    assert.ok((await page.locator(".graph-summary").innerText()).includes("узлов"));
    await page.waitForTimeout(500);
    await page.screenshot({ path: path.join(SHOTS, "android-graph.png") });
  });

  await step("database: 6 views and demo rows on Android", async () => {
    await openDrawer();
    await page.locator("#db-list .db-nav-item", { hasText: "Задачи" }).click();
    await page.waitForSelector(".db-view:not(.hidden) .db-title", { timeout: 8000 });
    assert.equal(await page.locator(".db-title").innerText(), "Задачи");
    const tabs = await page.locator(".view-tab").allInnerTexts();
    for (const t of ["Таблица", "Доска", "Календарь", "Список", "Галерея", "Таймлайн"]) assert.ok(tabs.includes(t), `missing view ${t}`);
    await page.waitForSelector(".db-table tbody tr");
    assert.equal(await page.locator(".db-table tbody tr").count(), 3);
    await page.locator(".view-tab", { hasText: "Доска" }).click();
    await page.waitForSelector(".board-card");
    assert.equal(await page.locator(".board-card").count(), 3);
    await page.waitForTimeout(300);
    await page.screenshot({ path: path.join(SHOTS, "android-db-board.png") });
    for (const [tab, sel] of [["Календарь", ".calendar-grid"], ["Список", ".db-list-row"], ["Галерея", ".gallery-card"], ["Таймлайн", ".timeline-row"]]) {
      await page.locator(".view-tab", { hasText: tab }).click();
      await page.waitForSelector(sel);
    }
    // back to table; edit a cell in a row
    await page.locator(".view-tab", { hasText: "Таблица" }).click();
    await page.waitForSelector(".db-table");
    const statusSelect = page.locator(".db-table select[aria-label='Статус']").first();
    await statusSelect.selectOption("Готово");
    await page.waitForTimeout(500);
  });

  await step("offline mode (airplane mode): indicator appears, local work still works", async () => {
    try {
      adb("shell", "cmd", "connectivity", "airplane-mode", "enable");
      await page.waitForSelector("#status-offline:not(.hidden)", { state: "visible", timeout: 20000 });
      assert.equal(await page.locator("#status-offline").isVisible(), true, "offline pill must be visible on mobile");
      await page.screenshot({ path: path.join(SHOTS, "android-offline.png") });
      // navigating and editing locally still works with no network
      await openNoteFromTree("Идеи");
      assert.equal(await page.locator("#note-title").innerText(), "Идеи");
    } finally {
      adb("shell", "cmd", "connectivity", "airplane-mode", "disable");
    }
    await page.waitForSelector("#status-offline", { state: "hidden", timeout: 20000 });
    assert.equal(await page.locator("#status-offline").isVisible(), false);
  });

  await step("landscape viewport keeps layout usable (no horizontal overflow)", async () => {
    await page.setViewportSize({ width: 800, height: 360 });
    await page.waitForTimeout(400);
    const info = await page.evaluate(() => ({
      overflow: document.documentElement.scrollWidth > window.innerWidth + 1,
      bottomNav: getComputedStyle(document.querySelector(".bottom-nav")).display,
      vw: window.innerWidth,
    }));
    assert.equal(info.overflow, false, `horizontal overflow in landscape: ${JSON.stringify(info)}`);
    assert.equal(info.bottomNav, "flex", "compact navigation remains in phone landscape");
    await page.screenshot({ path: path.join(SHOTS, "android-landscape.png") });
    await page.setViewportSize({ width: 360, height: 800 });
    await page.waitForTimeout(300);
    assert.equal(await page.locator(".bottom-nav").isVisible(), true);
  });

  await step("no uncaught page errors", async () => {
    assert.deepEqual(pageErrors.filter((e) => !e.includes("favicon")), []);
  });

  // ---- kill & relaunch: persistence + CDP re-attach ----
  await browser.close().catch(() => {});
  browser = null;
  page = null;
  adb("shell", "am", "force-stop", PKG);
  await new Promise((r) => setTimeout(r, 1000));
  adb("shell", "am", "start", "-n", `${PKG}/.MainActivity`);
  await new Promise((r) => setTimeout(r, 6000));
  const pid = adb("shell", "pidof", PKG);
  adb("forward", `tcp:${CDP_PORT}`, `localabstract:webview_devtools_remote_${pid}`);
  await attach();

  await step("restart persistence: notes, edit and database row survive kill", async () => {
    await page.waitForFunction(() => document.title.includes("NotY Demo Vault"), null, { timeout: 10000 });
    await openNoteFromTree("Проект запуска");
    const heading = await page.locator(".block-h1 .block-content").first().innerText();
    assert.ok(heading.endsWith("!"), `edit must persist, heading = ${heading}`);
    await openDrawer();
    assert.ok((await page.locator("#file-tree").innerText()).includes(createdNoteTitle), "created note must persist");
    await page.locator("#db-list .db-nav-item", { hasText: "Задачи" }).click();
    await page.waitForSelector(".db-table tbody tr");
    const statuses = await page.locator(".db-table select[aria-label='Статус']").evaluateAll((els) => els.map((e) => e.value));
    assert.ok(statuses.includes("Готово"), `status change must persist, got ${statuses}`);
  });
} catch (e) {
  results.push({ name: "fatal", ok: false, error: String(e?.stack || e) });
  console.log("FATAL:", e);
} finally {
  await browser?.close().catch(() => {});
}

const failed = results.filter((r) => !r.ok);
console.log(`\n${results.length - failed.length}/${results.length} android steps passed`);
if (failed.length) {
  for (const f of failed) console.log(`--- FAILED: ${f.name}\n${f.error}`);
  process.exit(1);
}
process.exit(0);
