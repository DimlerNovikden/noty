import { invoke } from "@tauri-apps/api/core";

export interface VaultInfo {
  path: string;
  name: string;
  notes: number;
  links: number;
  tags: number;
  theme: string;
}

export interface TreeNode {
  name: string;
  path: string;
  is_dir: boolean;
  children: TreeNode[];
}

export interface LinkRef {
  target: string;
  alias: string | null;
  anchor: string | null;
  kind: string;
}

export interface LinkItem {
  path: string;
  title: string;
  context: string;
}

export interface Backlinks {
  backlinks: LinkItem[];
  unlinked: LinkItem[];
}

export interface NoteDoc {
  path: string;
  title: string;
  content: string;
  frontmatter: Record<string, unknown> | null;
  links: LinkRef[];
  tags: string[];
  backlinks: Backlinks;
  templates: TemplateInfo[];
}

export interface TemplateInfo {
  name: string;
  path: string;
}

export interface SearchHit {
  path: string;
  title: string;
  snippet: string;
  score: number;
}

export interface GraphNode {
  id: string;
  label: string;
  path: string | null;
  unresolved: boolean;
  degree: number;
}

export interface GraphEdge {
  source: string;
  target: string;
}

export interface GraphData {
  nodes: GraphNode[];
  edges: GraphEdge[];
}

export interface TagCount {
  name: string;
  count: number;
}

export interface RelationDef {
  database: string;
  two_way_property?: string | null;
}

export interface RollupDef {
  relation_property: string;
  target_property: string;
  aggregate: string;
}

export interface FormulaDef {
  expression: string;
}

export type PropertyType =
  | "text"
  | "number"
  | "select"
  | "multi_select"
  | "status"
  | "date"
  | "checkbox"
  | "url"
  | "email"
  | "tags"
  | "relation"
  | "rollup"
  | "formula";

export interface PropertyDef {
  name: string;
  type: PropertyType;
  options?: string[];
  relation?: RelationDef | null;
  rollup?: RollupDef | null;
  formula?: FormulaDef | null;
}

export interface ViewConfig {
  group_by?: string | null;
  date_property?: string | null;
  start_property?: string | null;
  end_property?: string | null;
  sort?: { property: string; direction: string } | null;
  visible_properties?: string[] | null;
}

export interface ViewDef {
  id: string;
  name: string;
  type: string;
  config: ViewConfig;
}

export interface DatabaseDef {
  id: string;
  name: string;
  properties: PropertyDef[];
  views: ViewDef[];
}

export type CellValue = string | number | boolean | string[] | null | undefined;

export interface Row {
  path: string;
  title: string;
  cells: Record<string, CellValue>;
}

export interface DbViewData {
  database: DatabaseDef;
  rows: Row[];
}

export interface ImportReport {
  source: string;
  imported_notes: number;
  imported_assets: number;
  databases: number;
  skipped: number;
  warnings: string[];
}

export interface AiConfig {
  provider: string;
  base_url: string;
  model: string;
}

export interface AiConfigView extends AiConfig {
  has_key: boolean;
  key_source: string | null;
}

export interface ContextChunk {
  path: string;
  title: string;
  text: string;
}

export interface AiContextView {
  chunks: ContextChunk[];
  provider: string;
  model: string;
  has_key: boolean;
  configured: boolean;
}

export interface AiAnswer {
  answer: string;
  sources: { path: string; title: string }[];
}

export interface AppInfo {
  version: string;
  telemetry: boolean;
  network: string;
  hasVault: boolean;
  aiKeySources: string | null;
}

export const api = {
  vaultOpen: (path: string) => invoke<VaultInfo>("vault_open", { path }),
  vaultInfo: () => invoke<VaultInfo>("vault_info_cmd"),
  vaultTree: () => invoke<TreeNode[]>("vault_tree"),
  vaultSync: () => invoke<VaultInfo>("vault_sync"),
  noteRead: (path: string) => invoke<NoteDoc>("note_read", { path }),
  noteSave: (path: string, content: string) => invoke<NoteDoc>("note_save", { path, content }),
  noteCreate: (title: string, template: string | null = null) => invoke<NoteDoc>("note_create", { title, template }),
  noteRename: (from: string, to: string) => invoke<string>("note_rename", { from, to }),
  noteDelete: (path: string) => invoke<void>("note_delete", { path }),
  dailyNote: (date: string | null = null) => invoke<NoteDoc>("daily_note", { date }),
  search: (query: string) => invoke<SearchHit[]>("search", { query }),
  graph: (center: string | null = null, depth = 2) => invoke<GraphData>("graph", { center, depth }),
  backlinks: (path: string) => invoke<Backlinks>("backlinks", { path }),
  tags: () => invoke<TagCount[]>("tags"),
  templatesList: () => invoke<TemplateInfo[]>("templates_list"),
  dbList: () => invoke<DatabaseDef[]>("db_list"),
  dbCreate: (name: string) => invoke<DatabaseDef>("db_create", { name }),
  dbDelete: (id: string) => invoke<void>("db_delete", { id }),
  dbGet: (id: string) => invoke<DbViewData>("db_get", { id }),
  dbAddRow: (id: string, title: string, props: Record<string, CellValue> = {}) =>
    invoke<DbViewData>("db_add_row", { id, title, props }),
  dbSetCell: (id: string, rowPath: string, prop: string, value: CellValue) =>
    invoke<DbViewData>("db_set_cell", { id, rowPath, prop, value: value === undefined ? null : value }),
  dbDeleteRow: (id: string, rowPath: string) => invoke<DbViewData>("db_delete_row", { id, rowPath }),
  dbAddProperty: (id: string, prop: PropertyDef) => invoke<DatabaseDef>("db_add_property", { id, prop }),
  importObsidian: (path: string) => invoke<ImportReport>("import_obsidian_cmd", { path }),
  importNotion: (path: string) => invoke<ImportReport>("import_notion_cmd", { path }),
  aiConfigGet: () => invoke<AiConfigView>("ai_config_get"),
  aiConfigSet: (config: AiConfig, apiKey: string | null, clearKey: boolean) =>
    invoke<AiConfigView>("ai_config_set", { config, apiKey, clearKey }),
  aiContext: (mode: string, prompt: string, notePath: string | null) =>
    invoke<AiContextView>("ai_context", { mode, prompt, notePath }),
  aiGenerate: (mode: string, prompt: string, notePath: string | null) =>
    invoke<AiAnswer>("ai_generate", { mode, prompt, notePath }),
  appInfo: () => invoke<AppInfo>("app_info"),
  networkOnline: () => invoke<boolean | null>("network_online"),
  defaultVault: () => invoke<string | null>("default_vault"),
  vaultOpenDemo: () => invoke<VaultInfo>("vault_open_demo"),
};

export function escapeHtml(s: string): string {
  return s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
}

/** Backend snippets only ever contain <mark> tags created by FTS5; escape everything else. */
export function safeSnippet(s: string): string {
  return escapeHtml(s).replace(/&lt;mark&gt;/g, "<mark>").replace(/&lt;\/mark&gt;/g, "</mark>");
}

export function basename(path: string): string {
  return path.split("/").pop() || path;
}

export function dirname(path: string): string {
  const i = path.lastIndexOf("/");
  return i >= 0 ? path.slice(0, i) : "";
}

export function formatCell(v: CellValue): string {
  if (v === null || v === undefined || v === "") return "";
  if (Array.isArray(v)) return v.join(", ");
  if (typeof v === "boolean") return v ? "Да" : "Нет";
  if (typeof v === "number") return String(Math.round(v * 1e6) / 1e6);
  return String(v);
}
