import "./styles.css";
import { open } from "@tauri-apps/plugin-dialog";
import { listen } from "@tauri-apps/api/event";
import {
  api,
  AppInfo,
  basename,
  DatabaseDef,
  dirname,
  escapeHtml,
  ImportReport,
  NoteDoc,
  safeSnippet,
  TemplateInfo,
  TreeNode,
  VaultInfo,
} from "./api";
import { splitFrontmatter } from "./blocks";
import { BlockEditor } from "./editor";
import { DatabaseView } from "./database";
import { GraphView } from "./graph";

function el<T extends HTMLElement>(id: string): T {
  const found = document.getElementById(id);
  if (!found) throw new Error(`Не найден элемент #${id}`);
  return found as T;
}

const mainEl = el("main");
const sidebar = el("sidebar");
const fileTree = el("file-tree");
const dbListEl = el("db-list");
const templateListEl = el("template-list");
const welcomeView = el("welcome-view");
const noteView = el("note-view");
const dbViewEl = el("db-view");
const graphViewEl = el("graph-view");
const contextPanel = el("context-panel");
const noteTitleEl = el("note-title");
const notePathEl = el("note-path");
const propertiesList = el("properties-list");
const backlinksList = el("backlinks-list");
const unlinkedList = el("unlinked-list");
const outgoingList = el("outgoing-list");
const noteTags = el("note-tags");
const backlinksCount = el("backlinks-count");
const statusVault = el("status-vault");
const statusSave = el("status-save");
const statusOffline = el("status-offline");
const statusCounts = el("status-counts");
const vaultNameEl = el("vault-name");
const overlayRoot = el("overlay-root");
const toastRoot = el("toast-root");

let vault: VaultInfo | null = null;
let currentNote: NoteDoc | null = null;
let currentFront: string | null = null;
let currentView: "welcome" | "note" | "db" | "graph" = "welcome";
let dbs: DatabaseDef[] = [];
let templates: TemplateInfo[] = [];
let activeDbId: string | null = null;
let allPaths: string[] = [];
let lastSaveAt = 0;
let appInfo: AppInfo | null = null;

const editor = new BlockEditor(el("editor-root"), {
  onSave: handleEditorSave,
  onStatus: (text) => setSaveStatus(text),
});

const dbView = new DatabaseView(dbViewEl, {
  onOpenNote: (path) => void openNote(path),
  onToast: (message, kind) => toast(message, kind),
  askText: (title, placeholder, initial) => askText(title, placeholder, initial),
  confirm: (message) => confirmDialog(message),
  onDbDeleted: () => {
    activeDbId = null;
    void refreshAll();
    showWelcome();
  },
});

const graphView = new GraphView(el("graph-root"), (path) => void openNote(path));

// ------------------------------------------------------------------ utilities

function toast(message: string, kind: "info" | "error" | "success" = "info"): void {
  const node = document.createElement("div");
  node.className = `toast toast-${kind}`;
  node.textContent = message;
  toastRoot.appendChild(node);
  window.setTimeout(() => node.remove(), 4200);
}

function setSaveStatus(text: string): void {
  statusSave.textContent = text;
}

function showView(view: "welcome" | "note" | "db" | "graph"): void {
  currentView = view;
  welcomeView.classList.toggle("hidden", view !== "welcome");
  noteView.classList.toggle("hidden", view !== "note");
  dbViewEl.classList.toggle("hidden", view !== "db");
  graphViewEl.classList.toggle("hidden", view !== "graph");
  contextPanel.classList.toggle("hidden", view !== "note");
}

function showWelcome(): void {
  showView("welcome");
  sidebar.classList.remove("open");
}

function applyTheme(theme: string): void {
  const resolved = theme === "dark" || (theme === "system" && window.matchMedia("(prefers-color-scheme: dark)").matches) ? "dark" : "light";
  document.documentElement.dataset.theme = resolved;
  localStorage.setItem("noty:theme", theme);
}

function toggleTheme(): void {
  const cur = document.documentElement.dataset.theme === "dark" ? "dark" : "light";
  applyTheme(cur === "dark" ? "light" : "dark");
}

async function updateOnline(): Promise<void> {
  let online = navigator.onLine;
  try {
    // On Android WebView navigator.onLine can stay true in airplane mode; the native check is authoritative.
    const native = await api.networkOnline();
    if (typeof native === "boolean") online = native;
  } catch {
    /* plain browser / command unavailable: fall back to navigator.onLine */
  }
  statusOffline.classList.toggle("hidden", online);
}

function modalShell(titleText: string, className = ""): { modal: HTMLElement; body: HTMLElement; close: () => void } {
  const overlay = overlayRoot;
  const backdrop = document.createElement("div");
  backdrop.className = "overlay-backdrop";
  const modal = document.createElement("div");
  modal.className = `modal ${className}`.trim();
  modal.setAttribute("role", "dialog");
  modal.setAttribute("aria-modal", "true");
  const head = document.createElement("div");
  head.className = "modal-head";
  const h = document.createElement("h2");
  h.textContent = titleText;
  const x = document.createElement("button");
  x.type = "button";
  x.className = "icon-btn";
  x.setAttribute("aria-label", "Закрыть");
  x.textContent = "×";
  head.append(h, x);
  const body = document.createElement("div");
  modal.append(head, body);
  backdrop.appendChild(modal);

  const onKey = (e: KeyboardEvent) => {
    if (e.key === "Escape") {
      e.preventDefault();
      close();
    }
  };
  const close = () => {
    document.removeEventListener("keydown", onKey);
    backdrop.remove();
  };
  x.addEventListener("click", close);
  backdrop.addEventListener("mousedown", (e) => {
    if (e.target === backdrop) close();
  });
  document.addEventListener("keydown", onKey);
  overlay.replaceChildren(backdrop);
  return { modal, body, close };
}

function askText(title: string, placeholder = "", initial = ""): Promise<string | null> {
  return new Promise((resolve) => {
    const { body, close } = modalShell(title);
    let settled = false;
    const finish = (value: string | null) => {
      if (settled) return;
      settled = true;
      close();
      resolve(value);
    };
    const form = document.createElement("form");
    const input = document.createElement("input");
    input.type = "text";
    input.placeholder = placeholder;
    input.value = initial;
    input.setAttribute("aria-label", title);
    const actions = document.createElement("div");
    actions.className = "modal-actions";
    const cancel = document.createElement("button");
    cancel.type = "button";
    cancel.className = "btn btn-ghost";
    cancel.textContent = "Отмена";
    cancel.addEventListener("click", () => finish(null));
    const ok = document.createElement("button");
    ok.type = "submit";
    ok.className = "btn btn-primary";
    ok.textContent = "ОК";
    actions.append(cancel, ok);
    form.append(input, actions);
    form.addEventListener("submit", (e) => {
      e.preventDefault();
      finish(input.value);
    });
    body.appendChild(form);
    window.setTimeout(() => {
      input.focus();
      input.select();
    }, 0);
  });
}

function confirmDialog(message: string): Promise<boolean> {
  return new Promise((resolve) => {
    const { body, close } = modalShell("Подтверждение");
    let settled = false;
    const finish = (value: boolean) => {
      if (settled) return;
      settled = true;
      close();
      resolve(value);
    };
    const p = document.createElement("p");
    p.textContent = message;
    const actions = document.createElement("div");
    actions.className = "modal-actions";
    const cancel = document.createElement("button");
    cancel.type = "button";
    cancel.className = "btn btn-ghost";
    cancel.textContent = "Отмена";
    cancel.addEventListener("click", () => finish(false));
    const ok = document.createElement("button");
    ok.type = "button";
    ok.className = "btn btn-primary";
    ok.textContent = "Подтвердить";
    ok.addEventListener("click", () => finish(true));
    actions.append(cancel, ok);
    body.append(p, actions);
    window.setTimeout(() => cancel.focus(), 0);
  });
}

// ------------------------------------------------------------------ vault & tree

async function openVaultPath(path: string): Promise<void> {
  try {
    const info = await api.vaultOpen(path);
    vault = info;
    localStorage.setItem("noty:lastVault", info.path);
    await refreshAll();
    showWelcome();
    updateStatus();
  } catch (e) {
    toast(`Не удалось открыть хранилище: ${String(e)}`, "error");
    throw e;
  }
}

async function openVaultDialog(): Promise<void> {
  try {
    const selected = await open({ directory: true, multiple: false, title: "Выберите папку-хранилище NotY" });
    if (typeof selected === "string" && selected) {
      await openVaultPath(selected);
      toast(`Хранилище открыто: ${selected}`, "success");
    }
  } catch (e) {
    toast(String(e), "error");
  }
}

async function openDemoVault(): Promise<void> {
  try {
    const info = await api.vaultOpenDemo();
    vault = info;
    localStorage.setItem("noty:lastVault", info.path);
    await refreshAll();
    showWelcome();
    updateStatus();
    toast("Демо-хранилище создано и открыто", "success");
  } catch (e) {
    toast(String(e), "error");
  }
}

function updateStatus(): void {
  if (!vault) {
    statusVault.textContent = "Хранилище не открыто";
    vaultNameEl.textContent = "не открыто";
    statusCounts.textContent = "";
    return;
  }
  vaultNameEl.textContent = vault.name;
  statusVault.textContent = vault.path;
  statusVault.title = vault.path;
  statusCounts.textContent = `${vault.notes} заметок · ${vault.links} связей · ${vault.tags} тегов`;
  document.title = `${vault.name} — NotY`;
}

function flattenTree(nodes: TreeNode[], out: string[] = []): string[] {
  for (const n of nodes) {
    if (n.is_dir) flattenTree(n.children, out);
    else out.push(n.path);
  }
  return out;
}

function renderTree(nodes: TreeNode[]): void {
  allPaths = flattenTree(nodes);
  if (nodes.length === 0) {
    fileTree.innerHTML = `<div class="tree-empty">Заметок пока нет. Создайте первую.</div>`;
    return;
  }
  const openDirs = new Set<string>();
  const collectOpen = (parent: Element | null) => {
    parent?.querySelectorAll<HTMLDetailsElement>("details.tree-dir[open]").forEach((d) => openDirs.add(d.dataset.path ?? ""));
  };
  collectOpen(fileTree);
  const build = (list: TreeNode[]): HTMLUListElement => {
    const ul = document.createElement("ul");
    for (const node of list) {
      const li = document.createElement("li");
      if (node.is_dir) {
        const details = document.createElement("details");
        details.className = "tree-dir";
        details.dataset.path = node.path;
        if (openDirs.has(node.path) || (currentPathSafe() && currentPathSafe().startsWith(`${node.path}/`))) details.open = true;
        const summary = document.createElement("summary");
        summary.textContent = node.name;
        details.appendChild(summary);
        details.appendChild(build(node.children));
        li.appendChild(details);
      } else {
        const b = document.createElement("button");
        b.type = "button";
        b.className = `tree-file${currentNote?.path === node.path ? " active" : ""}`;
        b.dataset.path = node.path;
        b.textContent = node.name.replace(/\.md$/i, "");
        b.title = node.path;
        b.addEventListener("click", () => void openNote(node.path));
        li.appendChild(b);
      }
      ul.appendChild(li);
    }
    return ul;
  };
  fileTree.replaceChildren(build(nodes));
}

function currentPathSafe(): string {
  return currentNote?.path ?? "";
}

function renderDbNav(): void {
  dbListEl.replaceChildren();
  if (dbs.length === 0) {
    const empty = document.createElement("div");
    empty.className = "sidebar-empty";
    empty.textContent = "Нет баз. Нажмите +, чтобы создать.";
    dbListEl.appendChild(empty);
    return;
  }
  for (const db of dbs) {
    const b = document.createElement("button");
    b.type = "button";
    b.className = `db-nav-item${currentView === "db" && activeDbId === db.id ? " active" : ""}`;
    b.textContent = db.name;
    b.addEventListener("click", () => void openDb(db.id));
    dbListEl.appendChild(b);
  }
}

function renderTemplates(): void {
  templateListEl.replaceChildren();
  if (templates.length === 0) {
    const empty = document.createElement("div");
    empty.className = "sidebar-empty";
    empty.textContent = "Шаблонов нет";
    templateListEl.appendChild(empty);
    return;
  }
  for (const t of templates) {
    const b = document.createElement("button");
    b.type = "button";
    b.className = "template-chip";
    b.textContent = t.name;
    b.title = `Создать заметку из шаблона ${t.name}`;
    b.addEventListener("click", () => void createFromTemplate(t));
    templateListEl.appendChild(b);
  }
}

async function refreshAll(): Promise<void> {
  if (!vault) return;
  try {
    const [tree, dbList, tpl] = await Promise.all([api.vaultTree(), api.dbList(), api.templatesList()]);
    dbs = dbList;
    templates = tpl;
    renderTree(tree);
    renderDbNav();
    renderTemplates();
  } catch (e) {
    toast(`Ошибка обновления: ${String(e)}`, "error");
  }
}

// ------------------------------------------------------------------ notes

async function openNote(path: string): Promise<void> {
  try {
    await editor.flush().catch(() => undefined);
    const doc = await api.noteRead(path);
    currentNote = doc;
    activeDbId = null;
    renderDbNav();
    noteTitleEl.textContent = doc.title;
    notePathEl.textContent = doc.path;
    const { front, body } = splitFrontmatter(doc.content);
    currentFront = front;
    editor.load(body);
    setSaveStatus("");
    renderContext(doc);
    showView("note");
    sidebar.classList.remove("open");
    await refreshTreeQuiet();
    mainEl.scrollTop = 0;
  } catch (e) {
    toast(`Не удалось открыть заметку: ${String(e)}`, "error");
  }
}

async function refreshTreeQuiet(): Promise<void> {
  try {
    const tree = await api.vaultTree();
    renderTree(tree);
  } catch {
    /* ignore */
  }
}

async function handleEditorSave(markdown: string): Promise<void> {
  if (!currentNote || currentView !== "note") return;
  const path = currentNote.path;
  const content = (currentFront ? `${currentFront}\n` : "") + markdown;
  try {
    const saved = await api.noteSave(path, content);
    lastSaveAt = Date.now();
    currentNote = saved;
    noteTitleEl.textContent = saved.title;
    renderContext(saved);
    const now = new Date();
    setSaveStatus(`Сохранено ${now.toLocaleTimeString("ru-RU", { hour: "2-digit", minute: "2-digit", second: "2-digit" })}`);
    await refreshTreeQuiet();
    updateStatusCountsQuietly();
  } catch (e) {
    setSaveStatus("Ошибка сохранения");
    toast(`Не удалось сохранить: ${String(e)}`, "error");
  }
}

async function updateStatusCountsQuietly(): Promise<void> {
  try {
    vault = await api.vaultInfo();
    updateStatus();
  } catch {
    /* ignore */
  }
}

async function newNote(templatePath: string | null = null): Promise<void> {
  if (!vault) {
    toast("Сначала откройте хранилище", "error");
    return;
  }
  const title = await askText("Название новой заметки", "Например, Идеи для проекта");
  if (title === null) return;
  try {
    const doc = await api.noteCreate(title, templatePath);
    await refreshAll();
    await openNote(doc.path);
    setSaveStatus("Создано");
  } catch (e) {
    toast(String(e), "error");
  }
}

async function createFromTemplate(t: TemplateInfo): Promise<void> {
  await newNote(t.path);
}

async function openDaily(): Promise<void> {
  if (!vault) {
    toast("Сначала откройте хранилище", "error");
    return;
  }
  try {
    await editor.flush().catch(() => undefined);
    const doc = await api.dailyNote(null);
    await refreshAll();
    await openNote(doc.path);
  } catch (e) {
    toast(String(e), "error");
  }
}

async function renameCurrentNote(): Promise<void> {
  if (!currentNote) return;
  const currentBase = basename(currentNote.path).replace(/\.md$/i, "");
  const name = await askText("Новое имя файла (без .md)", currentBase, currentBase);
  if (name === null || !name.trim()) return;
  const dir = dirname(currentNote.path);
  const clean = name.trim().replace(/[\\/:*?"<>|]/g, "-");
  const target = `${dir ? `${dir}/` : ""}${clean}${clean.toLowerCase().endsWith(".md") ? "" : ".md"}`;
  try {
    const renamed = await api.noteRename(currentNote.path, target);
    await refreshAll();
    await openNote(renamed);
    toast("Заметка переименована", "success");
  } catch (e) {
    toast(String(e), "error");
  }
}

async function deleteCurrentNote(): Promise<void> {
  if (!currentNote) return;
  const ok = await confirmDialog(`Удалить заметку «${currentNote.title}»? Файл ${currentNote.path} будет удалён с диска.`);
  if (!ok) return;
  try {
    await api.noteDelete(currentNote.path);
    currentNote = null;
    await refreshAll();
    showWelcome();
    updateStatus();
    toast("Заметка удалена", "success");
  } catch (e) {
    toast(String(e), "error");
  }
}

function resolveNoteTarget(target: string): string | null {
  const norm = target.trim().replace(/\\/g, "/").replace(/^\.\//, "").replace(/\.md$/i, "").toLowerCase();
  for (const p of allPaths) {
    const withoutExt = p.replace(/\.md$/i, "").toLowerCase();
    const stem = withoutExt.split("/").pop() ?? withoutExt;
    if (withoutExt === norm || stem === norm) return p;
  }
  return null;
}

function renderContext(doc: NoteDoc): void {
  propertiesList.replaceChildren();
  if (doc.frontmatter && typeof doc.frontmatter === "object" && !Array.isArray(doc.frontmatter)) {
    const entries = Object.entries(doc.frontmatter);
    if (entries.length === 0) {
      propertiesList.innerHTML = `<span class="list-empty">Свойств нет</span>`;
    }
    for (const [k, v] of entries) {
      const line = document.createElement("div");
      line.className = "prop-line";
      const key = document.createElement("span");
      key.className = "prop-key";
      key.textContent = `${k}:`;
      const val = document.createElement("span");
      val.className = "prop-val";
      val.textContent = Array.isArray(v) ? v.join(", ") : typeof v === "object" && v !== null ? JSON.stringify(v) : String(v ?? "");
      line.append(key, val);
      propertiesList.appendChild(line);
    }
  } else {
    propertiesList.innerHTML = `<span class="list-empty">Свойств нет</span>`;
  }

  const makeLinkList = (container: HTMLElement, items: { path: string; title: string; context?: string }[], emptyText: string) => {
    container.replaceChildren();
    if (items.length === 0) {
      container.innerHTML = `<span class="list-empty">${escapeHtml(emptyText)}</span>`;
      return;
    }
    for (const item of items) {
      const b = document.createElement("button");
      b.type = "button";
      b.className = "link-item";
      const t = document.createElement("span");
      t.className = "link-item-title";
      t.textContent = item.title;
      b.appendChild(t);
      if (item.context) {
        const c = document.createElement("span");
        c.className = "link-item-context";
        c.textContent = item.context;
        b.appendChild(c);
      }
      b.addEventListener("click", () => void openNote(item.path));
      container.appendChild(b);
    }
  };
  makeLinkList(backlinksList, doc.backlinks.backlinks.map((l) => ({ path: l.path, title: l.title, context: l.context })), "Пока никто не ссылается");
  backlinksCount.textContent = String(doc.backlinks.backlinks.length);
  makeLinkList(unlinkedList, doc.backlinks.unlinked.map((l) => ({ path: l.path, title: l.title, context: l.context })), "Нет");
  // outgoing links: resolved ones clickable, unresolved listed as chips
  outgoingList.replaceChildren();
  if (doc.links.length === 0) {
    outgoingList.innerHTML = `<span class="list-empty">Ссылок нет</span>`;
  }
  for (const link of doc.links) {
    const resolved = resolveNoteTarget(link.target);
    if (resolved) {
      const b = document.createElement("button");
      b.type = "button";
      b.className = "link-item";
      const t = document.createElement("span");
      t.className = "link-item-title";
      t.textContent = link.alias || link.target;
      const c = document.createElement("span");
      c.className = "link-item-context";
      c.textContent = link.anchor ? `${link.target}#${link.anchor}` : link.target;
      b.append(t, c);
      b.addEventListener("click", () => void openNote(resolved));
      outgoingList.appendChild(b);
    } else {
      const chip = document.createElement("span");
      chip.className = "chip";
      chip.textContent = `${link.target} (не создана)`;
      outgoingList.appendChild(chip);
    }
  }
  noteTags.replaceChildren();
  if (doc.tags.length === 0) {
    noteTags.innerHTML = `<span class="list-empty">Тегов нет</span>`;
  }
  for (const tag of doc.tags) {
    const c = document.createElement("span");
    c.className = "chip chip-tag";
    c.textContent = `#${tag}`;
    noteTags.appendChild(c);
  }
}

// ------------------------------------------------------------------ databases & graph

async function openDb(id: string): Promise<void> {
  await editor.flush().catch(() => undefined);
  activeDbId = id;
  currentNote = null;
  renderDbNav();
  showView("db");
  sidebar.classList.remove("open");
  await dbView.open(id);
}

async function createDb(): Promise<void> {
  if (!vault) {
    toast("Сначала откройте хранилище", "error");
    return;
  }
  const name = await askText("Название новой базы данных", "Например, Задачи");
  if (name === null || !name.trim()) return;
  try {
    const db = await api.dbCreate(name.trim());
    await refreshAll();
    await openDb(db.id);
    toast(`База «${db.name}» создана`, "success");
  } catch (e) {
    toast(String(e), "error");
  }
}

async function showGraph(center: string | null): Promise<void> {
  await editor.flush().catch(() => undefined);
  showView("graph");
  sidebar.classList.remove("open");
  await graphView.load(center);
}

// ------------------------------------------------------------------ palette & search

function openPalette(mode: "all" | "notes"): void {
  const { body, close } = modalShell(mode === "notes" ? "Быстрый переход" : "Поиск и команды", "palette-modal");
  const input = document.createElement("input");
  input.type = "search";
  input.className = "palette-input";
  input.placeholder = mode === "notes" ? "Имя заметки или алиас…" : "Поиск по заметкам или команда… (AND, OR, NOT, \"фраза\", path:, tag:, title:)";
  input.setAttribute("aria-label", "Поиск");
  const results = document.createElement("div");
  results.className = "palette-results";
  results.setAttribute("role", "listbox");
  const hint = document.createElement("div");
  hint.className = "list-empty";
  hint.style.padding = "6px 8px";
  hint.textContent = "Начните вводить запрос. ↑/↓ — выбор, Enter — открыть, Esc — закрыть.";
  body.append(input, results, hint);

  const commands: { title: string; sub: string; run: () => void }[] = [
    { title: "Новая заметка", sub: "Создать .md в корне хранилища", run: () => void newNote() },
    { title: "Дневная заметка", sub: "Открыть или создать заметку на сегодня", run: () => void openDaily() },
    { title: "Граф связей", sub: "Открыть весь граф", run: () => void showGraph(null) },
    { title: "Локальный граф", sub: "Связи текущей заметки", run: () => void showGraph(currentNote?.path ?? null) },
    { title: "Импорт Obsidian vault", sub: "Скопировать папку с Markdown в хранилище", run: () => void importObsidianDialog() },
    { title: "Импорт Notion ZIP", sub: "Markdown, HTML, CSV и вложения", run: () => void importNotionDialog() },
    { title: "AI-ассистент", sub: "Сводка, черновик, Q&A по хранилищу (по согласию)", run: () => openAiPanel() },
    { title: "Настройки", sub: "AI-провайдер, ключ, тема, приватность", run: () => void openSettings() },
    { title: "Переключить тему", sub: "Светлая / тёмная", run: () => toggleTheme() },
  ];

  interface Item {
    node: HTMLElement;
    run: () => void;
  }
  let items: Item[] = [];
  let selected = 0;
  let timer: number | null = null;
  let searchSeq = 0;

  const paintSelection = () => {
    items.forEach((it, idx) => it.node.classList.toggle("selected", idx === selected));
    items[selected]?.node.scrollIntoView({ block: "nearest" });
  };

  const renderItems = (groups: { label: string; entries: { title: string; html?: string; run: () => void }[] }[]) => {
    results.replaceChildren();
    items = [];
    selected = 0;
    for (const g of groups) {
      if (g.entries.length === 0) continue;
      const gl = document.createElement("div");
      gl.className = "palette-group";
      gl.textContent = g.label;
      results.appendChild(gl);
      for (const e of g.entries) {
        const b = document.createElement("button");
        b.type = "button";
        b.className = "palette-item";
        b.setAttribute("role", "option");
        const t = document.createElement("span");
        t.className = "palette-item-title";
        t.innerHTML = e.html ?? escapeHtml(e.title);
        b.appendChild(t);
        if (e.html) {
          const s = document.createElement("span");
          s.className = "palette-item-sub";
          s.textContent = e.title;
          b.appendChild(s);
        }
        const run = () => {
          close();
          e.run();
        };
        b.addEventListener("click", run);
        results.appendChild(b);
        items.push({ node: b, run });
      }
    }
    paintSelection();
  };

  const showCommands = (query: string) => {
    const q = query.trim().toLowerCase();
    const cmds = commands.filter((c) => !q || c.title.toLowerCase().includes(q) || c.sub.toLowerCase().includes(q));
    renderItems([{ label: "Команды", entries: cmds.map((c) => ({ title: c.title, run: c.run, html: `${escapeHtml(c.title)}<span class="palette-item-sub"> — ${escapeHtml(c.sub)}</span>` })) }]);
  };

  const update = async () => {
    const query = input.value.trim();
    if (mode === "notes") {
      if (!query) {
        hint.textContent = "Введите имя заметки. Поиск идёт по заголовкам, алиасам, путям и тексту.";
        renderItems([]);
        return;
      }
    } else if (!query) {
      hint.textContent = "Введите запрос для поиска по заметкам или выберите команду.";
      showCommands("");
      return;
    }
    const seq = ++searchSeq;
    if (mode === "all" && !query.startsWith('"') && !/[:*]/.test(query) && query.length < 3) {
      showCommands(query);
    }
    try {
      const hits = await api.search(query);
      if (seq !== searchSeq) return;
      const noteEntries = hits.map((h) => ({
        title: `${h.title} — ${h.path}`,
        html: escapeHtml(h.title),
        sub: h.snippet,
        run: () => void openNote(h.path),
      }));
      // include snippet via custom sub rendering
      const groups: { label: string; entries: { title: string; html?: string; run: () => void }[] }[] = [];
      if (mode === "all") {
        const q = query.toLowerCase();
        const cmds = commands.filter((c) => c.title.toLowerCase().includes(q) || c.sub.toLowerCase().includes(q));
        if (cmds.length) {
          groups.push({ label: "Команды", entries: cmds.map((c) => ({ title: c.title, run: c.run, html: `${escapeHtml(c.title)}<span class="palette-item-sub"> — ${escapeHtml(c.sub)}</span>` })) });
        }
      }
      renderItems(groups);
      // notes rendered manually to allow FTS snippets with <mark>
      if (noteEntries.length) {
        const gl = document.createElement("div");
        gl.className = "palette-group";
        gl.textContent = "Заметки";
        results.appendChild(gl);
        for (const n of noteEntries) {
          const b = document.createElement("button");
          b.type = "button";
          b.className = "palette-item";
          b.setAttribute("role", "option");
          const t = document.createElement("span");
          t.className = "palette-item-title";
          t.textContent = n.title.split(" — ")[0];
          const sub = document.createElement("span");
          sub.className = "palette-item-sub";
          sub.innerHTML = `${safeSnippet(hits.find((h) => `${h.title} — ${h.path}` === n.title)?.snippet ?? "")}`;
          b.append(t, sub);
          b.addEventListener("click", () => {
            close();
            void openNote(hits.find((h) => `${h.title} — ${h.path}` === n.title)?.path ?? "");
          });
          results.appendChild(b);
          items.push({ node: b, run: () => void openNote(hits.find((h) => `${h.title} — ${h.path}` === n.title)?.path ?? "") });
        }
        paintSelection();
        hint.textContent = hits.length ? `Найдено: ${hits.length}` : "Ничего не найдено. Попробуйте изменить запрос.";
      } else if (groups.length === 0) {
        hint.textContent = "Ничего не найдено.";
      } else {
        hint.textContent = "↑/↓ — выбор, Enter — открыть.";
      }
    } catch (e) {
      hint.textContent = `Ошибка поиска: ${String(e)}`;
    }
  };

  input.addEventListener("input", () => {
    if (timer !== null) window.clearTimeout(timer);
    searchSeq += 1;
    items = [];
    selected = 0;
    results.replaceChildren();
    hint.textContent = "Поиск…";
    timer = window.setTimeout(() => void update(), 160);
  });
  input.addEventListener("keydown", (e) => {
    if (e.key === "ArrowDown") {
      e.preventDefault();
      if (items.length) {
        selected = (selected + 1) % items.length;
        paintSelection();
      }
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      if (items.length) {
        selected = (selected - 1 + items.length) % items.length;
        paintSelection();
      }
    } else if (e.key === "Enter") {
      e.preventDefault();
      items[selected]?.run();
    }
  });
  window.setTimeout(() => input.focus(), 0);
  void update();
}

// ------------------------------------------------------------------ import/export

function showReport(title: string, report: ImportReport): void {
  const { body } = modalShell(title);
  const p = document.createElement("p");
  p.textContent = `Источник: ${report.source}`;
  const ul = document.createElement("ul");
  ul.className = "report-list";
  const lines = [
    `Импортировано заметок: ${report.imported_notes}`,
    `Импортировано вложений: ${report.imported_assets}`,
    `Создано баз данных: ${report.databases}`,
    `Пропущено: ${report.skipped}`,
  ];
  for (const l of lines) {
    const li = document.createElement("li");
    li.textContent = l;
    ul.appendChild(li);
  }
  body.append(p, ul);
  if (report.warnings.length) {
    const w = document.createElement("p");
    w.className = "form-error";
    w.textContent = `Предупреждения (${report.warnings.length}):`;
    body.appendChild(w);
    const wl = document.createElement("ul");
    wl.className = "report-list";
    for (const line of report.warnings.slice(0, 12)) {
      const li = document.createElement("li");
      li.textContent = line;
      wl.appendChild(li);
    }
    body.appendChild(wl);
  }
}

async function importObsidianDialog(): Promise<void> {
  if (!vault) return toast("Сначала откройте хранилище", "error");
  try {
    const selected = await open({ directory: true, multiple: false, title: "Выберите папку Obsidian vault для импорта" });
    if (typeof selected !== "string" || !selected) return;
    toast("Импорт Obsidian…");
    const report = await api.importObsidian(selected);
    await refreshAll();
    updateStatusCountsQuietly();
    showReport("Импорт Obsidian завершён", report);
  } catch (e) {
    toast(`Ошибка импорта: ${String(e)}`, "error");
  }
}

async function importNotionDialog(): Promise<void> {
  if (!vault) return toast("Сначала откройте хранилище", "error");
  try {
    const selected = await open({ multiple: false, title: "Выберите ZIP-экспорт Notion", filters: [{ name: "ZIP", extensions: ["zip"] }] });
    if (typeof selected !== "string" || !selected) return;
    toast("Импорт Notion…");
    const report = await api.importNotion(selected);
    await refreshAll();
    updateStatusCountsQuietly();
    showReport("Импорт Notion завершён", report);
  } catch (e) {
    toast(`Ошибка импорта: ${String(e)}`, "error");
  }
}

// ------------------------------------------------------------------ AI panel

function openAiPanel(): void {
  if (!vault) {
    toast("Сначала откройте хранилище", "error");
    return;
  }
  const { body, close } = modalShell("AI-ассистент", "modal-wide");
  const note = currentNote;
  const notePath = note?.path ?? null;
  const meta = document.createElement("p");
  meta.className = "privacy-note";
  meta.textContent =
    "Запрос уходит провайдеру только после вашего подтверждения в блоке ниже. Ключ хранится в системном хранилище ключей. Телеметрии нет, история запросов не сохраняется.";
  body.appendChild(meta);

  const form = document.createElement("form");
  const modeLabel = document.createElement("label");
  modeLabel.className = "field-label";
  modeLabel.textContent = "Режим";
  const modeSelect = document.createElement("select");
  const modes: { value: string; label: string }[] = [
    { value: "qa", label: "Вопрос по хранилищу (Q&A)" },
    { value: "summarize", label: "Сводка текущей заметки" },
    { value: "draft", label: "Черновик текста" },
  ];
  for (const m of modes) {
    const o = document.createElement("option");
    o.value = m.value;
    o.textContent = m.label;
    modeSelect.appendChild(o);
  }
  const promptLabel = document.createElement("label");
  promptLabel.className = "field-label";
  promptLabel.textContent = "Запрос";
  const promptInput = document.createElement("textarea");
  promptInput.rows = 3;
  promptInput.placeholder = "Например: какие сроки и решения есть по проекту запуска?";
  const prepare = document.createElement("button");
  prepare.type = "submit";
  prepare.className = "btn btn-primary";
  prepare.textContent = "Подготовить запрос";
  const actions = document.createElement("div");
  actions.className = "modal-actions";
  actions.appendChild(prepare);
  form.append(modeLabel, modeSelect, promptLabel, promptInput, actions);
  body.appendChild(form);
  const resultArea = document.createElement("div");
  body.appendChild(resultArea);
  if (note && (modeSelect.value === "summarize" || modeSelect.value === "draft")) {
    promptInput.value = modeSelect.value === "summarize" ? "Сделай краткую сводку этой заметки" : "Помоги улучшить формулировки";
  }
  modeSelect.addEventListener("change", () => {
    promptLabel.textContent = modeSelect.value === "qa" ? "Вопрос" : "Пожелания к тексту";
    if (modeSelect.value === "summarize" && !promptInput.value.trim()) promptInput.value = "Сделай краткую сводку этой заметки";
  });

  form.addEventListener("submit", (e) => {
    e.preventDefault();
    void (async () => {
      const mode = modeSelect.value;
      const prompt = promptInput.value.trim();
      if (mode === "qa" && !prompt) {
        toast("Введите вопрос", "error");
        return;
      }
      resultArea.replaceChildren();
      const loading = document.createElement("p");
      loading.textContent = "Подготовка контекста (локально)…";
      resultArea.appendChild(loading);
      try {
        const ctx = await api.aiContext(mode, prompt || "Сводка заметки", notePath);
        resultArea.replaceChildren();
        const box = document.createElement("div");
        box.className = "consent-box";
        const title = document.createElement("div");
        title.innerHTML = `<strong>Подтверждение отправки</strong>`;
        box.appendChild(title);
        const info = document.createElement("p");
        info.style.margin = "4px 0";
        info.textContent = `Провайдер: ${ctx.provider} · модель: ${ctx.model}. Будет отправлено фрагментов: ${ctx.chunks.length}.`;
        box.appendChild(info);
        if (!ctx.configured) {
          const warn = document.createElement("p");
          warn.className = "form-error";
          warn.textContent = "AI не настроен: добавьте API-ключ (OpenAI-совместимый провайдер) или выберите локальный Ollama в настройках.";
          box.appendChild(warn);
          const settingsBtn = document.createElement("button");
          settingsBtn.type = "button";
          settingsBtn.className = "btn btn-secondary btn-sm";
          settingsBtn.textContent = "Открыть настройки";
          settingsBtn.addEventListener("click", () => {
            close();
            void openSettings();
          });
          box.appendChild(settingsBtn);
        }
        if (ctx.chunks.length === 0) {
          const none = document.createElement("p");
          none.textContent = "Источников не найдено: добавьте ключевые слова в запрос или откройте заметку для сводки.";
          box.appendChild(none);
        } else {
          const ul = document.createElement("ul");
          for (const c of ctx.chunks) {
            const li = document.createElement("li");
            li.textContent = `${c.title} (${c.path}) — ${c.text.length} символов`;
            ul.appendChild(li);
          }
          box.appendChild(ul);
        }
        const send = document.createElement("button");
        send.type = "button";
        send.className = "btn btn-primary";
        send.textContent = "Отправить";
        send.disabled = !ctx.configured || ctx.chunks.length === 0;
        const cancel = document.createElement("button");
        cancel.type = "button";
        cancel.className = "btn btn-ghost";
        cancel.textContent = "Отмена";
        cancel.addEventListener("click", () => box.remove());
        const row = document.createElement("div");
        row.className = "modal-actions";
        row.style.justifyContent = "flex-start";
        row.append(send, cancel);
        box.appendChild(row);
        resultArea.appendChild(box);

        send.addEventListener("click", () => {
          void (async () => {
            send.disabled = true;
            cancel.disabled = true;
            send.textContent = "Отправка…";
            try {
              const answer = await api.aiGenerate(mode, prompt || "Сводка заметки", notePath);
              box.remove();
              const ansTitle = document.createElement("div");
              ansTitle.className = "field-label";
              ansTitle.textContent = "Ответ";
              const ans = document.createElement("div");
              ans.className = "ai-answer";
              ans.textContent = answer.answer;
              const srcTitle = document.createElement("div");
              srcTitle.className = "field-label";
              srcTitle.textContent = "Источники";
              const src = document.createElement("div");
              src.className = "ai-sources";
              for (const s of answer.sources) {
                const b = document.createElement("button");
                b.type = "button";
                b.className = "link-btn";
                b.textContent = `${s.title} (${s.path})`;
                b.addEventListener("click", () => {
                  close();
                  void openNote(s.path);
                });
                src.appendChild(b);
              }
              resultArea.append(ansTitle, ans, srcTitle, src);
            } catch (err) {
              send.disabled = false;
              cancel.disabled = false;
              send.textContent = "Отправить";
              const errBox = document.createElement("p");
              errBox.className = "form-error";
              errBox.textContent = String(err);
              box.appendChild(errBox);
            }
          })();
        });
      } catch (err) {
        resultArea.replaceChildren();
        const errBox = document.createElement("p");
        errBox.className = "form-error";
        errBox.textContent = String(err);
        resultArea.appendChild(errBox);
      }
    })();
  });
}

// ------------------------------------------------------------------ settings

async function openSettings(): Promise<void> {
  if (!vault) {
    toast("Сначала откройте хранилище", "error");
    return;
  }
  let cfg;
  try {
    cfg = await api.aiConfigGet();
    appInfo = await api.appInfo();
  } catch (e) {
    toast(String(e), "error");
    return;
  }
  const { body, close } = modalShell("Настройки", "modal-wide");
  const aiBox = document.createElement("section");
  aiBox.innerHTML = `<h3 style="margin:0 0 4px;font-size:15px">AI-провайдер</h3>`;
  const form = document.createElement("form");
  const providerLabel = document.createElement("label");
  providerLabel.className = "field-label";
  providerLabel.textContent = "Провайдер";
  const provider = document.createElement("select");
  for (const p of [
    { value: "openai", label: "OpenAI-совместимый API (BYO key)" },
    { value: "ollama", label: "Локальный Ollama" },
  ]) {
    const o = document.createElement("option");
    o.value = p.value;
    o.textContent = p.label;
    provider.appendChild(o);
  }
  provider.value = cfg.provider;
  const urlLabel = document.createElement("label");
  urlLabel.className = "field-label";
  urlLabel.textContent = "Base URL";
  const url = document.createElement("input");
  url.type = "text";
  url.value = cfg.base_url;
  url.placeholder = "https://api.openai.com/v1 или http://localhost:11434";
  const modelLabel = document.createElement("label");
  modelLabel.className = "field-label";
  modelLabel.textContent = "Модель";
  const model = document.createElement("input");
  model.type = "text";
  model.value = cfg.model;
  const keyLabel = document.createElement("label");
  keyLabel.className = "field-label";
  keyLabel.textContent = cfg.has_key ? `API-ключ (сохранён: ${cfg.key_source ?? "keychain"}; введите новый, чтобы заменить)` : "API-ключ (хранится в системном хранилище ключей)";
  const key = document.createElement("input");
  key.type = "password";
  key.autocomplete = "off";
  key.placeholder = cfg.has_key ? "•••••••• (ключ сохранён)" : "sk-…";
  const clearRow = document.createElement("label");
  clearRow.style.display = "flex";
  clearRow.style.gap = "6px";
  clearRow.style.alignItems = "center";
  clearRow.style.marginTop = "8px";
  clearRow.style.fontSize = "13px";
  const clearKey = document.createElement("input");
  clearKey.type = "checkbox";
  clearRow.append(clearKey, document.createTextNode("Удалить сохранённый ключ"));
  const hint = document.createElement("p");
  hint.className = "privacy-note";
  hint.textContent =
    cfg.provider === "ollama"
      ? "Ollama работает локально: запросы идут на указанный localhost-адрес. Ключ не требуется."
      : "Ключ не записывается в файлы хранилища и не попадает в логи. Запросы выполняются только по кнопке «Отправить» после подтверждения.";
  const save = document.createElement("button");
  save.type = "submit";
  save.className = "btn btn-primary";
  save.textContent = "Сохранить AI-настройки";
  form.append(providerLabel, provider, urlLabel, url, modelLabel, model, keyLabel, key, clearRow, hint, save);
  aiBox.appendChild(form);

  const themeBox = document.createElement("section");
  themeBox.style.marginTop = "18px";
  themeBox.innerHTML = `<h3 style="margin:0 0 4px;font-size:15px">Оформление</h3>`;
  const themeLabel = document.createElement("label");
  themeLabel.className = "field-label";
  themeLabel.textContent = "Тема";
  const theme = document.createElement("select");
  for (const t of [
    { value: "system", label: "Как в системе" },
    { value: "light", label: "Светлая" },
    { value: "dark", label: "Тёмная" },
  ]) {
    const o = document.createElement("option");
    o.value = t.value;
    o.textContent = t.label;
    theme.appendChild(o);
  }
  theme.value = localStorage.getItem("noty:theme") ?? "system";
  theme.addEventListener("change", () => applyTheme(theme.value));
  themeBox.append(themeLabel, theme);

  const about = document.createElement("p");
  about.className = "privacy-note";
  about.style.marginTop = "18px";
  about.textContent = `NotY ${appInfo?.version ?? "0.1.0"} · телеметрия: нет · сеть: только по явному действию (AI). Ключи: ${cfg.has_key ? cfg.key_source ?? "keychain" : "не заданы"}.`;

  body.append(aiBox, themeBox, about);

  form.addEventListener("submit", (e) => {
    e.preventDefault();
    void (async () => {
      try {
        const view = await api.aiConfigSet(
          { provider: provider.value, base_url: url.value.trim(), model: model.value.trim() },
          key.value.trim() || null,
          clearKey.checked,
        );
        toast(`AI-настройки сохранены (${view.provider}, ключ: ${view.has_key ? "есть" : "нет"})`, "success");
        close();
      } catch (err) {
        toast(String(err), "error");
      }
    })();
  });
}

// ------------------------------------------------------------------ events

async function onVaultChanged(): Promise<void> {
  if (!vault) return;
  if (Date.now() - lastSaveAt < 1500) return;
  try {
    vault = await api.vaultSync();
    updateStatus();
    await refreshAll();
    if (currentNote) {
      const fresh = await api.backlinks(currentNote.path);
      currentNote = { ...currentNote, backlinks: fresh };
      renderContext(currentNote);
    }
  } catch {
    /* ignore transient watcher errors */
  }
}

function bindEvents(): void {
  el("btn-open-vault").addEventListener("click", () => void openVaultDialog());
  el("btn-welcome-open").addEventListener("click", () => void openVaultDialog());
  el("btn-welcome-demo").addEventListener("click", () => void openDemoVault());
  el("btn-menu").addEventListener("click", () => sidebar.classList.toggle("open"));
  el("btn-search").addEventListener("click", () => openPalette("all"));
  el("btn-daily").addEventListener("click", () => void openDaily());
  el("btn-new-note").addEventListener("click", () => void newNote());
  el("btn-sidebar-new").addEventListener("click", () => void newNote());
  el("btn-new-db").addEventListener("click", () => void createDb());
  el("btn-ai").addEventListener("click", () => openAiPanel());
  el("btn-theme").addEventListener("click", () => toggleTheme());
  el("btn-settings").addEventListener("click", () => void openSettings());
  el("btn-graph").addEventListener("click", () => void showGraph(null));
  el("btn-import").addEventListener("click", () => void importObsidianDialog());
  el("btn-local-graph").addEventListener("click", () => void showGraph(currentNote?.path ?? null));
  el("btn-rename-note").addEventListener("click", () => void renameCurrentNote());
  el("btn-delete-note").addEventListener("click", () => void deleteCurrentNote());
  el("btn-graph-all").addEventListener("click", () => void showGraph(null));
  el("btn-graph-local").addEventListener("click", () => void showGraph(currentNote?.path ?? null));

  document.querySelectorAll<HTMLButtonElement>(".bottom-nav-btn").forEach((b) => {
    b.addEventListener("click", () => {
      const action = b.dataset.mobile;
      if (action === "files") sidebar.classList.toggle("open");
      else if (action === "search") openPalette("all");
      else if (action === "daily") void openDaily();
      else if (action === "ai") openAiPanel();
      else if (action === "more") openMoreMenu();
    });
  });

  window.addEventListener("online", updateOnline);
  window.addEventListener("offline", updateOnline);
  window.matchMedia("(prefers-color-scheme: dark)").addEventListener("change", () => {
    if ((localStorage.getItem("noty:theme") ?? "system") === "system") applyTheme("system");
  });
  window.addEventListener("keydown", (e) => {
    const mod = e.ctrlKey || e.metaKey;
    if (!mod) return;
    const k = e.key.toLowerCase();
    if (k === "k" || k === "p") {
      e.preventDefault();
      openPalette("all");
    } else if (k === "o") {
      e.preventDefault();
      openPalette("notes");
    } else if (k === "s") {
      e.preventDefault();
      void editor.flush();
    } else if (k === "d" && e.shiftKey) {
      e.preventDefault();
      void openDaily();
    } else if (k === "n") {
      e.preventDefault();
      void newNote();
    } else if (k === "g") {
      e.preventDefault();
      void showGraph(null);
    }
  });
}

function openMoreMenu(): void {
  const { body, close } = modalShell("Ещё");
  const wrap = document.createElement("div");
  wrap.style.display = "flex";
  wrap.style.flexDirection = "column";
  wrap.style.gap = "6px";
  const entries: { label: string; run: () => void }[] = [
    { label: "Граф связей", run: () => void showGraph(null) },
    { label: "Импорт Obsidian vault", run: () => void importObsidianDialog() },
    { label: "Импорт Notion ZIP", run: () => void importNotionDialog() },
    { label: "Новая база данных", run: () => void createDb() },
    { label: "Настройки", run: () => void openSettings() },
    { label: "Переключить тему", run: () => toggleTheme() },
  ];
  for (const e of entries) {
    const b = document.createElement("button");
    b.type = "button";
    b.className = "btn btn-secondary";
    b.style.justifyContent = "flex-start";
    b.textContent = e.label;
    b.addEventListener("click", () => {
      close();
      e.run();
    });
    wrap.appendChild(b);
  }
  body.appendChild(wrap);
}

async function init(): Promise<void> {
  applyTheme(localStorage.getItem("noty:theme") ?? "system");
  void updateOnline();
  window.setInterval(() => void updateOnline(), 3000);
  bindEvents();
  try {
    appInfo = await api.appInfo();
  } catch {
    /* running in a plain browser without Tauri */
  }
  let initial: string | null = null;
  try {
    initial = await api.defaultVault();
  } catch {
    initial = null;
  }
  if (!initial) initial = localStorage.getItem("noty:lastVault");
  if (initial) {
    try {
      await openVaultPath(initial);
    } catch {
      showWelcome();
    }
  } else {
    showWelcome();
  }
  try {
    await listen("vault-changed", () => void onVaultChanged());
  } catch {
    /* ignore if events are unavailable */
  }
}

void mainEl;
void init();
