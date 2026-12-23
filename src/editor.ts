import { BLOCK_LABELS, Block, BlockType, newBlock, parseMarkdownToBlocks, plainToHtml, serializeBlocks } from "./blocks";

export interface EditorCallbacks {
  onSave: (markdown: string) => Promise<void> | void;
  onStatus?: (text: string) => void;
}

const TYPE_ICON: Record<BlockType, string> = {
  p: "¶",
  h1: "H1",
  h2: "H2",
  h3: "H3",
  bullet: "•",
  numbered: "1.",
  todo: "☑",
  quote: "❝",
  callout: "!",
  code: "</>",
  divider: "—",
  table: "▦",
  toggle: "▸",
};

/** Minimal block editor: each block is a separate editable unit serialized to Markdown. */
export class BlockEditor {
  private blocks: Block[] = [];
  private saveTimer: number | null = null;
  private dirty = false;
  private slashEl: HTMLElement | null = null;
  private slashCleanup: (() => void) | null = null;

  constructor(private root: HTMLElement, private callbacks: EditorCallbacks) {
    this.root.classList.add("editor-blocks");
    this.root.setAttribute("role", "textbox");
    this.root.setAttribute("aria-multiline", "true");
    this.root.setAttribute("aria-label", "Редактор заметки");
  }

  load(body: string): void {
    this.blocks = parseMarkdownToBlocks(body);
    this.dirty = false;
    if (this.saveTimer !== null) {
      window.clearTimeout(this.saveTimer);
      this.saveTimer = null;
    }
    this.renderAll();
  }

  getMarkdown(): string {
    return serializeBlocks(this.blocks);
  }

  isEmpty(): boolean {
    return this.blocks.every((b) => !b.text.trim() && b.type !== "divider");
  }

  async flush(): Promise<void> {
    if (this.saveTimer !== null) {
      window.clearTimeout(this.saveTimer);
      this.saveTimer = null;
    }
    if (!this.dirty) return;
    this.dirty = false;
    await this.callbacks.onSave(this.getMarkdown());
  }

  focusBlock(index: number, atEnd = true): void {
    const wrapper = this.root.querySelector<HTMLElement>(`.block[data-index="${index}"]`);
    if (!wrapper) return;
    const el = wrapper.querySelector<HTMLElement>(".block-content, textarea");
    if (!el) return;
    el.focus();
    if (el instanceof HTMLTextAreaElement) {
      const pos = atEnd ? el.value.length : 0;
      el.setSelectionRange(pos, pos);
      return;
    }
    const range = document.createRange();
    range.selectNodeContents(el);
    range.collapse(!atEnd);
    const sel = window.getSelection();
    sel?.removeAllRanges();
    sel?.addRange(range);
  }

  private scheduleSave(): void {
    this.dirty = true;
    this.callbacks.onStatus?.("Изменения…");
    if (this.saveTimer !== null) window.clearTimeout(this.saveTimer);
    this.saveTimer = window.setTimeout(() => {
      this.saveTimer = null;
      void this.flush();
    }, 700);
  }

  private closeSlash(): void {
    this.slashEl?.remove();
    this.slashEl = null;
    this.slashCleanup?.();
    this.slashCleanup = null;
  }

  private renderAll(): void {
    this.closeSlash();
    this.root.replaceChildren();
    this.blocks.forEach((block, index) => this.root.appendChild(this.renderBlock(block, index)));
  }

  private renderBlock(block: Block, index: number): HTMLElement {
    const wrapper = document.createElement("div");
    wrapper.className = `block block-${block.type}${block.type === "todo" && block.checked ? " is-checked" : ""}`;
    wrapper.dataset.index = String(index);
    wrapper.dataset.type = block.type;

    const handle = document.createElement("div");
    handle.className = "block-handle";
    const typeBtn = document.createElement("button");
    typeBtn.type = "button";
    typeBtn.className = "handle-btn type-btn";
    typeBtn.title = "Тип блока";
    typeBtn.setAttribute("aria-label", `Тип блока: ${BLOCK_LABELS[block.type]}`);
    typeBtn.textContent = TYPE_ICON[block.type];
    typeBtn.addEventListener("click", (e) => {
      e.stopPropagation();
      this.openTypeMenu(index, typeBtn);
    });
    handle.appendChild(typeBtn);

    if (block.type === "todo") {
      const cb = document.createElement("input");
      cb.type = "checkbox";
      cb.className = "block-checkbox";
      cb.checked = Boolean(block.checked);
      cb.setAttribute("aria-label", "Выполнено");
      cb.addEventListener("change", () => {
        block.checked = cb.checked;
        wrapper.classList.toggle("is-checked", cb.checked);
        this.scheduleSave();
      });
      handle.appendChild(cb);
    }

    const up = document.createElement("button");
    up.type = "button";
    up.className = "handle-btn move-up";
    up.title = "Переместить выше";
    up.setAttribute("aria-label", "Переместить блок выше");
    up.textContent = "↑";
    up.addEventListener("click", () => this.moveBlock(index, -1));
    handle.appendChild(up);

    const down = document.createElement("button");
    down.type = "button";
    down.className = "handle-btn move-down";
    down.title = "Переместить ниже";
    down.setAttribute("aria-label", "Переместить блок ниже");
    down.textContent = "↓";
    down.addEventListener("click", () => this.moveBlock(index, 1));
    handle.appendChild(down);

    const del = document.createElement("button");
    del.type = "button";
    del.className = "handle-btn delete";
    del.title = "Удалить блок";
    del.setAttribute("aria-label", "Удалить блок");
    del.textContent = "×";
    del.addEventListener("click", () => this.removeBlock(index));
    handle.appendChild(del);

    wrapper.appendChild(handle);

    const body = document.createElement("div");
    body.className = "block-body";

    if (block.type === "divider") {
      const hr = document.createElement("hr");
      hr.className = "block-divider";
      body.appendChild(hr);
    } else if (block.type === "code" || block.type === "table") {
      const ta = document.createElement("textarea");
      ta.className = `block-textarea block-${block.type}-input`;
      ta.setAttribute("aria-label", BLOCK_LABELS[block.type]);
      ta.spellcheck = block.type !== "code";
      ta.value = block.text;
      ta.rows = Math.max(2, block.text.split("\n").length + 1);
      const resize = () => {
        ta.style.height = "auto";
        ta.style.height = `${Math.min(ta.scrollHeight, 900)}px`;
      };
      ta.addEventListener("input", () => {
        block.text = ta.value;
        resize();
        this.scheduleSave();
      });
      ta.addEventListener("keydown", (e) => {
        if (e.key === "Tab") {
          e.preventDefault();
          const start = ta.selectionStart;
          const end = ta.selectionEnd;
          ta.setRangeText("  ", start, end, "end");
          block.text = ta.value;
          this.scheduleSave();
        }
      });
      body.appendChild(ta);
      requestAnimationFrame(resize);
    } else {
      const content = document.createElement("div");
      content.className = "block-content";
      content.setAttribute("contenteditable", "plaintext-only");
      content.setAttribute("role", "textbox");
      content.setAttribute("aria-label", BLOCK_LABELS[block.type]);
      content.dataset.placeholder =
        block.type === "p" ? "Начните писать или введите / для команд" : block.type === "callout" ? "Заголовок callout" : "";
      content.innerHTML = plainToHtml(block.text);
      content.addEventListener("input", () => {
        block.text = (content.innerText || "").replace(/\n+$/, "");
        this.scheduleSave();
      });
      content.addEventListener("keydown", (e) => this.onContentKeydown(e, index, content, wrapper));
      body.appendChild(content);
    }
    wrapper.appendChild(body);
    return wrapper;
  }

  private onContentKeydown(e: KeyboardEvent, index: number, el: HTMLElement, wrapper: HTMLElement): void {
    const block = this.blocks[index];
    if (!block) return;
    if (e.isComposing) return;

    if (e.key === "/" && block.type === "p" && block.text === "" && !this.slashEl) {
      e.preventDefault();
      this.openSlashMenu(index, wrapper);
      return;
    }
    if (e.key === "Escape") {
      this.closeSlash();
      return;
    }
    if (e.key === "Enter" && !e.shiftKey) {
      e.preventDefault();
      this.closeSlash();
      if (block.text.trim() === "" && ["bullet", "numbered", "todo", "quote", "callout"].includes(block.type)) {
        block.type = "p";
        block.calloutKind = undefined;
        this.renderAll();
        this.focusBlock(index, false);
        this.scheduleSave();
        return;
      }
      let newType: BlockType = "p";
      if (block.type === "bullet" || block.type === "numbered" || block.type === "todo") newType = block.type;
      const nb = newBlock(newType, "", newType === "todo" ? { checked: false } : {});
      this.blocks.splice(index + 1, 0, nb);
      this.renderAll();
      this.focusBlock(index + 1, false);
      this.scheduleSave();
      return;
    }
    if (e.key === "Backspace") {
      const sel = window.getSelection();
      if (!sel || sel.rangeCount === 0 || !sel.isCollapsed) return;
      if (!this.caretAtStart(el)) return;
      if (block.text === "") {
        if (this.blocks.length > 1) {
          e.preventDefault();
          this.blocks.splice(index, 1);
          this.renderAll();
          this.focusBlock(Math.max(0, index - 1), true);
          this.scheduleSave();
        }
        return;
      }
      if (index > 0) {
        const prev = this.blocks[index - 1];
        if (prev.type === "divider" || prev.type === "code" || prev.type === "table") return;
        e.preventDefault();
        prev.text = prev.text + block.text;
        this.blocks.splice(index, 1);
        this.renderAll();
        this.focusBlock(index - 1, true);
        this.scheduleSave();
      }
      return;
    }
    if (e.key === "ArrowUp" && !e.shiftKey && this.caretAtStart(el) && index > 0) {
      e.preventDefault();
      this.focusBlock(index - 1, true);
      return;
    }
    if (e.key === "ArrowDown" && !e.shiftKey && this.caretAtEnd(el) && index < this.blocks.length - 1) {
      e.preventDefault();
      this.focusBlock(index + 1, false);
    }
  }

  private caretAtStart(el: HTMLElement): boolean {
    const sel = window.getSelection();
    if (!sel || sel.rangeCount === 0) return false;
    const range = sel.getRangeAt(0);
    if (!el.contains(range.startContainer)) return false;
    const probe = document.createRange();
    probe.selectNodeContents(el);
    probe.setEnd(range.startContainer, range.startOffset);
    return probe.toString().length === 0;
  }

  private caretAtEnd(el: HTMLElement): boolean {
    const sel = window.getSelection();
    if (!sel || sel.rangeCount === 0) return false;
    const range = sel.getRangeAt(0);
    if (!el.contains(range.endContainer)) return false;
    const probe = document.createRange();
    probe.selectNodeContents(el);
    probe.setStart(range.endContainer, range.endOffset);
    return probe.toString().length === 0;
  }

  private moveBlock(index: number, delta: number): void {
    const target = index + delta;
    if (target < 0 || target >= this.blocks.length) return;
    const [b] = this.blocks.splice(index, 1);
    this.blocks.splice(target, 0, b);
    this.renderAll();
    this.focusBlock(target, true);
    this.scheduleSave();
  }

  private removeBlock(index: number): void {
    if (this.blocks.length === 1) {
      this.blocks = [newBlock("p", "")];
    } else {
      this.blocks.splice(index, 1);
    }
    this.renderAll();
    this.focusBlock(Math.min(index, this.blocks.length - 1), false);
    this.scheduleSave();
  }

  private changeType(index: number, type: BlockType): void {
    const block = this.blocks[index];
    if (!block) return;
    block.type = type;
    if (type === "todo") block.checked = false;
    if (type === "callout") block.calloutKind = block.calloutKind || "NOTE";
    if (type === "divider") block.text = "";
    this.renderAll();
    this.focusBlock(index, type !== "divider");
    this.scheduleSave();
  }

  private openTypeMenu(index: number, anchor: HTMLElement): void {
    this.closeSlash();
    const menu = document.createElement("div");
    menu.className = "popover-menu block-type-menu";
    menu.setAttribute("role", "menu");
    (Object.keys(BLOCK_LABELS) as BlockType[]).forEach((type) => {
      const item = document.createElement("button");
      item.type = "button";
      item.className = "popover-item";
      item.setAttribute("role", "menuitem");
      item.innerHTML = `<span class="popover-icon">${TYPE_ICON[type]}</span><span>${BLOCK_LABELS[type]}</span>`;
      item.addEventListener("click", (e) => {
        e.stopPropagation();
        this.closeSlash();
        this.changeType(index, type);
      });
      menu.appendChild(item);
    });
    document.body.appendChild(menu);
    const rect = anchor.getBoundingClientRect();
    menu.style.position = "fixed";
    menu.style.left = `${Math.min(rect.left, window.innerWidth - 230)}px`;
    menu.style.top = `${Math.min(rect.bottom + 4, window.innerHeight - 340)}px`;
    menu.style.zIndex = "600";
    this.slashEl = menu;
    const onDocClick = (ev: MouseEvent) => {
      if (this.slashEl && !this.slashEl.contains(ev.target as Node)) this.closeSlash();
    };
    window.setTimeout(() => document.addEventListener("click", onDocClick), 0);
    this.slashCleanup = () => document.removeEventListener("click", onDocClick);
  }

  private openSlashMenu(index: number, wrapper: HTMLElement): void {
    this.closeSlash();
    const menu = document.createElement("div");
    menu.className = "popover-menu slash-menu";
    menu.setAttribute("role", "listbox");
    menu.setAttribute("aria-label", "Вставить блок");
    (Object.keys(BLOCK_LABELS) as BlockType[]).forEach((type) => {
      const item = document.createElement("button");
      item.type = "button";
      item.className = "popover-item";
      item.setAttribute("role", "option");
      item.innerHTML = `<span class="popover-icon">${TYPE_ICON[type]}</span><span>${BLOCK_LABELS[type]}</span>`;
      item.addEventListener("click", (e) => {
        e.stopPropagation();
        this.closeSlash();
        this.changeType(index, type);
      });
      menu.appendChild(item);
    });
    document.body.appendChild(menu);
    const rect = wrapper.getBoundingClientRect();
    menu.style.position = "fixed";
    menu.style.left = `${Math.max(8, Math.min(rect.left + 36, window.innerWidth - 250))}px`;
    menu.style.top = `${Math.min(rect.bottom + 4, window.innerHeight - 360)}px`;
    menu.style.zIndex = "600";
    this.slashEl = menu;
    const onDocClick = (ev: MouseEvent) => {
      if (this.slashEl && !this.slashEl.contains(ev.target as Node)) {
        this.closeSlash();
        this.focusBlock(index, false);
      }
    };
    window.setTimeout(() => document.addEventListener("click", onDocClick), 0);
    this.slashCleanup = () => document.removeEventListener("click", onDocClick);
  }
}
