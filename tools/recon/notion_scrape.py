"""Clean-room recon of notion.org.ru (unofficial Russian Notion guide).

Captures screenshots, DOM structure, interactive demo behaviour and templates.
Usage: python tools/recon/notion_scrape.py
Requires: pip install playwright  (uses system Microsoft Edge channel)
"""
from __future__ import annotations

import json
import re
import sys
from pathlib import Path
from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / "docs" / "recon" / "artifacts" / "notion-org-ru"
OUT.mkdir(parents=True, exist_ok=True)
BASE = "https://notion.org.ru"
PAGES = ["/", "/notes/", "/projects/", "/knowledge-base/", "/notion-ai/", "/templates/", "/teams/"]

EXTRACT_JS = r"""
() => {
  const txt = (el) => (el.innerText || el.textContent || '').replace(/\s+/g, ' ').trim();
  const uniq = (arr) => [...new Set(arr.filter(Boolean))];
  const visible = (el) => {
    const r = el.getBoundingClientRect();
    return r.width > 0 && r.height > 0 && getComputedStyle(el).visibility !== 'hidden';
  };
  const headings = [...document.querySelectorAll('h1,h2,h3,h4')].filter(visible).map(e => ({tag: e.tagName, text: txt(e)})).filter(h => h.text);
  const buttons = [...document.querySelectorAll('button,[role=button]')].filter(visible).map(e => ({text: txt(e), aria: e.getAttribute('aria-label'), data: JSON.stringify(e.dataset)})).filter(b => b.text || b.aria);
  const controls = [...document.querySelectorAll('input,select,textarea')].map(e => ({tag: e.tagName, type: e.type, id: e.id, placeholder: e.placeholder, aria: e.getAttribute('aria-label'), options: e.tagName==='SELECT' ? [...e.options].map(o => txt(o)) : undefined}));
  const tables = [...document.querySelectorAll('table')].filter(visible).map(t => ({headers: [...t.querySelectorAll('th')].map(txt), rows: [...t.querySelectorAll('tbody tr')].map(tr => [...tr.querySelectorAll('td')].map(txt)).slice(0, 12), rowCount: t.querySelectorAll('tbody tr').length}));
  const details = [...document.querySelectorAll('details')].map(d => ({summary: txt(d.querySelector('summary')||d), open: d.open}));
  const links = uniq([...document.querySelectorAll('a[href]')].map(a => a.getAttribute('href')));
  const scripts = uniq([...document.querySelectorAll('script[src]')].map(s => s.getAttribute('src')));
  const bodyText = txt(document.body).slice(0, 12000);
  const faq = [...document.querySelectorAll('details')].map(d => txt(d)).slice(0, 15);
  return {lang: document.documentElement.lang, title: document.title,
    description: document.querySelector('meta[name=description]')?.content,
    headings, buttons, controls, tables, details: details.length, faq, links, scripts, bodyText,
    counts: {links: document.querySelectorAll('a').length, buttons: document.querySelectorAll('button').length,
      tables: document.querySelectorAll('table').length, details: document.querySelectorAll('details').length,
      sections: document.querySelectorAll('section').length, videos: document.querySelectorAll('video').length}};
}
"""


def safe_name(s: str) -> str:
    return re.sub(r"[^a-zA-Z0-9_-]", "", s.strip("/").replace("/", "-")) or "home"


def reveal(page) -> None:
    """Scroll through page so IntersectionObserver reveals all .reveal blocks."""
    height = page.evaluate("document.body.scrollHeight")
    y = 0
    while y < height:
        page.evaluate("(y) => window.scrollTo(0, y)", y)
        page.wait_for_timeout(120)
        y += 600
        height = page.evaluate("document.body.scrollHeight")
    page.evaluate("window.scrollTo(0, 0)")
    page.wait_for_timeout(400)


def shot(page, selector: str | None, name: str) -> None:
    try:
        if selector:
            loc = page.locator(selector).first
            loc.scroll_into_view_if_needed(timeout=4000)
            page.wait_for_timeout(350)
            loc.screenshot(path=str(OUT / name))
        else:
            page.screenshot(path=str(OUT / name), full_page=True)
    except Exception as e:  # screenshot is evidence, keep going
        print(f"  shot {name}: {e}")


def main() -> int:
    report = {"source": BASE, "note": "unofficial SEO/educational landing, not the Notion app", "pages": {}, "interactions": {}}
    with sync_playwright() as p:
        browser = p.chromium.launch(channel="msedge", headless=True, args=["--disable-gpu"])
        ctx = browser.new_context(viewport={"width": 1440, "height": 1000}, locale="ru-RU")
        page = ctx.new_page()
        for path in PAGES:
            slug = safe_name(path)
            page.goto(BASE + path, wait_until="domcontentloaded", timeout=45000)
            page.wait_for_timeout(1200)
            reveal(page)
            data = page.evaluate(EXTRACT_JS)
            data["url"] = page.url
            report["pages"][path] = data
            page.screenshot(path=str(OUT / f"{slug}-desktop.png"), full_page=True)
            print(f"captured {path}: {len(data['headings'])} headings, {len(data['buttons'])} buttons")

        inter = report["interactions"]

        # --- projects: list / board / calendar share one dataset --------
        page.goto(BASE + "/projects/", wait_until="domcontentloaded", timeout=45000)
        page.wait_for_timeout(800); reveal(page)
        inter["projects_tabs"] = page.evaluate("() => [...document.querySelectorAll('[data-project-view]')].map(b => b.innerText.trim())")
        inter["projects_views"] = {}
        for view in ["list", "board", "calendar"]:
            page.click(f"[data-project-view={view}]")
            page.wait_for_timeout(400)
            inter["projects_views"][view] = page.evaluate(f"() => (document.querySelector('#project-{view}')?.innerText || '').replace(/\\s+/g,' ').trim()")
            shot(page, ".project-demo", f"projects-view-{view}.png")
        # status change propagates between views
        page.click("[data-project-view=list]")
        page.wait_for_timeout(300)
        page.select_option("#project-list [data-task-status='0']", "Готово")
        page.wait_for_timeout(300)
        page.click("[data-project-view=board]")
        page.wait_for_timeout(300)
        inter["projects_board_after_status_change"] = page.evaluate("() => (document.querySelector('#project-board')?.innerText || '').replace(/\\s+/g,' ').trim()")
        page.click("[data-project-view=list]")
        page.select_option("#project-list [data-task-status='0']", "Запланировано")

        # --- notes: search + category filters ---------------------------
        page.goto(BASE + "/notes/", wait_until="domcontentloaded", timeout=45000)
        page.wait_for_timeout(800); reveal(page)
        inter["notes"] = {}
        inter["notes"]["filters"] = page.evaluate("() => [...document.querySelectorAll('[data-note-filter]')].map(b => b.innerText.trim())")
        page.fill("#note-search", "исследования")
        page.wait_for_timeout(400)
        inter["notes"]["search_исследования"] = page.evaluate("() => ({count: document.querySelector('#note-count')?.innerText, visible: [...document.querySelectorAll('[data-note-category]:not([hidden])')].map(e => e.innerText.replace(/\\s+/g,' ').trim().slice(0,160))})")
        page.fill("#note-search", "письмо")
        page.wait_for_timeout(400)
        inter["notes"]["search_письмо"] = page.evaluate("() => ({count: document.querySelector('#note-count')?.innerText, visible: [...document.querySelectorAll('[data-note-category]:not([hidden])')].map(e => e.innerText.replace(/\\s+/g,' ').trim().slice(0,160))})")
        page.locator("#note-search").scroll_into_view_if_needed()
        page.wait_for_timeout(300)
        page.screenshot(path=str(OUT / "notes-search-query.png"), full_page=False)
        page.fill("#note-search", "")
        page.click("[data-note-filter='Обучение']")
        page.wait_for_timeout(400)
        inter["notes"]["filter_Обучение"] = page.evaluate("() => ({count: document.querySelector('#note-count')?.innerText, visible: [...document.querySelectorAll('[data-note-category]:not([hidden])')].map(e => e.innerText.replace(/\\s+/g,' ').trim().slice(0,120))})")
        page.click("[data-note-filter='Все']")

        # --- knowledge base: section switcher ---------------------------
        page.goto(BASE + "/knowledge-base/", wait_until="domcontentloaded", timeout=45000)
        page.wait_for_timeout(800); reveal(page)
        inter["knowledge_base"] = {}
        for i in range(page.locator("[data-wiki]").count()):
            page.locator("[data-wiki]").nth(i).click()
            page.wait_for_timeout(250)
            inter["knowledge_base"][str(i)] = page.evaluate("() => (document.querySelector('#wiki-document')?.innerText || '').replace(/\\s+/g,' ').trim()")
        shot(page, "#wiki-document", "knowledge-base-document.png")

        # --- Notion AI: local prompt builder ----------------------------
        page.goto(BASE + "/notion-ai/", wait_until="domcontentloaded", timeout=45000)
        page.wait_for_timeout(800); reveal(page)
        inter["ai"] = {}
        inter["ai"]["tasks"] = page.evaluate("() => [...document.querySelectorAll('#prompt-task option')].map(o => o.textContent)")
        inter["ai"]["formats"] = page.evaluate("() => [...document.querySelectorAll('#prompt-format option')].map(o => o.textContent)")
        page.fill("#prompt-source", "отзывы клиентов за март, 120 строк")
        page.click("#prompt-builder button[type=submit], #prompt-builder button:not([type])")
        page.wait_for_timeout(300)
        inter["ai"]["output_example"] = page.evaluate("() => document.querySelector('#prompt-output')?.value")
        inter["ai"]["status"] = page.evaluate("() => document.querySelector('#copy-status')?.innerText")
        shot(page, "#prompt-builder", "notion-ai-prompt-builder.png")

        # --- templates: search / level / category / preview ---------------
        page.goto(BASE + "/templates/", wait_until="domcontentloaded", timeout=45000)
        page.wait_for_timeout(800); reveal(page)
        inter["templates"] = {}
        inter["templates"]["categories"] = page.evaluate("() => [...document.querySelectorAll('[data-template-category]')].map(b => b.innerText.trim())")
        inter["templates"]["levels"] = page.evaluate("() => [...document.querySelectorAll('#template-level option')].map(o => o.textContent)")
        inter["templates"]["all"] = page.evaluate("() => [...document.querySelectorAll('.template-card')].map(c => c.innerText.replace(/\\s+/g,' ').trim())")
        page.fill("#template-search", "план")
        page.wait_for_timeout(300)
        inter["templates"]["search_план"] = page.evaluate("() => ({count: document.querySelector('#template-count')?.innerText, visible: [...document.querySelectorAll('.template-card:not([hidden])')].map(c => c.innerText.replace(/\\s+/g,' ').trim().slice(0,100))})")
        page.fill("#template-search", "")
        page.click("[data-template-category='Учёба']")
        page.select_option("#template-level", label="Расширенный")
        page.wait_for_timeout(300)
        inter["templates"]["study_advanced"] = page.evaluate("() => ({count: document.querySelector('#template-count')?.innerText, visible: [...document.querySelectorAll('.template-card:not([hidden])')].map(c => c.innerText.replace(/\\s+/g,' ').trim().slice(0,100))})")
        page.click("[data-template-category='Все']")
        page.select_option("#template-level", "all")
        page.locator("[data-preview]").first.click()
        page.wait_for_timeout(400)
        inter["templates"]["preview_dialog"] = page.evaluate("() => (document.querySelector('#dialog-body')?.innerText || '').replace(/\\s+/g,' ').trim().slice(0,1200)")
        page.screenshot(path=str(OUT / "templates-preview-dialog.png"), full_page=False)
        shot(page, None, "templates-desktop.png")

        # --- teams: role model ------------------------------------------
        page.goto(BASE + "/teams/", wait_until="domcontentloaded", timeout=45000)
        page.wait_for_timeout(800); reveal(page)
        inter["teams"] = {}
        for i in range(page.locator("[data-role]").count()):
            el = page.locator("[data-role]").nth(i)
            key = el.get_attribute("data-role")
            el.click()
            page.wait_for_timeout(250)
            inter["teams"][key] = page.evaluate("() => ({title: document.querySelector('#role-title')?.innerText, text: document.querySelector('#role-text')?.innerText, rules: [...document.querySelectorAll('#role-rules li')].map(l => l.innerText)})")
            shot(page, "[data-role]", f"teams-role-{key}.png") if False else None

        ctx.close()

        # --- Mobile screenshots ----------------------------------------
        mctx = browser.new_context(viewport={"width": 390, "height": 844}, device_scale_factor=2, is_mobile=True, has_touch=True, locale="ru-RU")
        mp = mctx.new_page()
        for path in ["/", "/projects/", "/notion-ai/"]:
            mp.goto(BASE + path, wait_until="domcontentloaded", timeout=45000)
            mp.wait_for_timeout(1000)
            reveal(mp)
            mp.screenshot(path=str(OUT / f"{safe_name(path)}-mobile.png"), full_page=True)
        mctx.close()
        browser.close()

    (OUT / "recon.json").write_text(json.dumps(report, ensure_ascii=False, indent=2), encoding="utf-8")
    print("wrote", OUT / "recon.json")
    return 0


if __name__ == "__main__":
    sys.exit(main())


