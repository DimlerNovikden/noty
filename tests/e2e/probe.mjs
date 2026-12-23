import { chromium } from "@playwright/test";

const endpoint = "http://127.0.0.1:9222";
let browser;
for (let i = 0; i < 40; i += 1) {
  try {
    browser = await chromium.connectOverCDP(endpoint);
    break;
  } catch {
    await new Promise((r) => setTimeout(r, 500));
  }
}
if (!browser) {
  console.error("CDP endpoint not reachable");
  process.exit(2);
}
const contexts = browser.contexts();
const pages = contexts.flatMap((c) => c.pages());
console.log("pages:", pages.length, pages.map((p) => p.url()).join(", "));
const page = pages.find((p) => p.url().includes("tauri.localhost") || p.url().startsWith("http://localhost")) ?? pages[0];
if (!page) {
  console.error("no page found");
  process.exit(3);
}
await page.waitForTimeout(2500);
console.log("url:", page.url());
console.log("title:", await page.title());
console.log("body text:", (await page.locator("body").innerText()).slice(0, 600).replace(/\n+/g, " | "));
console.log("tree files:", await page.locator("#file-tree .tree-file").count());
console.log("errors:", await page.evaluate(() => (window.__notyErrors ?? []).join("; ")));
await browser.close();
