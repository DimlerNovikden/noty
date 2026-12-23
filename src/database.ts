import {
  api,
  basename,
  CellValue,
  DatabaseDef,
  DbViewData,
  escapeHtml,
  formatCell,
  PropertyDef,
  PropertyType,
  Row,
} from "./api";

export interface DbHandlers {
  onOpenNote: (path: string) => void;
  onToast: (message: string, kind?: "info" | "error" | "success") => void;
  askText: (title: string, placeholder?: string, initial?: string) => Promise<string | null>;
  confirm: (message: string) => Promise<boolean>;
  onDbDeleted: () => void;
}

const PROP_TYPES: { value: PropertyType; label: string }[] = [
  { value: "text", label: "Текст" },
  { value: "number", label: "Число" },
  { value: "checkbox", label: "Флажок" },
  { value: "date", label: "Дата" },
  { value: "select", label: "Выбор" },
  { value: "status", label: "Статус" },
  { value: "multi_select", label: "Мультивыбор" },
  { value: "url", label: "Ссылка" },
  { value: "email", label: "Email" },
  { value: "formula", label: "Формула" },
  { value: "rollup", label: "Rollup" },
  { value: "relation", label: "Связь" },
];

const AGGREGATES: { value: string; label: string }[] = [
  { value: "count_all", label: "Количество" },
  { value: "count_values", label: "Заполненных" },
  { value: "sum", label: "Сумма" },
  { value: "average", label: "Среднее" },
  { value: "min", label: "Минимум" },
  { value: "max", label: "Максимум" },
  { value: "range", label: "Размах" },
  { value: "median", label: "Медиана" },
  { value: "show_unique", label: "Уникальные значения" },
  { value: "show_original", label: "Все значения" },
  { value: "percent_empty", label: "Процент пустых" },
];

function pad(n: number): string {
  return n < 10 ? `0${n}` : String(n);
}
function dateStr(y: number, m: number, d: number): string {
  return `${y}-${pad(m + 1)}-${pad(d)}`;
}
function parseDateCell(v: CellValue): string | null {
  const s = formatCell(v).trim().slice(0, 10);
  return /^\d{4}-\d{2}-\d{2}$/.test(s) ? s : null;
}
function toDate(s: string): Date {
  const [y, m, d] = s.split("-").map(Number);
  return new Date(y, m - 1, d);
}
function hueFor(text: string): number {
  let h = 0;
  for (let i = 0; i < text.length; i += 1) h = (h * 31 + text.charCodeAt(i)) % 360;
  return h;
}

export class DatabaseView {
  private activeId: string | null = null;
  private data: DbViewData | null = null;
  private viewId: string | null = null;
  private monthAnchor = new Date();
  private showAddProperty = false;
  private addPropertyMessage = "";

  constructor(private container: HTMLElement, private handlers: DbHandlers) {}

  async open(id: string): Promise<void> {
    this.activeId = id;
    this.container.innerHTML = `<div class="empty-state">Загрузка базы…</div>`;
    try {
      this.data = await api.dbGet(id);
      this.viewId = this.data.database.views[0]?.id ?? null;
      this.showAddProperty = false;
      this.addPropertyMessage = "";
      const firstDate = this.data.rows
        .map((r) => parseDateCell(this.cell(r, this.dateProperty())))
        .find((d): d is string => Boolean(d));
      this.monthAnchor = firstDate ? toDate(firstDate) : new Date();
      this.render();
    } catch (e) {
      this.handlers.onToast(String(e), "error");
      this.container.innerHTML = `<div class="empty-state">Не удалось открыть базу: ${escapeHtml(String(e))}</div>`;
    }
  }

  refresh(): void {
    if (this.activeId) void this.open(this.activeId);
  }

  private get database(): DatabaseDef | null {
    return this.data?.database ?? null;
  }
  private get rows(): Row[] {
    return this.data?.rows ?? [];
  }
  private get view() {
    return this.database?.views.find((v) => v.id === this.viewId) ?? null;
  }
  private cell(row: Row, prop: PropertyDef | null | undefined): CellValue {
    if (!prop) return null;
    return row.cells[prop.name] ?? null;
  }
  private propByName(name: string | null | undefined): PropertyDef | null {
    if (!name || !this.database) return null;
    return this.database.properties.find((p) => p.name === name) ?? null;
  }
  private firstOfType(types: PropertyType[]): PropertyDef | null {
    return this.database?.properties.find((p) => types.includes(p.type)) ?? null;
  }
  private dateProperty(): PropertyDef | null {
    return this.propByName(this.view?.config.date_property) ?? this.firstOfType(["date"]);
  }
  private groupProperty(): PropertyDef | null {
    return this.propByName(this.view?.config.group_by) ?? this.firstOfType(["status", "select"]);
  }

  private async mutate(promise: Promise<DbViewData>): Promise<void> {
    try {
      this.data = await promise;
      this.render();
    } catch (e) {
      this.handlers.onToast(String(e), "error");
    }
  }

  private async setCell(row: Row, prop: PropertyDef, value: CellValue): Promise<void> {
    if (!this.activeId) return;
    await this.mutate(api.dbSetCell(this.activeId, row.path, prop.name, value));
  }

  private async addRow(props: Record<string, CellValue> = {}): Promise<void> {
    if (!this.activeId) return;
    const title = await this.handlers.askText("Название строки", "Например, Подготовить релиз");
    if (title === null) return;
    await this.mutate(api.dbAddRow(this.activeId, title || "Новая строка", props));
  }

  private async deleteRow(row: Row): Promise<void> {
    if (!this.activeId) return;
    const ok = await this.handlers.confirm(`Удалить строку «${row.title}»? Файл заметки будет удалён.`);
    if (!ok) return;
    await this.mutate(api.dbDeleteRow(this.activeId, row.path));
  }

  private async deleteDatabase(): Promise<void> {
    const db = this.database;
    if (!db) return;
    const ok = await this.handlers.confirm(
      `Удалить базу «${db.name}»? Схема базы будет удалена; заметки-строки останутся в папке databases.`,
    );
    if (!ok) return;
    try {
      await api.dbDelete(db.id);
      this.handlers.onDbDeleted();
      this.handlers.onToast("База удалена", "success");
    } catch (e) {
      this.handlers.onToast(String(e), "error");
    }
  }

  render(): void {
    const db = this.database;
    if (!db) return;
    const root = document.createElement("div");
    root.className = "db-shell";

    const header = document.createElement("div");
    header.className = "db-header";
    header.innerHTML = `<div class="db-title-row"><h2 class="db-title">${escapeHtml(db.name)}</h2><span class="db-count">${this.rows.length} строк</span></div>`;

    const tabs = document.createElement("div");
    tabs.className = "view-tabs";
    tabs.setAttribute("role", "tablist");
    tabs.setAttribute("aria-label", "Представления базы");
    for (const v of db.views) {
      const b = document.createElement("button");
      b.type = "button";
      b.className = `view-tab${v.id === this.viewId ? " active" : ""}`;
      b.setAttribute("role", "tab");
      b.setAttribute("aria-selected", String(v.id === this.viewId));
      b.textContent = v.name;
      b.addEventListener("click", () => {
        this.viewId = v.id;
        this.render();
      });
      tabs.appendChild(b);
    }
    header.appendChild(tabs);

    const actions = document.createElement("div");
    actions.className = "db-actions";
    const addRowBtn = document.createElement("button");
    addRowBtn.type = "button";
    addRowBtn.className = "btn btn-primary btn-sm";
    addRowBtn.textContent = "+ Строка";
    addRowBtn.addEventListener("click", () => void this.addRow());
    actions.appendChild(addRowBtn);

    const addPropBtn = document.createElement("button");
    addPropBtn.type = "button";
    addPropBtn.className = "btn btn-secondary btn-sm";
    addPropBtn.textContent = "+ Свойство";
    addPropBtn.setAttribute("aria-expanded", String(this.showAddProperty));
    addPropBtn.addEventListener("click", () => {
      this.showAddProperty = !this.showAddProperty;
      this.render();
    });
    actions.appendChild(addPropBtn);

    const delBtn = document.createElement("button");
    delBtn.type = "button";
    delBtn.className = "btn btn-ghost btn-sm danger-text";
    delBtn.textContent = "Удалить базу";
    delBtn.addEventListener("click", () => void this.deleteDatabase());
    actions.appendChild(delBtn);
    header.appendChild(actions);
    root.appendChild(header);

    if (this.showAddProperty) root.appendChild(this.renderAddProperty(db));

    const body = document.createElement("div");
    body.className = "db-body";
    const vt = this.view?.type ?? "table";
    switch (vt) {
      case "board":
        body.appendChild(this.renderBoard());
        break;
      case "calendar":
        body.appendChild(this.renderCalendar());
        break;
      case "list":
        body.appendChild(this.renderList());
        break;
      case "gallery":
        body.appendChild(this.renderGallery());
        break;
      case "timeline":
        body.appendChild(this.renderTimeline());
        break;
      default:
        body.appendChild(this.renderTable());
    }
    root.appendChild(body);
    this.container.replaceChildren(root);
  }

  // ---------------------------------------------------------------- table
  private renderTable(): HTMLElement {
    const wrap = document.createElement("div");
    wrap.className = "table-scroll";
    const table = document.createElement("table");
    table.className = "db-table";
    const db = this.database!;
    const thead = document.createElement("thead");
    const htr = document.createElement("tr");
    const thTitle = document.createElement("th");
    thTitle.textContent = "Название";
    htr.appendChild(thTitle);
    for (const p of db.properties) {
      const th = document.createElement("th");
      th.innerHTML = `<span>${escapeHtml(p.name)}</span><span class="prop-type" title="${escapeHtml(p.type)}">${escapeHtml(p.type)}</span>`;
      htr.appendChild(th);
    }
    const thAct = document.createElement("th");
    thAct.setAttribute("aria-label", "Действия");
    htr.appendChild(thAct);
    thead.appendChild(htr);
    table.appendChild(thead);

    const tbody = document.createElement("tbody");
    if (this.rows.length === 0) {
      const tr = document.createElement("tr");
      const td = document.createElement("td");
      td.colSpan = db.properties.length + 2;
      td.className = "db-empty";
      td.textContent = "Пока нет строк. Нажмите «+ Строка», чтобы создать первую.";
      tr.appendChild(td);
      tbody.appendChild(tr);
    }
    for (const row of this.rows) {
      const tr = document.createElement("tr");
      const tdTitle = document.createElement("td");
      tdTitle.className = "title-cell";
      const open = document.createElement("button");
      open.type = "button";
      open.className = "link-btn";
      open.textContent = row.title;
      open.title = "Открыть заметку-строку";
      open.addEventListener("click", () => this.handlers.onOpenNote(row.path));
      tdTitle.appendChild(open);
      tr.appendChild(tdTitle);
      for (const prop of db.properties) {
        const td = document.createElement("td");
        td.appendChild(this.renderCellEditor(row, prop));
        tr.appendChild(td);
      }
      const tdAct = document.createElement("td");
      const del = document.createElement("button");
      del.type = "button";
      del.className = "icon-btn row-delete";
      del.title = "Удалить строку";
      del.setAttribute("aria-label", `Удалить строку ${row.title}`);
      del.textContent = "×";
      del.addEventListener("click", () => void this.deleteRow(row));
      tdAct.appendChild(del);
      tr.appendChild(tdAct);
      tbody.appendChild(tr);
    }
    table.appendChild(tbody);
    wrap.appendChild(table);
    return wrap;
  }

  private renderCellEditor(row: Row, prop: PropertyDef): HTMLElement {
    const value = this.cell(row, prop);
    if (prop.type === "formula" || prop.type === "rollup" || prop.type === "relation") {
      const span = document.createElement("span");
      span.className = `readonly-cell readonly-${prop.type}`;
      if (Array.isArray(value)) {
        span.textContent = value.map((v) => basename(String(v)).replace(/\.md$/, "")).join(", ") || "—";
      } else {
        span.textContent = formatCell(value) || "—";
      }
      if (prop.type === "formula") span.title = prop.formula?.expression ?? "";
      return span;
    }
    if (prop.type === "checkbox") {
      const input = document.createElement("input");
      input.type = "checkbox";
      input.checked = Boolean(value);
      input.setAttribute("aria-label", prop.name);
      input.addEventListener("change", () => void this.setCell(row, prop, input.checked));
      return input;
    }
    if (prop.type === "select" || prop.type === "status") {
      const select = document.createElement("select");
      select.className = "cell-select";
      select.setAttribute("aria-label", prop.name);
      const empty = document.createElement("option");
      empty.value = "";
      empty.textContent = "—";
      select.appendChild(empty);
      const options = [...(prop.options ?? [])];
      if (typeof value === "string" && value && !options.includes(value)) options.push(value);
      for (const opt of options) {
        const o = document.createElement("option");
        o.value = opt;
        o.textContent = opt;
        select.appendChild(o);
      }
      select.value = typeof value === "string" ? value : "";
      select.addEventListener("change", () => void this.setCell(row, prop, select.value || null));
      return select;
    }
    if (prop.type === "date") {
      const input = document.createElement("input");
      input.type = "date";
      input.className = "cell-input";
      input.setAttribute("aria-label", prop.name);
      const d = parseDateCell(value);
      input.value = d ?? "";
      input.addEventListener("change", () => void this.setCell(row, prop, input.value || null));
      return input;
    }
    if (prop.type === "number") {
      const input = document.createElement("input");
      input.type = "number";
      input.step = "any";
      input.className = "cell-input cell-number";
      input.setAttribute("aria-label", prop.name);
      input.value = typeof value === "number" ? String(value) : typeof value === "string" ? value : "";
      input.addEventListener("change", () => {
        const v = input.value.trim();
        void this.setCell(row, prop, v === "" ? null : Number(v));
      });
      return input;
    }
    const input = document.createElement("input");
    input.type = prop.type === "url" ? "url" : prop.type === "email" ? "email" : "text";
    input.className = "cell-input";
    input.setAttribute("aria-label", prop.name);
    input.placeholder = "—";
    if (prop.type === "multi_select" || prop.type === "tags") {
      input.value = Array.isArray(value) ? value.join(", ") : formatCell(value);
      input.addEventListener("change", () => {
        const arr = input.value
          .split(",")
          .map((s) => s.trim())
          .filter(Boolean);
        void this.setCell(row, prop, arr.length ? arr : null);
      });
    } else {
      input.value = formatCell(value);
      input.addEventListener("change", () => void this.setCell(row, prop, input.value.trim() || null));
    }
    return input;
  }

  // ---------------------------------------------------------------- board
  private renderBoard(): HTMLElement {
    const wrap = document.createElement("div");
    wrap.className = "db-board";
    const groupProp = this.groupProperty();
    if (!groupProp) {
      wrap.innerHTML = `<div class="empty-state">Для доски нужно свойство типа «Статус» или «Выбор».</div>`;
      return wrap;
    }
    const options = [...(groupProp.options ?? [])];
    const noneLabel = "Без значения";
    const columns = [...options, noneLabel];
    for (const col of columns) {
      const colRows = this.rows.filter((r) => {
        const v = formatCell(this.cell(r, groupProp));
        return col === noneLabel ? !options.includes(v) : v === col;
      });
      const column = document.createElement("div");
      column.className = "board-column";
      column.dataset.group = col;
      const head = document.createElement("div");
      head.className = "board-column-head";
      head.innerHTML = `<span>${escapeHtml(col)}</span><span class="count-badge">${colRows.length}</span>`;
      column.appendChild(head);

      column.addEventListener("dragover", (e) => {
        e.preventDefault();
        column.classList.add("drag-over");
      });
      column.addEventListener("dragleave", () => column.classList.remove("drag-over"));
      column.addEventListener("drop", (e) => {
        e.preventDefault();
        column.classList.remove("drag-over");
        const path = e.dataTransfer?.getData("text/plain");
        const row = this.rows.find((r) => r.path === path);
        if (row) void this.setCell(row, groupProp, col === noneLabel ? null : col);
      });

      for (const row of colRows) {
        const card = document.createElement("article");
        card.className = "board-card";
        card.draggable = true;
        card.addEventListener("dragstart", (e) => {
          e.dataTransfer?.setData("text/plain", row.path);
          card.classList.add("dragging");
        });
        card.addEventListener("dragend", () => card.classList.remove("dragging"));
        const title = document.createElement("button");
        title.type = "button";
        title.className = "link-btn card-title";
        title.textContent = row.title;
        title.addEventListener("click", () => this.handlers.onOpenNote(row.path));
        card.appendChild(title);
        const metaParts: string[] = [];
        for (const p of this.database!.properties) {
          if (p.name === groupProp.name || p.type === "formula" || p.type === "rollup") continue;
          const v = formatCell(this.cell(row, p));
          if (v) metaParts.push(`${p.name}: ${v}`);
        }
        if (metaParts.length) {
          const meta = document.createElement("div");
          meta.className = "card-meta";
          meta.textContent = metaParts.join(" · ");
          card.appendChild(meta);
        }
        const select = document.createElement("select");
        select.className = "cell-select card-status";
        select.setAttribute("aria-label", `Статус: ${row.title}`);
        for (const c of columns) {
          const o = document.createElement("option");
          o.value = c === noneLabel ? "" : c;
          o.textContent = c;
          select.appendChild(o);
        }
        const cur = formatCell(this.cell(row, groupProp));
        select.value = options.includes(cur) ? cur : "";
        select.addEventListener("change", () => void this.setCell(row, groupProp, select.value || null));
        card.appendChild(select);
        column.appendChild(card);
      }
      wrap.appendChild(column);
    }
    return wrap;
  }

  // ---------------------------------------------------------------- calendar
  private renderCalendar(): HTMLElement {
    const wrap = document.createElement("div");
    wrap.className = "db-calendar";
    const dateProp = this.dateProperty();
    if (!dateProp) {
      wrap.innerHTML = `<div class="empty-state">Для календаря нужно свойство типа «Дата».</div>`;
      return wrap;
    }
    const y = this.monthAnchor.getFullYear();
    const m = this.monthAnchor.getMonth();
    const header = document.createElement("div");
    header.className = "calendar-head";
    const prev = document.createElement("button");
    prev.type = "button";
    prev.className = "icon-btn";
    prev.textContent = "‹";
    prev.setAttribute("aria-label", "Предыдущий месяц");
    prev.addEventListener("click", () => {
      this.monthAnchor = new Date(y, m - 1, 1);
      this.render();
    });
    const next = document.createElement("button");
    next.type = "button";
    next.className = "icon-btn";
    next.textContent = "›";
    next.setAttribute("aria-label", "Следующий месяц");
    next.addEventListener("click", () => {
      this.monthAnchor = new Date(y, m + 1, 1);
      this.render();
    });
    const label = document.createElement("h3");
    label.className = "calendar-label";
    label.textContent = this.monthAnchor.toLocaleDateString("ru-RU", { month: "long", year: "numeric" });
    const today = document.createElement("button");
    today.type = "button";
    today.className = "btn btn-ghost btn-sm";
    today.textContent = "Сегодня";
    today.addEventListener("click", () => {
      this.monthAnchor = new Date();
      this.render();
    });
    header.append(prev, label, next, today);
    wrap.appendChild(header);

    const grid = document.createElement("div");
    grid.className = "calendar-grid";
    for (const wd of ["Пн", "Вт", "Ср", "Чт", "Пт", "Сб", "Вс"]) {
      const h = document.createElement("div");
      h.className = "calendar-weekday";
      h.textContent = wd;
      grid.appendChild(h);
    }
    const first = new Date(y, m, 1);
    const offset = (first.getDay() + 6) % 7; // Monday first
    const daysInMonth = new Date(y, m + 1, 0).getDate();
    const totalCells = Math.ceil((offset + daysInMonth) / 7) * 7;
    for (let cellIndex = 0; cellIndex < totalCells; cellIndex += 1) {
      const dayNum = cellIndex - offset + 1;
      const cell = document.createElement("div");
      cell.className = "calendar-cell";
      if (dayNum < 1 || dayNum > daysInMonth) {
        cell.classList.add("calendar-cell-empty");
        grid.appendChild(cell);
        continue;
      }
      const ds = dateStr(y, m, dayNum);
      const todayDs = dateStr(new Date().getFullYear(), new Date().getMonth(), new Date().getDate());
      if (ds === todayDs) cell.classList.add("is-today");
      const top = document.createElement("div");
      top.className = "calendar-day-head";
      top.innerHTML = `<span class="calendar-day-num">${dayNum}</span>`;
      const add = document.createElement("button");
      add.type = "button";
      add.className = "calendar-add";
      add.title = `Добавить строку на ${ds}`;
      add.setAttribute("aria-label", `Добавить строку на ${ds}`);
      add.textContent = "+";
      add.addEventListener("click", () => {
        void (async () => {
          if (!this.activeId) return;
          const title = await this.handlers.askText("Название строки", "Например, Встреча");
          if (title === null) return;
          await this.mutate(api.dbAddRow(this.activeId, title || "Новая строка", { [dateProp.name]: ds }));
        })();
      });
      top.appendChild(add);
      cell.appendChild(top);
      const dayRows = this.rows.filter((r) => parseDateCell(this.cell(r, dateProp)) === ds);
      for (const row of dayRows) {
        const chip = document.createElement("button");
        chip.type = "button";
        chip.className = "calendar-chip";
        chip.textContent = row.title;
        chip.addEventListener("click", () => this.handlers.onOpenNote(row.path));
        cell.appendChild(chip);
      }
      grid.appendChild(cell);
    }
    wrap.appendChild(grid);
    return wrap;
  }

  // ---------------------------------------------------------------- list
  private renderList(): HTMLElement {
    const wrap = document.createElement("div");
    wrap.className = "db-list";
    if (this.rows.length === 0) {
      wrap.innerHTML = `<div class="empty-state">Пока нет строк.</div>`;
      return wrap;
    }
    for (const row of this.rows) {
      const item = document.createElement("div");
      item.className = "db-list-row";
      const title = document.createElement("button");
      title.type = "button";
      title.className = "link-btn";
      title.textContent = row.title;
      title.addEventListener("click", () => this.handlers.onOpenNote(row.path));
      item.appendChild(title);
      const chips = document.createElement("div");
      chips.className = "chip-row";
      for (const p of this.database!.properties) {
        const v = formatCell(this.cell(row, p));
        if (!v) continue;
        const chip = document.createElement("span");
        chip.className = `chip chip-${p.type}`;
        chip.textContent = p.type === "date" || p.type === "select" || p.type === "status" ? v : `${p.name}: ${v}`;
        chips.appendChild(chip);
      }
      item.appendChild(chips);
      wrap.appendChild(item);
    }
    return wrap;
  }

  // ---------------------------------------------------------------- gallery
  private renderGallery(): HTMLElement {
    const wrap = document.createElement("div");
    wrap.className = "db-gallery";
    if (this.rows.length === 0) {
      wrap.innerHTML = `<div class="empty-state">Пока нет строк.</div>`;
      return wrap;
    }
    for (const row of this.rows) {
      const card = document.createElement("article");
      card.className = "gallery-card";
      const cover = document.createElement("div");
      cover.className = "gallery-cover";
      cover.style.background = `hsl(${hueFor(row.title)} 32% 88%)`;
      cover.textContent = row.title.trim().slice(0, 1).toUpperCase();
      card.appendChild(cover);
      const body = document.createElement("div");
      body.className = "gallery-body";
      const title = document.createElement("button");
      title.type = "button";
      title.className = "link-btn card-title";
      title.textContent = row.title;
      title.addEventListener("click", () => this.handlers.onOpenNote(row.path));
      body.appendChild(title);
      for (const p of this.database!.properties) {
        if (p.type === "formula" || p.type === "rollup") continue;
        const v = formatCell(this.cell(row, p));
        if (!v) continue;
        const line = document.createElement("div");
        line.className = "gallery-prop";
        line.innerHTML = `<span class="muted">${escapeHtml(p.name)}:</span> ${escapeHtml(v)}`;
        body.appendChild(line);
      }
      card.appendChild(body);
      card.addEventListener("click", (e) => {
        if ((e.target as HTMLElement).closest("button")) return;
        this.handlers.onOpenNote(row.path);
      });
      wrap.appendChild(card);
    }
    return wrap;
  }

  // ---------------------------------------------------------------- timeline
  private renderTimeline(): HTMLElement {
    const wrap = document.createElement("div");
    wrap.className = "db-timeline";
    const startProp =
      this.propByName(this.view?.config.start_property) ?? this.propByName(this.view?.config.date_property) ?? this.firstOfType(["date"]);
    const endProp = this.propByName(this.view?.config.end_property) ?? startProp;
    if (!startProp) {
      wrap.innerHTML = `<div class="empty-state">Для таймлайна нужно свойство типа «Дата».</div>`;
      return wrap;
    }
    const dated = this.rows
      .map((row) => ({ row, start: parseDateCell(this.cell(row, startProp)), end: parseDateCell(this.cell(row, endProp ?? startProp)) }))
      .filter((x): x is { row: Row; start: string; end: string } => Boolean(x.start));
    const undated = this.rows.filter((r) => !parseDateCell(this.cell(r, startProp)));
    if (dated.length === 0) {
      wrap.innerHTML = `<div class="empty-state">Нет строк с заполненной датой «${escapeHtml(startProp.name)}».</div>`;
      return wrap;
    }
    const times = dated.flatMap((d) => [toDate(d.start).getTime(), toDate(d.end ?? d.start).getTime()]);
    const day = 86400000;
    let min = Math.min(...times);
    let max = Math.max(...times);
    if (min === max) {
      min -= 3 * day;
      max += 3 * day;
    }
    const padDays = 2 * day;
    min -= padDays;
    max += padDays;
    const span = Math.max(max - min, day);
    const header = document.createElement("div");
    header.className = "timeline-head";
    header.innerHTML = `<span>${new Date(min).toLocaleDateString("ru-RU")}</span><span>${new Date(max).toLocaleDateString("ru-RU")}</span>`;
    wrap.appendChild(header);
    for (const item of dated) {
      const s = toDate(item.start).getTime();
      const e = Math.max(toDate(item.end ?? item.start).getTime(), s) + day;
      const left = ((s - min) / span) * 100;
      const width = Math.max(((e - s) / span) * 100, 2);
      const line = document.createElement("div");
      line.className = "timeline-row";
      const label = document.createElement("button");
      label.type = "button";
      label.className = "link-btn timeline-label";
      label.textContent = item.row.title;
      label.addEventListener("click", () => this.handlers.onOpenNote(item.row.path));
      const track = document.createElement("div");
      track.className = "timeline-track";
      const bar = document.createElement("div");
      bar.className = "timeline-bar";
      bar.style.left = `${Math.max(0, Math.min(98, left))}%`;
      bar.style.width = `${Math.min(width, 100 - Math.max(0, Math.min(98, left)))}%`;
      bar.style.background = `hsl(${hueFor(item.row.title)} 45% 46%)`;
      bar.textContent = item.row.title;
      bar.title = `${item.start} — ${item.end ?? item.start}`;
      bar.addEventListener("click", () => this.handlers.onOpenNote(item.row.path));
      track.appendChild(bar);
      line.append(label, track);
      wrap.appendChild(line);
    }
    if (undated.length) {
      const note = document.createElement("p");
      note.className = "timeline-undated";
      note.textContent = `Без даты: ${undated.map((r) => r.title).join(", ")}`;
      wrap.appendChild(note);
    }
    return wrap;
  }

  // ---------------------------------------------------------------- add property
  private renderAddProperty(db: DatabaseDef): HTMLElement {
    const panel = document.createElement("form");
    panel.className = "add-property-panel";
    panel.innerHTML = `<div class="panel-title">Новое свойство</div>`;
    const row1 = document.createElement("div");
    row1.className = "form-row";
    const nameInput = document.createElement("input");
    nameInput.type = "text";
    nameInput.placeholder = "Имя свойства";
    nameInput.required = true;
    nameInput.setAttribute("aria-label", "Имя свойства");
    const typeSelect = document.createElement("select");
    typeSelect.setAttribute("aria-label", "Тип свойства");
    for (const t of PROP_TYPES) {
      const o = document.createElement("option");
      o.value = t.value;
      o.textContent = t.label;
      typeSelect.appendChild(o);
    }
    row1.append(nameInput, typeSelect);
    panel.appendChild(row1);

    const extra = document.createElement("div");
    extra.className = "form-row";
    const optionsInput = document.createElement("input");
    optionsInput.type = "text";
    optionsInput.placeholder = "Варианты через запятую (для выбора/статуса)";
    const formulaInput = document.createElement("input");
    formulaInput.type = "text";
    formulaInput.placeholder = 'Формула, напр. concat(prop("Статус"), " · ", prop("Срок"))';
    const relPropInput = document.createElement("input");
    relPropInput.type = "text";
    relPropInput.placeholder = "Свойство-связь (для rollup)";
    const targetPropInput = document.createElement("input");
    targetPropInput.type = "text";
    targetPropInput.placeholder = "Целевое свойство (для rollup)";
    const aggSelect = document.createElement("select");
    aggSelect.setAttribute("aria-label", "Агрегат rollup");
    for (const a of AGGREGATES) {
      const o = document.createElement("option");
      o.value = a.value;
      o.textContent = a.label;
      aggSelect.appendChild(o);
    }
    const relationSelect = document.createElement("select");
    relationSelect.setAttribute("aria-label", "База для связи");
    const relTwoWay = document.createElement("input");
    relTwoWay.type = "text";
    relTwoWay.placeholder = "Обратное свойство (необязательно)";
    const updateExtra = () => {
      extra.replaceChildren();
      const t = typeSelect.value;
      if (t === "select" || t === "status") extra.append(optionsInput);
      else if (t === "formula") extra.append(formulaInput);
      else if (t === "rollup") extra.append(relPropInput, targetPropInput, aggSelect);
      else if (t === "relation") extra.append(relationSelect, relTwoWay);
    };
    typeSelect.addEventListener("change", updateExtra);
    updateExtra();
    panel.appendChild(extra);
    // relation databases are loaded asynchronously
    void api
      .dbList()
      .then((dbs) => {
        for (const d of dbs) {
          if (d.id === db.id) continue;
          const o = document.createElement("option");
          o.value = d.id;
          o.textContent = d.name;
          relationSelect.appendChild(o);
        }
      })
      .catch(() => undefined);

    const footer = document.createElement("div");
    footer.className = "form-row";
    const submit = document.createElement("button");
    submit.type = "submit";
    submit.className = "btn btn-primary btn-sm";
    submit.textContent = "Добавить";
    const cancel = document.createElement("button");
    cancel.type = "button";
    cancel.className = "btn btn-ghost btn-sm";
    cancel.textContent = "Отмена";
    cancel.addEventListener("click", () => {
      this.showAddProperty = false;
      this.render();
    });
    footer.append(submit, cancel);
    if (this.addPropertyMessage) {
      const msg = document.createElement("span");
      msg.className = "form-error";
      msg.textContent = this.addPropertyMessage;
      footer.appendChild(msg);
    }
    panel.appendChild(footer);

    panel.addEventListener("submit", (e) => {
      e.preventDefault();
      void (async () => {
        try {
          const name = nameInput.value.trim();
          const type = typeSelect.value as PropertyType;
          if (!name) throw new Error("Укажите имя свойства");
          const prop: PropertyDef = { name, type };
          if (type === "select" || type === "status") {
            prop.options = optionsInput.value
              .split(",")
              .map((s) => s.trim())
              .filter(Boolean);
            if (prop.options.length === 0) throw new Error("Добавьте хотя бы один вариант");
          } else if (type === "formula") {
            if (!formulaInput.value.trim()) throw new Error("Укажите выражение формулы");
            prop.formula = { expression: formulaInput.value.trim() };
          } else if (type === "rollup") {
            if (!relPropInput.value.trim() || !targetPropInput.value.trim()) throw new Error("Заполните свойства rollup");
            prop.rollup = {
              relation_property: relPropInput.value.trim(),
              target_property: targetPropInput.value.trim(),
              aggregate: aggSelect.value,
            };
          } else if (type === "relation") {
            if (!relationSelect.value) throw new Error("Нужна другая база для связи");
            prop.relation = { database: relationSelect.value, two_way_property: relTwoWay.value.trim() || null };
          }
          await api.dbAddProperty(db.id, prop);
          this.showAddProperty = false;
          this.addPropertyMessage = "";
          await this.open(db.id);
          this.handlers.onToast(`Свойство «${name}» добавлено`, "success");
        } catch (err) {
          this.addPropertyMessage = String(err).replace(/^Error:\s*/, "");
          this.render();
        }
      })();
    });
    return panel;
  }
}
