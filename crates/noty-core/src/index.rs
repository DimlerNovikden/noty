//! SQLite + FTS5 index. The index is a rebuildable cache of the Markdown vault.

use crate::error::Result;
use crate::markdown::parse_note;
use crate::search::parse_query;
use crate::vault::Vault;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use std::collections::{HashMap, HashSet, VecDeque};
use std::hash::{Hash, Hasher};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NoteMeta {
    pub path: String,
    pub title: String,
    pub aliases: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchHit {
    pub path: String,
    pub title: String,
    pub snippet: String,
    pub score: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LinkItem {
    pub path: String,
    pub title: String,
    pub context: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Backlinks {
    pub backlinks: Vec<LinkItem>,
    pub unlinked: Vec<LinkItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphNode {
    pub id: String,
    pub label: String,
    pub path: Option<String>,
    pub unresolved: bool,
    pub degree: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphEdge {
    pub source: String,
    pub target: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GraphData {
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<GraphEdge>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TagCount {
    pub name: String,
    pub count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct IndexStats {
    pub notes: usize,
    pub links: usize,
    pub tags: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NoteJson {
    pub path: String,
    pub title: String,
    pub frontmatter: Json,
}

#[derive(Debug, Clone)]
struct RawLink {
    target: String,
    target_norm: String,
    alias: Option<String>,
    anchor: Option<String>,
    kind: String,
}

pub fn normalize_target(target: &str) -> String {
    let mut t = target.trim().replace('\\', "/").to_lowercase();
    while let Some(rest) = t.strip_prefix("./") {
        t = rest.to_string();
    }
    if let Some(rest) = t.strip_suffix(".md") {
        t = rest.to_string();
    }
    while t.starts_with('/') {
        t = t.trim_start_matches('/').to_string();
    }
    t
}

pub fn aliases_from_frontmatter(fm: Option<&Json>) -> Vec<String> {
    let Some(fm) = fm else { return Vec::new() };
    let mut out = Vec::new();
    for key in ["aliases", "alias"] {
        match fm.get(key) {
            Some(Json::Array(arr)) => {
                for v in arr {
                    if let Some(s) = v.as_str() {
                        out.push(s.to_lowercase());
                    }
                }
            }
            Some(Json::String(s)) => out.push(s.to_lowercase()),
            _ => {}
        }
    }
    out
}

fn hash_content(content: &str) -> String {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    content.hash(&mut h);
    format!("{:016x}", h.finish())
}

fn escape_like(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

fn snippet_from_content(content: &str, max: usize) -> String {
    let flat: String = content.split_whitespace().collect::<Vec<_>>().join(" ");
    let escaped = flat
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    if escaped.chars().count() <= max {
        escaped
    } else {
        let cut: String = escaped.chars().take(max).collect();
        format!("{cut}…")
    }
}

fn context_line(content: &str, needle: &str) -> String {
    let needle_l = needle.to_lowercase();
    for line in content.lines() {
        if line.to_lowercase().contains(&needle_l) {
            let trimmed = line.trim();
            if trimmed.chars().count() > 180 {
                return format!("{}…", trimmed.chars().take(180).collect::<String>());
            }
            return trimmed.to_string();
        }
    }
    String::new()
}

pub struct Index {
    conn: Connection,
}

impl Index {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        let mut idx = Self { conn };
        idx.migrate()?;
        Ok(idx)
    }

    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        let mut idx = Self { conn };
        idx.migrate()?;
        Ok(idx)
    }

    fn migrate(&mut self) -> Result<()> {
        self.conn.execute_batch(
            r#"
            CREATE TABLE IF NOT EXISTS notes (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                path TEXT NOT NULL UNIQUE,
                title TEXT NOT NULL,
                mtime INTEGER NOT NULL,
                size INTEGER NOT NULL,
                hash TEXT,
                frontmatter TEXT,
                content TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS links (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                source_id INTEGER NOT NULL REFERENCES notes(id) ON DELETE CASCADE,
                target TEXT NOT NULL,
                target_norm TEXT NOT NULL,
                alias TEXT,
                anchor TEXT,
                kind TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_links_target_norm ON links(target_norm);
            CREATE INDEX IF NOT EXISTS idx_links_source ON links(source_id);
            CREATE TABLE IF NOT EXISTS tags (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL UNIQUE
            );
            CREATE TABLE IF NOT EXISTS note_tags (
                note_id INTEGER NOT NULL REFERENCES notes(id) ON DELETE CASCADE,
                tag_id INTEGER NOT NULL REFERENCES tags(id) ON DELETE CASCADE,
                PRIMARY KEY (note_id, tag_id)
            );
            CREATE VIRTUAL TABLE IF NOT EXISTS notes_fts USING fts5(
                title, content, tokenize='unicode61 remove_diacritics 2'
            );
            PRAGMA user_version = 1;
            "#,
        )?;
        Ok(())
    }

    fn index_into(
        tx: &rusqlite::Transaction<'_>,
        rel: &str,
        content: &str,
        mtime: i64,
        size: i64,
    ) -> Result<()> {
        if let Some(old_id) = tx
            .query_row("SELECT id FROM notes WHERE path = ?1", [rel], |r| {
                r.get::<_, i64>(0)
            })
            .optional()?
        {
            tx.execute("DELETE FROM notes_fts WHERE rowid = ?1", [old_id])?;
            tx.execute("DELETE FROM notes WHERE id = ?1", [old_id])?;
        }
        let parsed = parse_note(rel, content);
        let fm_json = match &parsed.frontmatter {
            Some(v) => Some(serde_json::to_string(v)?),
            None => None,
        };
        let hash = hash_content(content);
        tx.execute(
            "INSERT INTO notes (path, title, mtime, size, hash, frontmatter, content) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![rel, parsed.title, mtime, size, hash, fm_json, content],
        )?;
        let id = tx.last_insert_rowid();
        tx.execute(
            "INSERT INTO notes_fts (rowid, title, content) VALUES (?1, ?2, ?3)",
            params![id, parsed.title, parsed.search_text],
        )?;
        let raw_links: Vec<RawLink> = parsed
            .links
            .iter()
            .map(|l| RawLink {
                target: l.target.clone(),
                target_norm: normalize_target(&l.target),
                alias: l.alias.clone(),
                anchor: l.anchor.clone(),
                kind: l.kind.clone(),
            })
            .collect();
        for l in &raw_links {
            tx.execute(
                "INSERT INTO links (source_id, target, target_norm, alias, anchor, kind) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![id, l.target, l.target_norm, l.alias, l.anchor, l.kind],
            )?;
        }
        for tag in &parsed.tags {
            tx.execute("INSERT OR IGNORE INTO tags (name) VALUES (?1)", [tag])?;
            let tag_id: i64 =
                tx.query_row("SELECT id FROM tags WHERE name = ?1", [tag], |r| r.get(0))?;
            tx.execute(
                "INSERT OR IGNORE INTO note_tags (note_id, tag_id) VALUES (?1, ?2)",
                params![id, tag_id],
            )?;
        }
        Ok(())
    }

    /// Index content directly (used by tests and by importers before a full reindex).
    pub fn index_content(&mut self, rel: &str, content: &str, mtime: i64, size: i64) -> Result<()> {
        let tx = self.conn.transaction()?;
        Self::index_into(&tx, rel, content, mtime, size)?;
        tx.commit()?;
        Ok(())
    }

    pub fn index_file(&mut self, vault: &Vault, rel: &str) -> Result<()> {
        let path = vault.resolve_existing(rel)?;
        let content = vault.read_note(rel)?;
        let meta = std::fs::metadata(&path)?;
        let mtime = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        self.index_content(rel, &content, mtime, meta.len() as i64)
    }

    pub fn remove_path(&mut self, rel: &str) -> Result<()> {
        let tx = self.conn.transaction()?;
        if let Some(id) = tx
            .query_row("SELECT id FROM notes WHERE path = ?1", [rel], |r| {
                r.get::<_, i64>(0)
            })
            .optional()?
        {
            tx.execute("DELETE FROM notes_fts WHERE rowid = ?1", [id])?;
            tx.execute("DELETE FROM notes WHERE id = ?1", [id])?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn rename_path(&mut self, old: &str, new: &str) -> Result<()> {
        let tx = self.conn.transaction()?;
        tx.execute(
            "UPDATE notes SET path = ?1 WHERE path = ?2",
            params![new, old],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn reindex_vault(&mut self, vault: &Vault) -> Result<IndexStats> {
        let files = vault.md_files()?;
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM notes_fts", [])?;
        tx.execute("DELETE FROM notes", [])?;
        tx.execute("DELETE FROM tags", [])?;
        for rel in &files {
            let full = vault.root().join(rel);
            let Ok(bytes) = std::fs::read(&full) else {
                continue;
            };
            let content = String::from_utf8_lossy(&bytes).to_string();
            let meta = std::fs::metadata(&full).ok();
            let mtime = meta
                .as_ref()
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            let size = meta
                .as_ref()
                .map(|m| m.len() as i64)
                .unwrap_or(bytes.len() as i64);
            Self::index_into(&tx, rel, &content, mtime, size)?;
        }
        tx.commit()?;
        self.stats()
    }

    pub fn stats(&self) -> Result<IndexStats> {
        let notes: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM notes", [], |r| r.get(0))?;
        let links: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM links", [], |r| r.get(0))?;
        let tags: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM tags", [], |r| r.get(0))?;
        Ok(IndexStats {
            notes: notes as usize,
            links: links as usize,
            tags: tags as usize,
        })
    }

    pub fn note_content(&self, rel: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row("SELECT content FROM notes WHERE path = ?1", [rel], |r| {
                r.get::<_, String>(0)
            })
            .optional()?)
    }

    pub fn note_title(&self, rel: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row("SELECT title FROM notes WHERE path = ?1", [rel], |r| {
                r.get::<_, String>(0)
            })
            .optional()?)
    }

    pub fn all_metas(&self) -> Result<Vec<NoteMeta>> {
        let mut stmt = self
            .conn
            .prepare("SELECT path, title, frontmatter FROM notes ORDER BY title COLLATE NOCASE")?;
        let rows = stmt.query_map([], |r| {
            let path: String = r.get(0)?;
            let title: String = r.get(1)?;
            let fm: Option<String> = r.get(2)?;
            Ok((path, title, fm))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (path, title, fm) = row?;
            let fm_json: Option<Json> = fm.and_then(|s| serde_json::from_str(&s).ok());
            let aliases = aliases_from_frontmatter(fm_json.as_ref());
            out.push(NoteMeta {
                path,
                title,
                aliases,
            });
        }
        Ok(out)
    }

    pub fn all_paths(&self) -> Result<Vec<String>> {
        let mut stmt = self.conn.prepare("SELECT path FROM notes ORDER BY path")?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn notes_with_frontmatter(&self) -> Result<Vec<NoteJson>> {
        let mut stmt = self
            .conn
            .prepare("SELECT path, title, frontmatter FROM notes WHERE frontmatter IS NOT NULL ORDER BY path")?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, Option<String>>(2)?,
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (path, title, fm) = row?;
            if let Some(fm) = fm.and_then(|s| serde_json::from_str::<Json>(&s).ok()) {
                out.push(NoteJson {
                    path,
                    title,
                    frontmatter: fm,
                });
            }
        }
        Ok(out)
    }

    fn note_tags_for(&self, path: &str) -> Result<Vec<String>> {
        let mut stmt = self.conn.prepare(
            "SELECT t.name FROM tags t JOIN note_tags nt ON nt.tag_id = t.id JOIN notes n ON n.id = nt.note_id WHERE n.path = ?1",
        )?;
        let rows = stmt.query_map([path], |r| r.get::<_, String>(0))?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    fn matches_filters(
        &self,
        path: &str,
        title: &str,
        pq: &crate::search::ParsedQuery,
    ) -> Result<bool> {
        let path_l = path.to_lowercase();
        let title_l = title.to_lowercase();
        if pq.path.iter().any(|p| !path_l.contains(&p.to_lowercase())) {
            return Ok(false);
        }
        if pq
            .title
            .iter()
            .any(|t| !title_l.contains(&t.to_lowercase()))
        {
            return Ok(false);
        }
        if !pq.tag.is_empty() {
            let tags = self.note_tags_for(path)?;
            for want in &pq.tag {
                let want_l = want.to_lowercase();
                let prefix = format!("{want_l}/");
                if !tags.iter().any(|t| t == &want_l || t.starts_with(&prefix)) {
                    return Ok(false);
                }
            }
        }
        Ok(true)
    }

    fn execute_fts(&self, fts: &str, pq: &crate::search::ParsedQuery) -> Result<Vec<SearchHit>> {
        let sql = "SELECT n.path, n.title, snippet(notes_fts, -1, '<mark>', '</mark>', '…', 16) AS snip, bm25(notes_fts, 8.0, 1.0) AS rank \
             FROM notes_fts JOIN notes n ON n.id = notes_fts.rowid WHERE notes_fts MATCH ? ORDER BY rank LIMIT 300";
        let mut stmt = self.conn.prepare(sql)?;
        let rows = stmt.query_map([fts], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, Option<String>>(2)?,
                r.get::<_, f64>(3).unwrap_or(0.0),
            ))
        })?;
        let mut hits = Vec::new();
        for row in rows {
            let (path, title, snip, score) = row?;
            if !self.matches_filters(&path, &title, pq)? {
                continue;
            }
            let mut snippet = snip.unwrap_or_default();
            if snippet.trim().is_empty() {
                let content = self.note_content(&path)?.unwrap_or_default();
                snippet = snippet_from_content(&content, 160);
            }
            hits.push(SearchHit {
                path,
                title,
                snippet,
                score,
            });
            if hits.len() >= 60 {
                break;
            }
        }
        Ok(hits)
    }

    fn execute_plain(&self, pq: &crate::search::ParsedQuery) -> Result<Vec<SearchHit>> {
        let mut stmt = self
            .conn
            .prepare("SELECT path, title, content FROM notes ORDER BY title COLLATE NOCASE")?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })?;
        let mut hits = Vec::new();
        for row in rows {
            let (path, title, content) = row?;
            if !self.matches_filters(&path, &title, pq)? {
                continue;
            }
            hits.push(SearchHit {
                path,
                title,
                snippet: snippet_from_content(&content, 160),
                score: 0.0,
            });
            if hits.len() >= 100 {
                break;
            }
        }
        Ok(hits)
    }

    pub fn search(&self, raw: &str) -> Result<Vec<SearchHit>> {
        let pq = parse_query(raw);
        if let Some(fts) = &pq.fts {
            match self.execute_fts(fts, &pq) {
                Ok(hits) => return Ok(hits),
                Err(_) => {
                    // Retry with conservative AND expression (handles odd boolean combinations).
                    if let Some(plain) = &pq.plain {
                        if plain != fts {
                            if let Ok(hits) = self.execute_fts(plain, &pq) {
                                return Ok(hits);
                            }
                        }
                    }
                }
            }
        }
        self.execute_plain(&pq)
    }

    fn resolve_with(
        &self,
        target: &str,
        metas: &[NoteMeta],
        map: &HashMap<String, String>,
    ) -> Option<String> {
        let norm = normalize_target(target);
        if let Some(p) = map.get(&norm) {
            return Some(p.clone());
        }
        // path may be relative to the source folder; try suffix match
        for m in metas {
            if norm.ends_with(&format!("/{}", normalize_target(&m.path))) {
                return Some(m.path.clone());
            }
        }
        None
    }

    fn build_name_map(metas: &[NoteMeta]) -> HashMap<String, String> {
        let mut map = HashMap::new();
        for m in metas {
            let path_norm = normalize_target(&m.path);
            let stem = path_norm
                .rsplit('/')
                .next()
                .unwrap_or(&path_norm)
                .to_string();
            let title = m.title.to_lowercase();
            // Priority: full path, then stem, then title, then aliases.
            map.entry(path_norm).or_insert_with(|| m.path.clone());
            map.entry(stem.clone()).or_insert_with(|| m.path.clone());
            map.entry(title).or_insert_with(|| m.path.clone());
            for a in &m.aliases {
                map.entry(a.clone()).or_insert_with(|| m.path.clone());
            }
        }
        map
    }

    pub fn backlinks(&self, rel: &str) -> Result<Backlinks> {
        let metas = self.all_metas()?;
        let map = Self::build_name_map(&metas);
        let target_meta = metas.iter().find(|m| m.path == rel);
        let Some(target_meta) = target_meta else {
            return Ok(Backlinks {
                backlinks: Vec::new(),
                unlinked: Vec::new(),
            });
        };
        let title_l = target_meta.title.to_lowercase();
        let path_norm = normalize_target(&target_meta.path);
        let mut stmt = self.conn.prepare(
            "SELECT l.target, n.path, n.title, n.content FROM links l JOIN notes n ON n.id = l.source_id ORDER BY n.path",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
            ))
        })?;
        let mut seen = HashSet::new();
        let mut backlinks = Vec::new();
        for row in rows {
            let (target, src_path, src_title, src_content) = row?;
            if src_path == rel {
                continue;
            }
            let resolved = self.resolve_with(&target, &metas, &map);
            let is_match = resolved.as_deref() == Some(rel)
                || normalize_target(&target) == path_norm
                || normalize_target(&target) == title_l
                || target_meta
                    .aliases
                    .iter()
                    .any(|a| a == &normalize_target(&target));
            if is_match && seen.insert(src_path.clone()) {
                let mut context = context_line(&src_content, &format!("[[{}", target));
                if context.is_empty() {
                    context = context_line(&src_content, &target);
                }
                backlinks.push(LinkItem {
                    path: src_path,
                    title: src_title,
                    context,
                });
            }
        }
        let mut unlinked = Vec::new();
        if target_meta.title.chars().count() >= 3 {
            let pattern = format!("%{}%", escape_like(&title_l));
            let mut ustmt = self.conn.prepare(
                "SELECT path, title, content FROM notes WHERE path != ?1 AND lower(content) LIKE ?2 ESCAPE '\\' ORDER BY title LIMIT 30",
            )?;
            let urows = ustmt.query_map(params![rel, pattern], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            })?;
            for row in urows {
                let (p, t, c) = row?;
                if backlinks.iter().any(|b| b.path == p) || seen.contains(&p) {
                    continue;
                }
                let ctx = context_line(&c, &target_meta.title);
                if !ctx.is_empty() {
                    unlinked.push(LinkItem {
                        path: p,
                        title: t,
                        context: ctx,
                    });
                }
                if unlinked.len() >= 10 {
                    break;
                }
            }
        }
        Ok(Backlinks {
            backlinks,
            unlinked,
        })
    }

    pub fn graph(&self, center: Option<&str>, depth: usize) -> Result<GraphData> {
        let metas = self.all_metas()?;
        let map = Self::build_name_map(&metas);
        let mut nodes: HashMap<String, GraphNode> = HashMap::new();
        for m in &metas {
            nodes.insert(
                m.path.clone(),
                GraphNode {
                    id: m.path.clone(),
                    label: m.title.clone(),
                    path: Some(m.path.clone()),
                    unresolved: false,
                    degree: 0,
                },
            );
        }
        let mut stmt = self
            .conn
            .prepare("SELECT n.path, l.target FROM links l JOIN notes n ON n.id = l.source_id")?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        let mut edges: Vec<GraphEdge> = Vec::new();
        let mut edge_set: HashSet<(String, String)> = HashSet::new();
        for row in rows {
            let (source, target) = row?;
            let resolved = self.resolve_with(&target, &metas, &map);
            let target_id = match resolved {
                Some(p) => p,
                None => {
                    let norm = normalize_target(&target);
                    let id = format!("unresolved:{norm}");
                    nodes.entry(id.clone()).or_insert_with(|| GraphNode {
                        id: id.clone(),
                        label: target.clone(),
                        path: None,
                        unresolved: true,
                        degree: 0,
                    });
                    id
                }
            };
            if source == target_id {
                continue;
            }
            if edge_set.insert((source.clone(), target_id.clone())) {
                edges.push(GraphEdge {
                    source,
                    target: target_id,
                });
            }
        }
        let mut keep: Option<HashSet<String>> = None;
        if let Some(center) = center {
            if !nodes.contains_key(center) {
                return Ok(GraphData {
                    nodes: Vec::new(),
                    edges: Vec::new(),
                });
            }
            let mut adj: HashMap<&str, Vec<&str>> = HashMap::new();
            for e in &edges {
                adj.entry(e.source.as_str())
                    .or_default()
                    .push(e.target.as_str());
                adj.entry(e.target.as_str())
                    .or_default()
                    .push(e.source.as_str());
            }
            let mut visited: HashSet<String> = HashSet::new();
            let mut q: VecDeque<(String, usize)> = VecDeque::new();
            visited.insert(center.to_string());
            q.push_back((center.to_string(), 0));
            while let Some((cur, d)) = q.pop_front() {
                if d >= depth.max(1) {
                    continue;
                }
                if let Some(nbrs) = adj.get(cur.as_str()) {
                    for n in nbrs {
                        if visited.insert((*n).to_string()) {
                            q.push_back(((*n).to_string(), d + 1));
                        }
                    }
                }
            }
            keep = Some(visited);
        }
        if let Some(k) = &keep {
            edges.retain(|e| k.contains(&e.source) && k.contains(&e.target));
            nodes.retain(|id, _| k.contains(id));
        }
        for e in &edges {
            if let Some(n) = nodes.get_mut(&e.source) {
                n.degree += 1;
            }
            if let Some(n) = nodes.get_mut(&e.target) {
                n.degree += 1;
            }
        }
        let mut node_list: Vec<GraphNode> = nodes.into_values().collect();
        node_list.sort_by(|a, b| {
            b.degree
                .cmp(&a.degree)
                .then_with(|| a.label.to_lowercase().cmp(&b.label.to_lowercase()))
        });
        Ok(GraphData {
            nodes: node_list,
            edges,
        })
    }

    pub fn tags(&self) -> Result<Vec<TagCount>> {
        let mut stmt = self.conn.prepare(
            "SELECT t.name, COUNT(*) AS c FROM tags t JOIN note_tags nt ON nt.tag_id = t.id GROUP BY t.id ORDER BY c DESC, t.name",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(TagCount {
                name: r.get(0)?,
                count: r.get::<_, i64>(1)? as usize,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    fn seeded() -> (tempfile::TempDir, Vault, Index) {
        let dir = tempdir().unwrap();
        let vault = Vault::open(dir.path()).unwrap();
        vault.write_atomic("Проект.md", "---\ntitle: Проект Альфа\naliases: [alpha]\n---\n# Проект Альфа\n\nСвязан с [[Идея]] и [[Дизайн|дизайном]]. #работа #проект/альфа\n").unwrap();
        vault
            .write_atomic(
                "Идея.md",
                "# Идея\n\nНовая идея для [[Проект]] и ссылка на [дизайн](Дизайн.md). #идеи\n",
            )
            .unwrap();
        vault
            .write_atomic(
                "Дизайн.md",
                "# Дизайн\n\nОписание дизайна. [[Несуществующая]]\n",
            )
            .unwrap();
        vault
            .write_atomic(
                "Папка/Заметка.md",
                "# Заметка в папке\n\nТекст про проект альфа и план. #работа\n",
            )
            .unwrap();
        let mut idx = Index::open_in_memory().unwrap();
        idx.reindex_vault(&vault).unwrap();
        (dir, vault, idx)
    }

    #[test]
    fn reindex_and_stats() {
        let (_d, _v, idx) = seeded();
        let st = idx.stats().unwrap();
        assert_eq!(st.notes, 4);
        assert!(st.links >= 4);
        assert!(st.tags >= 3);
    }

    #[test]
    fn fts_search_finds_words_with_prefix_and_snippets() {
        let (_d, _v, idx) = seeded();
        let hits = idx.search("дизайн").unwrap();
        assert!(hits.iter().any(|h| h.path == "Дизайн.md"));
        let hits = idx.search("дизайн*").unwrap();
        assert!(hits.iter().any(|h| h.path == "Дизайн.md"));
        assert!(hits.iter().any(|h| h.path == "Проект.md"));
        let hits = idx.search("проект*").unwrap();
        assert!(hits.iter().any(|h| h.path == "Папка/Заметка.md"));
    }

    #[test]
    fn boolean_and_filters() {
        let (_d, _v, idx) = seeded();
        assert_eq!(idx.search("дизайн AND описание").unwrap().len(), 1);
        let hits = idx.search("проект OR идея").unwrap();
        assert!(hits.len() >= 3);
        let hits = idx.search("path:Папка проект").unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].path, "Папка/Заметка.md");
        let hits = idx.search("tag:работа").unwrap();
        assert_eq!(hits.len(), 2);
        let hits = idx.search("title:\"Проект Альфа\"").unwrap();
        assert_eq!(hits.len(), 1);
        let hits = idx.search("дизайн NOT описание").unwrap();
        assert!(hits.iter().all(|h| h.path != "Дизайн.md"));
    }

    #[test]
    fn weird_queries_do_not_error() {
        let (_d, _v, idx) = seeded();
        for q in [
            "",
            "   ",
            "\"unterminated",
            "AND OR",
            "((((",
            "foo:bar",
            "NEAR(a b)",
            "***",
            "проект AND (идея OR",
        ] {
            let _ = idx.search(q).unwrap();
        }
    }

    #[test]
    fn note_update_and_remove() {
        let (_d, v, mut idx) = seeded();
        v.write_atomic("Идея.md", "# Идея\n\nТеперь только про космос.\n")
            .unwrap();
        idx.index_file(&v, "Идея.md").unwrap();
        assert!(idx
            .search("космос")
            .unwrap()
            .iter()
            .any(|h| h.path == "Идея.md"));
        assert!(!idx
            .search("новая идея")
            .unwrap()
            .iter()
            .any(|h| h.path == "Идея.md"));
        idx.remove_path("Идея.md").unwrap();
        assert!(idx.note_content("Идея.md").unwrap().is_none());
        assert!(!idx
            .search("космос")
            .unwrap()
            .iter()
            .any(|h| h.path == "Идея.md"));
    }

    #[test]
    fn backlinks_and_unlinked_mentions() {
        let (_d, _v, idx) = seeded();
        let b = idx.backlinks("Проект.md").unwrap();
        assert!(b.backlinks.iter().any(|l| l.path == "Идея.md"));
        assert!(
            b.unlinked.iter().any(|l| l.path == "Папка/Заметка.md"),
            "unlinked mention should be listed: {:?}",
            b.unlinked
        );
        let b2 = idx.backlinks("Идея.md").unwrap();
        assert!(b2.backlinks.iter().any(|l| l.path == "Проект.md"));
        let b3 = idx.backlinks("Дизайн.md").unwrap();
        assert!(b3.backlinks.iter().any(|l| l.path == "Проект.md"));
        assert!(b3.backlinks.iter().any(|l| l.path == "Идея.md"));
    }

    #[test]
    fn graph_contains_resolved_and_unresolved_nodes() {
        let (_d, _v, idx) = seeded();
        let g = idx.graph(None, 2).unwrap();
        let ids: Vec<&str> = g.nodes.iter().map(|n| n.id.as_str()).collect();
        assert!(ids.contains(&"Проект.md"));
        assert!(ids.contains(&"unresolved:несуществующая"));
        assert!(g
            .edges
            .iter()
            .any(|e| e.source == "Дизайн.md" && e.target == "unresolved:несуществующая"));
        let local = idx.graph(Some("Проект.md"), 1).unwrap();
        let local_ids: Vec<&str> = local.nodes.iter().map(|n| n.id.as_str()).collect();
        assert!(local_ids.contains(&"Проект.md"));
        assert!(local_ids.contains(&"Идея.md"));
        assert!(local_ids.contains(&"Дизайн.md"));
    }

    #[test]
    fn aliases_resolve_links() {
        let (_d, _v, idx) = seeded();
        let g = idx.graph(None, 2).unwrap();
        // link [[alpha]] is not in seeded notes, verify alias resolution directly via synthetic content
        let mut idx2 = Index::open_in_memory().unwrap();
        idx2.index_content("Target.md", "---\naliases: [alpha]\n---\nbody", 0, 4)
            .unwrap();
        idx2.index_content("Src.md", "[[alpha]]", 0, 9).unwrap();
        let g2 = idx2.graph(None, 2).unwrap();
        assert!(g2
            .edges
            .iter()
            .any(|e| e.source == "Src.md" && e.target == "Target.md"));
        let _ = g;
    }

    #[test]
    fn reindex_recovers_deleted_index() {
        let (dir, vault, _idx) = seeded();
        drop(_idx);
        let db_path = dir.path().join(".noty/index.db");
        let idx2 = Index::open(&db_path).unwrap_or_else(|_| Index::open_in_memory().unwrap());
        drop(idx2);
        let mut idx3 = Index::open(&db_path).unwrap();
        let st = idx3.reindex_vault(&vault).unwrap();
        assert_eq!(st.notes, 4);
        assert!(idx3.search("космос").unwrap().is_empty());
        assert!(idx3.search("дизайн").unwrap().len() >= 2);
    }
}
