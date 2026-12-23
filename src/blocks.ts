/** Conversion between Markdown body and the block editor model. */

export type BlockType =
  | "p"
  | "h1"
  | "h2"
  | "h3"
  | "bullet"
  | "numbered"
  | "todo"
  | "quote"
  | "callout"
  | "code"
  | "divider"
  | "table"
  | "toggle";

export interface Block {
  id: string;
  type: BlockType;
  text: string;
  checked?: boolean;
  calloutKind?: string;
}

export const BLOCK_LABELS: Record<BlockType, string> = {
  p: "Текст",
  h1: "Заголовок 1",
  h2: "Заголовок 2",
  h3: "Заголовок 3",
  bullet: "Список",
  numbered: "Нумерованный список",
  todo: "Задача",
  quote: "Цитата",
  callout: "Callout",
  code: "Код",
  divider: "Разделитель",
  table: "Таблица",
  toggle: "Toggle",
};

let counter = 0;
export function newBlock(type: BlockType, text = "", extra: Partial<Block> = {}): Block {
  counter += 1;
  return { id: `b${Date.now().toString(36)}-${counter}`, type, text, ...extra };
}

/** Split optional YAML frontmatter from the Markdown body, preserving the raw prefix. */
export function splitFrontmatter(content: string): { front: string | null; body: string } {
  const m = /^(---\r?\n[\s\S]*?\r?\n---\r?\n?)/.exec(content);
  if (!m) return { front: null, body: content };
  return { front: m[1].replace(/\r\n/g, "\n"), body: content.slice(m[0].length) };
}

const HEADING_RE = /^(#{1,6})\s+(.*)$/;
const TODO_RE = /^\s*[-*+]\s+\[([ xX])\]\s?(.*)$/;
const BULLET_RE = /^\s*[-*+]\s+(.*)$/;
const NUMBERED_RE = /^\s*\d+[.)]\s+(.*)$/;
const DIVIDER_RE = /^\s*(---+|\*\*\*+|___+)\s*$/;
const CALLOUT_RE = /^>\s*\[!([A-Za-z]+)\]\s*(.*)$/;

function isBlockStart(line: string): boolean {
  return (
    HEADING_RE.test(line) ||
    TODO_RE.test(line) ||
    BULLET_RE.test(line) ||
    NUMBERED_RE.test(line) ||
    /^\s*>\s?/.test(line) ||
    /^\s*```/.test(line) ||
    /^\s*\|/.test(line) ||
    /^\s*<details/i.test(line) ||
    DIVIDER_RE.test(line)
  );
}

export function parseMarkdownToBlocks(body: string): Block[] {
  const lines = body.replace(/\r\n/g, "\n").split("\n");
  const blocks: Block[] = [];
  let i = 0;
  while (i < lines.length) {
    const line = lines[i];
    if (line.trim() === "") {
      i += 1;
      continue;
    }
    // fenced code
    if (/^\s*```/.test(line)) {
      i += 1;
      const code: string[] = [];
      while (i < lines.length && !/^\s*```\s*$/.test(lines[i])) {
        code.push(lines[i]);
        i += 1;
      }
      if (i < lines.length) i += 1;
      blocks.push(newBlock("code", code.join("\n")));
      continue;
    }
    // <details> toggle
    if (/^\s*<details/i.test(line)) {
      const collected: string[] = [line];
      i += 1;
      while (i < lines.length && !/<\/details>/i.test(lines[i])) {
        collected.push(lines[i]);
        i += 1;
      }
      if (i < lines.length) {
        collected.push(lines[i]);
        i += 1;
      }
      const raw = collected.join("\n");
      const summaryMatch = /<summary[^>]*>([\s\S]*?)<\/summary>/i.exec(raw);
      const summary = summaryMatch ? summaryMatch[1].trim() : "Toggle";
      const rest = raw
        .replace(/<details[^>]*>/i, "")
        .replace(/<summary[^>]*>[\s\S]*?<\/summary>/i, "")
        .replace(/<\/details>/i, "")
        .trim();
      blocks.push(newBlock("toggle", rest ? `${summary}\n${rest}` : summary));
      continue;
    }
    // table
    if (/^\s*\|/.test(line)) {
      const rows: string[] = [];
      while (i < lines.length && /^\s*\|/.test(lines[i])) {
        rows.push(lines[i]);
        i += 1;
      }
      blocks.push(newBlock("table", rows.join("\n")));
      continue;
    }
    // divider
    if (DIVIDER_RE.test(line)) {
      blocks.push(newBlock("divider", ""));
      i += 1;
      continue;
    }
    // blockquote / callout
    if (/^\s*>\s?/.test(line)) {
      const qLines: string[] = [];
      while (i < lines.length && /^\s*>\s?/.test(lines[i])) {
        qLines.push(lines[i].replace(/^\s*>\s?/, ""));
        i += 1;
      }
      const cm = CALLOUT_RE.exec(`> ${qLines[0] ?? ""}`);
      if (cm) {
        const title = (qLines[0].replace(/^\s*\[![A-Za-z]+\]\s*/, "") || "").trim();
        const rest = qLines.slice(1).join("\n");
        blocks.push(newBlock("callout", rest ? `${title}\n${rest}`.trim() : title, { calloutKind: cm[1].toUpperCase() }));
      } else {
        blocks.push(newBlock("quote", qLines.join("\n")));
      }
      continue;
    }
    const h = HEADING_RE.exec(line);
    if (h) {
      const level = h[1].length;
      blocks.push(newBlock(level === 1 ? "h1" : level === 2 ? "h2" : "h3", h[2].trim()));
      i += 1;
      continue;
    }
    const td = TODO_RE.exec(line);
    if (td) {
      blocks.push(newBlock("todo", td[2].trim(), { checked: td[1].toLowerCase() === "x" }));
      i += 1;
      continue;
    }
    const b = BULLET_RE.exec(line);
    if (b) {
      blocks.push(newBlock("bullet", b[1].trim()));
      i += 1;
      continue;
    }
    const num = NUMBERED_RE.exec(line);
    if (num) {
      blocks.push(newBlock("numbered", num[1].trim()));
      i += 1;
      continue;
    }
    // paragraph: collect until blank or another block start
    const para: string[] = [line];
    i += 1;
    while (i < lines.length && lines[i].trim() !== "" && !isBlockStart(lines[i])) {
      para.push(lines[i]);
      i += 1;
    }
    blocks.push(newBlock("p", para.join("\n").trim()));
  }
  if (blocks.length === 0) blocks.push(newBlock("p", ""));
  return blocks;
}

function prefixLines(text: string, prefix: string, continuation = ""): string {
  return text
    .split("\n")
    .map((l, idx) => (idx === 0 ? prefix + l : continuation + l))
    .join("\n");
}

export function serializeBlocks(blocks: Block[]): string {
  const out: string[] = [];
  for (const b of blocks) {
    switch (b.type) {
      case "p":
        if (b.text.trim() !== "") out.push(b.text);
        break;
      case "h1":
        if (b.text.trim()) out.push(`# ${b.text.trim()}`);
        break;
      case "h2":
        if (b.text.trim()) out.push(`## ${b.text.trim()}`);
        break;
      case "h3":
        if (b.text.trim()) out.push(`### ${b.text.trim()}`);
        break;
      case "bullet":
        if (b.text.trim()) out.push(prefixLines(b.text, "- ", "  "));
        break;
      case "numbered":
        if (b.text.trim()) {
          out.push(
            b.text
              .split("\n")
              .map((l, idx) => `${idx + 1}. ${l}`)
              .join("\n"),
          );
        }
        break;
      case "todo":
        if (b.text.trim()) out.push(prefixLines(b.text, `- [${b.checked ? "x" : " "}] `, "  "));
        break;
      case "quote":
        if (b.text.trim()) out.push(prefixLines(b.text, "> "));
        break;
      case "callout": {
        const kind = (b.calloutKind || "NOTE").toUpperCase();
        const lines = b.text.split("\n");
        const first = lines[0]?.trim() ?? "";
        const rest = lines.slice(1);
        const header = first ? `> [!${kind}] ${first}` : `> [!${kind}]`;
        out.push([header, ...rest.map((l) => `> ${l}`)].join("\n"));
        break;
      }
      case "code":
        out.push("```\n" + b.text + "\n```");
        break;
      case "divider":
        out.push("---");
        break;
      case "table":
        if (b.text.trim()) out.push(b.text.trim());
        break;
      case "toggle": {
        const lines = b.text.split("\n");
        const summary = lines[0]?.trim() || "Toggle";
        const rest = lines.slice(1).join("\n").trim();
        out.push(`<details>\n<summary>${summary}</summary>\n\n${rest}\n\n</details>`);
        break;
      }
    }
  }
  return out.join("\n\n") + "\n";
}

export function plainToHtml(text: string): string {
  return text
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/\n/g, "<br>");
}
