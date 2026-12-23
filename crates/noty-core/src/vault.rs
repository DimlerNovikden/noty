//! Vault: a plain folder with Markdown files. All writes are atomic and path-checked.

use crate::error::{NotyError, Result};
use chrono::{Local, NaiveDate};
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use walkdir::WalkDir;

pub const NOTY_DIR: &str = ".noty";
pub const DB_DIR: &str = "databases";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TreeNode {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub children: Vec<TreeNode>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default = "default_daily_folder")]
    pub daily_folder: String,
    #[serde(default = "default_templates_folder")]
    pub templates_folder: String,
    #[serde(default = "default_daily_template")]
    pub daily_template: String,
    #[serde(default = "default_theme")]
    pub theme: String,
    #[serde(default = "default_ai_config")]
    pub ai: AiConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiConfig {
    #[serde(default = "default_provider")]
    pub provider: String,
    #[serde(default = "default_base_url")]
    pub base_url: String,
    #[serde(default = "default_model")]
    pub model: String,
}

pub fn default_ai_config() -> AiConfig {
    AiConfig {
        provider: default_provider(),
        base_url: default_base_url(),
        model: default_model(),
    }
}
fn default_provider() -> String {
    "openai".into()
}
fn default_base_url() -> String {
    "https://api.openai.com/v1".into()
}
fn default_model() -> String {
    "gpt-4o-mini".into()
}
fn default_daily_folder() -> String {
    "Daily".into()
}
fn default_templates_folder() -> String {
    "Templates".into()
}
fn default_daily_template() -> String {
    "Templates/Daily.md".into()
}
fn default_theme() -> String {
    "system".into()
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            daily_folder: default_daily_folder(),
            templates_folder: default_templates_folder(),
            daily_template: default_daily_template(),
            theme: default_theme(),
            ai: default_ai_config(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TemplateInfo {
    pub name: String,
    pub path: String,
}

#[derive(Debug, Clone)]
pub struct Vault {
    root: PathBuf,
    root_canonical: PathBuf,
}

pub fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Sanitize a user supplied relative path; returns forward-slash form.
pub fn clean_rel(rel: &str) -> Result<String> {
    if rel.contains('\0') {
        return Err(NotyError::Path("путь содержит NUL".into()));
    }
    let normalized = rel.replace('\\', "/");
    let trimmed = normalized.trim();
    if trimmed.is_empty() {
        return Err(NotyError::InvalidInput("пустой путь".into()));
    }
    let mut parts = Vec::new();
    for comp in trimmed.split('/') {
        if comp.is_empty() || comp == "." {
            continue;
        }
        if comp == ".." {
            return Err(NotyError::Path(format!("недопустимый сегмент '..': {rel}")));
        }
        if comp.contains(':') || comp.contains('\0') {
            return Err(NotyError::Path(format!("недопустимый путь: {rel}")));
        }
        parts.push(comp);
    }
    if parts.is_empty() {
        return Err(NotyError::InvalidInput("пустой путь".into()));
    }
    Ok(parts.join("/"))
}

fn sanitize_filename(title: &str) -> String {
    let cleaned: String = title
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '-',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect();
    let cleaned = cleaned.trim().trim_matches('.').trim().to_string();
    if cleaned.is_empty() {
        "Без названия".to_string()
    } else {
        cleaned.chars().take(120).collect()
    }
}

fn seed_templates() -> Vec<(&'static str, &'static str)> {
    vec![
        (
            "Note.md",
            "# {{title}}\n\nКратко: о чём заметка и зачем она нужна.\n\n## Ключевые мысли\n\n- \n\n## Следующие шаги\n\n- [ ] \n",
        ),
        (
            "Meeting.md",
            "# {{title}}\n\n**Дата:** {{date}} {{time}}\n**Участники:** \n\n## Повестка\n\n- \n\n## Решения\n\n- \n\n## Задачи\n\n- [ ] \n",
        ),
        (
            "Project.md",
            "# {{title}}\n\n## Цель\n\nОпишите проверяемый результат.\n\n## Этапы\n\n- [ ] \n\n## Риски и вопросы\n\n- \n",
        ),
        (
            "Daily.md",
            "# {{title}}\n\n**Дата:** {{date}}\n\n## Фокус дня\n\n- [ ] \n\n## Заметки\n\n## Итоги\n\n- Что получилось:\n- Что перенести:\n",
        ),
    ]
}

impl Vault {
    pub fn open(root: impl AsRef<Path>) -> Result<Self> {
        let root = root.as_ref().to_path_buf();
        if !root.exists() {
            fs::create_dir_all(&root)?;
        }
        let root_canonical = fs::canonicalize(&root)?;
        if !root_canonical.is_dir() {
            return Err(NotyError::InvalidInput("путь не является папкой".into()));
        }
        let vault = Self {
            root: root_canonical.clone(),
            root_canonical,
        };
        vault.ensure_noty_dirs()?;
        Ok(vault)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn root_string(&self) -> String {
        self.root.to_string_lossy().to_string()
    }

    pub fn noty_dir(&self) -> PathBuf {
        self.root.join(NOTY_DIR)
    }

    pub fn db_dir(&self) -> PathBuf {
        self.noty_dir().join(DB_DIR)
    }

    pub fn ensure_noty_dirs(&self) -> Result<()> {
        fs::create_dir_all(self.noty_dir().join(DB_DIR))?;
        fs::create_dir_all(self.noty_dir().join("plugins"))?;
        Ok(())
    }

    /// Resolve an existing file/dir inside the vault, guarding against traversal and symlink escape.
    pub fn resolve_existing(&self, rel: &str) -> Result<PathBuf> {
        let clean = clean_rel(rel)?;
        let joined = self.root.join(&clean);
        let canonical = fs::canonicalize(&joined)
            .map_err(|_| NotyError::NotFound(format!("файл не найден: {rel}")))?;
        if !canonical.starts_with(&self.root_canonical) {
            return Err(NotyError::Path(format!("путь вне хранилища: {rel}")));
        }
        Ok(canonical)
    }

    /// Resolve a target path for writing (parent is created; final file may not exist).
    pub fn resolve_for_write(&self, rel: &str) -> Result<(String, PathBuf)> {
        let clean = clean_rel(rel)?;
        let target = self.root.join(&clean);
        let parent = target
            .parent()
            .ok_or_else(|| NotyError::Path(format!("нет родительской папки: {rel}")))?;
        fs::create_dir_all(parent)?;
        let parent_canon = fs::canonicalize(parent)?;
        if !parent_canon.starts_with(&self.root_canonical) {
            return Err(NotyError::Path(format!("путь вне хранилища: {rel}")));
        }
        let file_name = target
            .file_name()
            .ok_or_else(|| NotyError::Path(format!("некорректное имя файла: {rel}")))?;
        Ok((clean, parent_canon.join(file_name)))
    }

    pub fn read_note(&self, rel: &str) -> Result<String> {
        let path = self.resolve_existing(rel)?;
        let bytes = fs::read(&path)?;
        Ok(String::from_utf8_lossy(&bytes).to_string())
    }

    pub fn write_atomic(&self, rel: &str, content: &str) -> Result<String> {
        let (clean, target) = self.resolve_for_write(rel)?;
        let parent = target.parent().expect("target has parent");
        let name = target
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("note.md");
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let tmp = parent.join(format!(".{name}.tmp-{}-{nanos}", std::process::id()));
        let write_result = (|| -> Result<()> {
            let mut f = File::create(&tmp)?;
            f.write_all(content.as_bytes())?;
            f.sync_all()?;
            drop(f);
            fs::rename(&tmp, &target)?;
            Ok(())
        })();
        if let Err(e) = write_result {
            let _ = fs::remove_file(&tmp);
            return Err(e);
        }
        Ok(clean)
    }

    pub fn create_note(&self, rel: &str, content: &str) -> Result<String> {
        let (clean, target) = self.resolve_for_write(rel)?;
        if target.exists() {
            return Err(NotyError::InvalidInput(format!(
                "файл уже существует: {clean}"
            )));
        }
        self.write_atomic(&clean, content)?;
        Ok(clean)
    }

    pub fn delete_note(&self, rel: &str) -> Result<()> {
        let path = self.resolve_existing(rel)?;
        if path.is_dir() {
            return Err(NotyError::InvalidInput("удалять папки нельзя".into()));
        }
        fs::remove_file(path)?;
        Ok(())
    }

    pub fn delete_path(&self, rel: &str) -> Result<()> {
        let path = self.resolve_existing(rel)?;
        if path.is_dir() {
            fs::remove_dir_all(path)?;
        } else {
            fs::remove_file(path)?;
        }
        Ok(())
    }

    pub fn rename_note(&self, from: &str, to: &str) -> Result<String> {
        let src = self.resolve_existing(from)?;
        let (clean_to, dst) = self.resolve_for_write(to)?;
        if dst.exists() {
            return Err(NotyError::InvalidInput(format!(
                "файл уже существует: {clean_to}"
            )));
        }
        fs::rename(src, dst)?;
        Ok(clean_to)
    }

    /// Recursively list .md files (relative, forward slashes), skipping hidden and service dirs.
    pub fn md_files(&self) -> Result<Vec<String>> {
        let mut files = Vec::new();
        for entry in WalkDir::new(&self.root)
            .follow_links(false)
            .into_iter()
            .filter_entry(|e| {
                let name = e.file_name().to_string_lossy();
                if e.depth() == 0 {
                    return true;
                }
                !(name.starts_with('.') || name == "node_modules" || name == "__pycache__")
            })
            .flatten()
        {
            if entry.file_type().is_file() {
                let p = entry.path();
                if p.extension()
                    .and_then(|s| s.to_str())
                    .map(|e| e.eq_ignore_ascii_case("md"))
                    == Some(true)
                {
                    if let Ok(rel) = p.strip_prefix(&self.root) {
                        files.push(rel.to_string_lossy().replace('\\', "/"));
                    }
                }
            }
        }
        files.sort();
        Ok(files)
    }

    pub fn tree(&self) -> Result<Vec<TreeNode>> {
        fn walk(dir: &Path, root: &Path) -> Vec<TreeNode> {
            let mut dirs = Vec::new();
            let mut files = Vec::new();
            let Ok(rd) = fs::read_dir(dir) else {
                return Vec::new();
            };
            for entry in rd.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if name.starts_with('.') || name == "node_modules" {
                    continue;
                }
                let path = entry.path();
                let Ok(rel) = path.strip_prefix(root) else {
                    continue;
                };
                let rel_s = rel.to_string_lossy().replace('\\', "/");
                if path.is_dir() {
                    dirs.push(TreeNode {
                        name: name.clone(),
                        path: rel_s,
                        is_dir: true,
                        children: walk(&path, root),
                    });
                } else if name.to_ascii_lowercase().ends_with(".md") {
                    files.push(TreeNode {
                        name,
                        path: rel_s,
                        is_dir: false,
                        children: Vec::new(),
                    });
                }
            }
            dirs.sort_by_key(|a| a.name.to_lowercase());
            files.sort_by_key(|a| a.name.to_lowercase());
            dirs.extend(files);
            dirs
        }
        Ok(walk(&self.root, &self.root))
    }

    pub fn settings(&self) -> Settings {
        let p = self.noty_dir().join("settings.json");
        fs::read_to_string(p)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save_settings(&self, settings: &Settings) -> Result<()> {
        self.ensure_noty_dirs()?;
        let data = serde_json::to_string_pretty(settings)?;
        self.write_atomic(&format!("{NOTY_DIR}/settings.json"), &data)?;
        Ok(())
    }

    /// Create default templates/ai settings on first open. Never overwrites existing files.
    pub fn seed_defaults(&self) -> Result<()> {
        let settings = self.settings();
        let tdir = self.root.join(&settings.templates_folder);
        if !tdir.exists() {
            fs::create_dir_all(&tdir)?;
            for (name, body) in seed_templates() {
                self.write_atomic(&format!("{}/{}", settings.templates_folder, name), body)?;
            }
        }
        Ok(())
    }

    pub fn list_templates(&self) -> Result<Vec<TemplateInfo>> {
        let settings = self.settings();
        let tdir = self.root.join(&settings.templates_folder);
        let mut out = Vec::new();
        if let Ok(rd) = fs::read_dir(&tdir) {
            for entry in rd.flatten() {
                let path = entry.path();
                if path
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.eq_ignore_ascii_case("md"))
                    == Some(true)
                {
                    if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                        let rel = format!(
                            "{}/{}",
                            settings.templates_folder,
                            entry.file_name().to_string_lossy()
                        );
                        out.push(TemplateInfo {
                            name: stem.to_string(),
                            path: rel,
                        });
                    }
                }
            }
        }
        out.sort_by_key(|a| a.name.to_lowercase());
        Ok(out)
    }

    pub fn render_template(template: &str, title: &str, date: &str, time: &str) -> String {
        template
            .replace("{{title}}", title)
            .replace("{{date}}", date)
            .replace("{{time}}", time)
            .replace("{{cursor}}", "")
    }

    /// Get or create today's daily note (or the given date in YYYY-MM-DD).
    pub fn daily_note(&self, date: Option<&str>) -> Result<(String, String, bool)> {
        let now = Local::now();
        let date = match date {
            Some(d) if NaiveDate::parse_from_str(d, "%Y-%m-%d").is_ok() => d.to_string(),
            _ => now.format("%Y-%m-%d").to_string(),
        };
        let time = now.format("%H:%M").to_string();
        let settings = self.settings();
        let rel = format!("{}/{}.md", settings.daily_folder.trim_matches('/'), date);
        if let Ok(existing) = self.read_note(&rel) {
            return Ok((rel, existing, false));
        }
        let template = self
            .read_note(&settings.daily_template)
            .unwrap_or_else(|_| {
                "# {{title}}\n\n**Дата:** {{date}}\n\n## Фокус дня\n\n- [ ] \n\n## Заметки\n"
                    .to_string()
            });
        let content = Self::render_template(&template, &date, &date, &time);
        let clean = self.write_atomic(&rel, &content)?;
        Ok((clean, content, true))
    }

    /// Create a note from a template (template is a vault-relative .md path or a template name).
    pub fn create_from_template(&self, template: &str, title: &str) -> Result<(String, String)> {
        let settings = self.settings();
        let template_rel = if template.ends_with(".md") || template.contains('/') {
            template.to_string()
        } else {
            format!("{}/{}.md", settings.templates_folder, template)
        };
        let tpl = self
            .read_note(&template_rel)
            .unwrap_or_else(|_| "# {{title}}\n\n".to_string());
        let now = Local::now();
        let date = now.format("%Y-%m-%d").to_string();
        let time = now.format("%H:%M").to_string();
        let title = if title.trim().is_empty() {
            "Новая заметка".to_string()
        } else {
            title.trim().to_string()
        };
        let content = Self::render_template(&tpl, &title, &date, &time);
        let base = sanitize_filename(&title);
        let mut rel = format!("{base}.md");
        let mut i = 2;
        while self.resolve_for_write(&rel)?.1.exists() {
            rel = format!("{base}-{i}.md");
            i += 1;
            if i > 999 {
                return Err(NotyError::InvalidInput(
                    "не удалось подобрать имя файла".into(),
                ));
            }
        }
        let clean = self.write_atomic(&rel, &content)?;
        Ok((clean, content))
    }

    /// Create a new empty note with a unique name in the vault root.
    pub fn create_note_titled(&self, title: &str) -> Result<(String, String)> {
        let title = if title.trim().is_empty() {
            "Новая заметка".to_string()
        } else {
            title.trim().to_string()
        };
        let base = sanitize_filename(&title);
        let content = format!("# {title}\n\n");
        let mut rel = format!("{base}.md");
        let mut i = 2;
        while self.resolve_for_write(&rel)?.1.exists() {
            rel = format!("{base}-{i}.md");
            i += 1;
            if i > 999 {
                return Err(NotyError::InvalidInput(
                    "не удалось подобрать имя файла".into(),
                ));
            }
        }
        let clean = self.write_atomic(&rel, &content)?;
        Ok((clean, content))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn clean_rel_rejects_traversal_and_absolute() {
        assert!(clean_rel("../secret.md").is_err());
        assert!(clean_rel("a/../../b.md").is_err());
        assert!(
            clean_rel("/etc/passwd").is_err() || clean_rel("/etc/passwd").unwrap() == "etc/passwd"
        );
        assert!(clean_rel("C:/Windows/win.ini").is_err());
        assert!(clean_rel("a\\b.md").is_ok());
        assert_eq!(clean_rel("dir/note.md").unwrap(), "dir/note.md");
        assert!(clean_rel("   ").is_err());
    }

    #[test]
    fn open_creates_service_dirs_and_reads_writes() {
        let dir = tempdir().unwrap();
        let v = Vault::open(dir.path()).unwrap();
        assert!(dir.path().join(".noty/databases").is_dir());
        let p = v
            .write_atomic("notes/hello.md", "# Hello\n\nWorld")
            .unwrap();
        assert_eq!(p, "notes/hello.md");
        assert_eq!(v.read_note("notes/hello.md").unwrap(), "# Hello\n\nWorld");
        assert!(v.create_note("notes/hello.md", "x").is_err());
        let tree = v.tree().unwrap();
        assert!(tree.iter().any(|n| n.name == "notes" && n.is_dir));
        let files = v.md_files().unwrap();
        assert_eq!(files, vec!["notes/hello.md"]);
    }

    #[test]
    fn symlink_escape_is_rejected() {
        let dir = tempdir().unwrap();
        let outside = tempdir().unwrap();
        let v = Vault::open(dir.path()).unwrap();
        // junction/symlink creation may require privileges on Windows; skip silently if unavailable
        #[cfg(windows)]
        let linked =
            std::os::windows::fs::symlink_dir(outside.path(), dir.path().join("link")).is_ok();
        #[cfg(not(windows))]
        let linked = std::os::unix::fs::symlink(outside.path(), dir.path().join("link")).is_ok();
        if linked {
            assert!(v.read_note("link/secret.md").is_err());
            assert!(v.write_atomic("link/evil.md", "x").is_err());
        }
    }

    #[test]
    fn delete_and_rename() {
        let dir = tempdir().unwrap();
        let v = Vault::open(dir.path()).unwrap();
        v.write_atomic("a.md", "A").unwrap();
        assert_eq!(v.rename_note("a.md", "b.md").unwrap(), "b.md");
        assert!(v.read_note("a.md").is_err());
        assert_eq!(v.read_note("b.md").unwrap(), "A");
        v.delete_note("b.md").unwrap();
        assert!(v.read_note("b.md").is_err());
    }

    #[test]
    fn seed_templates_and_create_from_template() {
        let dir = tempdir().unwrap();
        let v = Vault::open(dir.path()).unwrap();
        v.seed_defaults().unwrap();
        let tpls = v.list_templates().unwrap();
        assert!(tpls.iter().any(|t| t.name == "Meeting"));
        let (path, content) = v.create_from_template("Meeting", "Синк команды").unwrap();
        assert_eq!(path, "Синк команды.md");
        assert!(content.contains("# Синк команды"));
        assert!(content.contains("**Дата:**"));
        // duplicate title gets suffix
        let (path2, _) = v.create_from_template("Meeting", "Синк команды").unwrap();
        assert_eq!(path2, "Синк команды-2.md");
    }

    #[test]
    fn daily_note_creates_and_reuses() {
        let dir = tempdir().unwrap();
        let v = Vault::open(dir.path()).unwrap();
        v.seed_defaults().unwrap();
        let (path, content, created) = v.daily_note(Some("2026-12-23")).unwrap();
        assert_eq!(path, "Daily/2026-12-23.md");
        assert!(created);
        assert!(content.contains("2026-12-23"));
        let (_, _, created2) = v.daily_note(Some("2026-12-23")).unwrap();
        assert!(!created2);
        // invalid date falls back to today without error
        let (p3, _, _) = v.daily_note(Some("not-a-date")).unwrap();
        assert!(p3.starts_with("Daily/") && p3.ends_with(".md"));
    }
}
