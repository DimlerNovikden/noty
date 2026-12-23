import { api, escapeHtml, GraphData, GraphNode } from "./api";

interface Point {
  x: number;
  y: number;
}

export class GraphView {
  private data: GraphData | null = null;
  private center: string | null = null;
  private canvas: HTMLCanvasElement | null = null;
  private positions = new Map<string, Point>();
  private screen = new Map<string, Point>();
  private resizeHandler = () => this.draw();

  constructor(private container: HTMLElement, private onOpenNote: (path: string) => void) {
    window.addEventListener("resize", this.resizeHandler);
  }

  destroy(): void {
    window.removeEventListener("resize", this.resizeHandler);
  }

  async load(center: string | null = null): Promise<void> {
    this.center = center;
    try {
      this.data = await api.graph(center, 2);
    } catch (e) {
      this.container.innerHTML = `<div class="empty-state">Не удалось построить граф: ${escapeHtml(String(e))}</div>`;
      return;
    }
    this.build();
  }

  private build(): void {
    const data = this.data;
    this.container.replaceChildren();
    if (!data || data.nodes.length === 0) {
      this.container.innerHTML = `<div class="empty-state">${this.center ? "У этой заметки пока нет связей." : "В хранилище пока нет заметок для графа."}</div>`;
      return;
    }
    const info = document.createElement("div");
    info.className = "graph-summary";
    info.textContent = `${this.center ? "Локальный граф" : "Весь граф"}: ${data.nodes.length} узлов · ${data.edges.length} связей. Клик по узлу открывает заметку, пунктирные узлы — неразрешённые ссылки.`;
    const canvas = document.createElement("canvas");
    canvas.className = "graph-canvas";
    canvas.setAttribute("role", "img");
    canvas.setAttribute("aria-label", `Граф связей: ${data.nodes.length} узлов, ${data.edges.length} связей`);
    this.container.append(info, canvas);
    this.canvas = canvas;
    this.computeLayout();
    this.draw();
    canvas.addEventListener("click", (e) => {
      const rect = canvas.getBoundingClientRect();
      const x = e.clientX - rect.left;
      const y = e.clientY - rect.top;
      const hit = this.hitTest(x, y);
      if (hit?.path) this.onOpenNote(hit.path);
    });
    canvas.addEventListener("mousemove", (e) => {
      const rect = canvas.getBoundingClientRect();
      const hit = this.hitTest(e.clientX - rect.left, e.clientY - rect.top);
      canvas.style.cursor = hit?.path ? "pointer" : "default";
      canvas.title = hit ? hit.label : "";
    });
  }

  private hitTest(x: number, y: number): GraphNode | null {
    let best: GraphNode | null = null;
    let bestDist = 18 * 18;
    for (const n of this.data?.nodes ?? []) {
      const p = this.screen.get(n.id);
      if (!p) continue;
      const d = (p.x - x) ** 2 + (p.y - y) ** 2;
      if (d < bestDist) {
        bestDist = d;
        best = n;
      }
    }
    return best;
  }

  private computeLayout(): void {
    const data = this.data;
    this.positions.clear();
    if (!data) return;
    const nodes = data.nodes;
    const n = nodes.length;
    const W = 1000;
    const H = 640;
    const pos = new Map<string, Point>();
    nodes.forEach((node, i) => {
      const angle = (2 * Math.PI * i) / Math.max(n, 1);
      const radius = Math.min(W, H) * (n === 1 ? 0 : 0.32);
      pos.set(node.id, { x: W / 2 + Math.cos(angle) * radius, y: H / 2 + Math.sin(angle) * radius });
    });
    const k = Math.sqrt((W * H) / Math.max(n, 1));
    let temperature = Math.min(W, H) / 8;
    for (let iter = 0; iter < 180; iter += 1) {
      const disp = new Map<string, Point>();
      nodes.forEach((node) => disp.set(node.id, { x: 0, y: 0 }));
      for (let i = 0; i < n; i += 1) {
        for (let j = i + 1; j < n; j += 1) {
          const a = pos.get(nodes[i].id)!;
          const b = pos.get(nodes[j].id)!;
          let dx = a.x - b.x;
          let dy = a.y - b.y;
          let d = Math.sqrt(dx * dx + dy * dy);
          if (d < 0.01) {
            dx = (i + 1) * 0.37;
            dy = (j + 1) * 0.53;
            d = Math.sqrt(dx * dx + dy * dy);
          }
          const f = (k * k) / d;
          const da = disp.get(nodes[i].id)!;
          const db = disp.get(nodes[j].id)!;
          da.x += (dx / d) * f * 0.12;
          da.y += (dy / d) * f * 0.12;
          db.x -= (dx / d) * f * 0.12;
          db.y -= (dy / d) * f * 0.12;
        }
      }
      for (const edge of data.edges) {
        const a = pos.get(edge.source);
        const b = pos.get(edge.target);
        if (!a || !b) continue;
        const dx = a.x - b.x;
        const dy = a.y - b.y;
        const d = Math.sqrt(dx * dx + dy * dy) || 0.01;
        const f = (d * d) / k;
        const da = disp.get(edge.source)!;
        const db = disp.get(edge.target)!;
        da.x -= (dx / d) * f * 0.06;
        da.y -= (dy / d) * f * 0.06;
        db.x += (dx / d) * f * 0.06;
        db.y += (dy / d) * f * 0.06;
      }
      nodes.forEach((node) => {
        const p = pos.get(node.id)!;
        const d = disp.get(node.id)!;
        d.x += (W / 2 - p.x) * 0.008;
        d.y += (H / 2 - p.y) * 0.008;
        const len = Math.sqrt(d.x * d.x + d.y * d.y) || 1;
        const step = Math.min(len, temperature);
        p.x += (d.x / len) * step;
        p.y += (d.y / len) * step;
      });
      temperature *= 0.985;
    }
    nodes.forEach((node) => this.positions.set(node.id, pos.get(node.id)!));
  }

  private cssVar(name: string, fallback: string): string {
    const value = getComputedStyle(document.documentElement).getPropertyValue(name).trim();
    return value || fallback;
  }

  private draw(): void {
    const data = this.data;
    const canvas = this.canvas;
    if (!data || !canvas) return;
    const rect = canvas.getBoundingClientRect();
    const width = Math.max(rect.width, 320);
    const height = Math.max(rect.height, 320);
    const dpr = window.devicePixelRatio || 1;
    canvas.width = Math.round(width * dpr);
    canvas.height = Math.round(height * dpr);
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, width, height);

    const pts = [...this.positions.values()];
    const minX = Math.min(...pts.map((p) => p.x));
    const maxX = Math.max(...pts.map((p) => p.x));
    const minY = Math.min(...pts.map((p) => p.y));
    const maxY = Math.max(...pts.map((p) => p.y));
    const pad = 56;
    const spanX = Math.max(maxX - minX, 1);
    const spanY = Math.max(maxY - minY, 1);
    const scale = Math.min((width - pad * 2) / spanX, (height - pad * 2) / spanY, 2.5);
    const offX = (width - spanX * scale) / 2 - minX * scale;
    const offY = (height - spanY * scale) / 2 - minY * scale;
    this.screen.clear();
    for (const [id, p] of this.positions) {
      this.screen.set(id, { x: p.x * scale + offX, y: p.y * scale + offY });
    }

    const textMuted = this.cssVar("--noty-text-muted", "#66625b");
    const border = this.cssVar("--noty-border", "#d6d2c9");
    const accent = this.cssVar("--noty-accent", "#0b6b66");
    const surface = this.cssVar("--noty-bg-surface", "#ffffff");
    const text = this.cssVar("--noty-text-primary", "#1c1b19");

    ctx.lineWidth = 1;
    ctx.strokeStyle = border;
    for (const e of data.edges) {
      const a = this.screen.get(e.source);
      const b = this.screen.get(e.target);
      if (!a || !b) continue;
      ctx.beginPath();
      ctx.moveTo(a.x, a.y);
      ctx.lineTo(b.x, b.y);
      ctx.stroke();
    }

    for (const node of data.nodes) {
      const p = this.screen.get(node.id);
      if (!p) continue;
      const radius = node.unresolved ? 5 : Math.min(13, 6 + node.degree * 1.2);
      ctx.beginPath();
      ctx.arc(p.x, p.y, radius, 0, Math.PI * 2);
      if (node.unresolved) {
        ctx.fillStyle = surface;
        ctx.fill();
        ctx.setLineDash([3, 3]);
        ctx.strokeStyle = textMuted;
        ctx.lineWidth = 1.5;
        ctx.stroke();
        ctx.setLineDash([]);
      } else {
        ctx.fillStyle = node.degree > 0 ? accent : textMuted;
        ctx.fill();
      }
      if (data.nodes.length <= 60 || node.degree > 0 || this.center) {
        const label = node.label.length > 28 ? `${node.label.slice(0, 27)}…` : node.label;
        ctx.font = `${node.unresolved ? "italic " : ""}12px system-ui, -apple-system, "Segoe UI", sans-serif`;
        ctx.textAlign = "center";
        ctx.textBaseline = "top";
        const metrics = ctx.measureText(label);
        ctx.fillStyle = surface;
        ctx.globalAlpha = 0.78;
        ctx.fillRect(p.x - metrics.width / 2 - 3, p.y + radius + 3, metrics.width + 6, 15);
        ctx.globalAlpha = 1;
        ctx.fillStyle = node.unresolved ? textMuted : text;
        ctx.fillText(label, p.x, p.y + radius + 4);
      }
    }
  }
}
