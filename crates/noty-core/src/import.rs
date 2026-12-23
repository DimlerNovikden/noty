//! Importers: Obsidian vault folder and Notion export ZIP (Markdown / HTML / CSV).

use crate::databases::{create_row, default_views, save_db, DatabaseDef, PropertyDef, ViewDef};
use crate::error::{NotyError, Result};
use crate::index::Index;
use crate::vault::Vault;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::HashSet;
use std::fs::File;
use std::io::Read;
use std::path::Path;
use walkdir::WalkDir;

const MAX_ZIP_ENTRIES: usize = 5000;
const MAX_UNCOMPRESSED_BYTES: u64 = 200 * 1024 * 1024;
const MAX_CSV_ROWS: usize = 5000;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ImportReport {
    pub source: String,
    pub imported_notes: usize,
    pub imported_assets: usize,
    pub databases: usize,
    pub skipped: usize,
    pub warnings: Vec<String>,
}

fn unique_rel(vault: &Vault, base_rel: &str) -> String {
    if !vault
        .resolve_for_write(base_rel)
        .map(|(_, p)| p.exists())
        .unwrap_or(true)
    {
        return base_rel.to_string();
    }
    let path = Path::new(base_rel);
    let parent = path
        .parent()
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .unwrap_or_default();
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "file".into());
    let ext = path.extension().map(|e| e.to_string_lossy().to_string());
    for i in 2..10000 {
        let name = match &ext {
            Some(e) => format!("{stem}-{i}.{e}"),
            None => format!("{stem}-{i}"),
        };
        let rel = if parent.is_empty() {
            name
        } else {
            format!("{parent}/{name}")
        };
        if !vault
            .resolve_for_write(&rel)
            .map(|(_, p)| p.exists())
            .unwrap_or(true)
        {
            return rel;
        }
    }
    base_rel.to_string()
}

fn decode_entities(s: &str) -> String {
    s.replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

/// Minimal, dependency-free HTML→Markdown converter for Notion HTML exports.
/// Never emits raw HTML and never executes scripts; unknown tags are stripped.
pub fn convert_html_to_markdown(html: &str) -> String {
    let mut s = html.to_string();
    // remove script/style blocks entirely
    for tag in ["script", "style", "head"] {
        let re = regex::Regex::new(&format!(r"(?is)<{tag}[^>]*>.*?</{tag}>")).expect("regex");
        s = re.replace_all(&s, "").into_owned();
    }
    // code blocks
    let pre_re = regex::Regex::new(r"(?is)<pre[^>]*>(.*?)</pre>").expect("pre");
    s = pre_re
        .replace_all(&s, |c: &regex::Captures| {
            let inner = regex::Regex::new(r"(?is)<[^>]+>")
                .expect("tags")
                .replace_all(&c[1], "")
                .into_owned();
            format!("\n```\n{}\n```\n", decode_entities(&inner).trim())
        })
        .into_owned();
    // inline code
    let code_re = regex::Regex::new(r"(?is)<code[^>]*>(.*?)</code>").expect("code");
    s = code_re
        .replace_all(&s, |c: &regex::Captures| {
            let inner = regex::Regex::new(r"(?is)<[^>]+>")
                .expect("tags")
                .replace_all(&c[1], "")
                .into_owned();
            format!("`{}`", decode_entities(&inner).trim())
        })
        .into_owned();
    // links
    let a_re = regex::Regex::new(r#"(?is)<a[^>]*href="([^"]*)"[^>]*>(.*?)</a>"#).expect("a");
    s = a_re
        .replace_all(&s, |c: &regex::Captures| {
            let href = decode_entities(&c[1]);
            let text = regex::Regex::new(r"(?is)<[^>]+>")
                .expect("tags")
                .replace_all(&c[2], "")
                .into_owned();
            let href_l = href.to_lowercase();
            if href_l.starts_with("javascript:") || href_l.starts_with("data:") {
                decode_entities(text.trim())
            } else {
                format!("[{}]({})", decode_entities(text.trim()), href)
            }
        })
        .into_owned();
    // headings
    for level in (1..=6).rev() {
        let re = regex::Regex::new(&format!(r"(?is)<h{level}(?:\s[^>]*)?>(.*?)</h{level}\s*>"))
            .expect("h");
        let hashes = "#".repeat(level);
        s = re.replace_all(&s, format!("\n{hashes} $1\n")).into_owned();
    }
    // list items and paragraphs
    let li_re = regex::Regex::new(r"(?is)<li[^>]*>").expect("li");
    s = li_re.replace_all(&s, "\n- ").into_owned();
    for tag in [
        "p",
        "div",
        "section",
        "article",
        "tr",
        "ul",
        "ol",
        "table",
        "blockquote",
    ] {
        let re = regex::Regex::new(&format!(r"(?is)</?{tag}(?:\s[^>]*)?>")).expect("block tag");
        s = re.replace_all(&s, "\n").into_owned();
    }
    // bold / italic
    let b_re = regex::Regex::new(r"(?is)<(strong|b)(?:\s[^>]*)?>(.*?)</(strong|b)\s*>").expect("b");
    s = b_re.replace_all(&s, "**$2**").into_owned();
    let i_re = regex::Regex::new(r"(?is)<(em|i)(?:\s[^>]*)?>(.*?)</(em|i)\s*>").expect("i");
    s = i_re.replace_all(&s, "*$2*").into_owned();
    let br_re = regex::Regex::new(r"(?is)<br\s*/?>").expect("br");
    s = br_re.replace_all(&s, "\n").into_owned();
    // strip all remaining tags
    let tags_re = regex::Regex::new(r"(?is)<[^>]+>").expect("tags");
    s = tags_re.replace_all(&s, "").into_owned();
    s = decode_entities(&s);
    // normalize whitespace per line and collapse blank lines
    let lines: Vec<String> = s.lines().map(|l| l.trim_end().to_string()).collect();
    let joined = lines.join("\n");
    let many_nl = regex::Regex::new(r"\n{3,}").expect("nl");
    many_nl.replace_all(joined.trim(), "\n\n").into_owned() + "\n"
}

/// Copy an Obsidian vault (or any Markdown folder) into the current vault without modifying the source.
pub fn import_obsidian(vault: &Vault, index: &mut Index, src: &str) -> Result<ImportReport> {
    let src_path = Path::new(src);
    if !src_path.is_dir() {
        return Err(NotyError::InvalidInput(format!("папка не найдена: {src}")));
    }
    let src_canon = std::fs::canonicalize(src_path)?;
    if src_canon == std::fs::canonicalize(vault.root())? {
        return Err(NotyError::InvalidInput(
            "нельзя импортировать хранилище само в себя".into(),
        ));
    }
    let folder_name = src_canon
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "Imported".into());
    let dest_root = unique_rel(vault, &format!("Imported/{}", folder_name));
    let mut report = ImportReport {
        source: src.to_string(),
        ..Default::default()
    };

    let mut files: Vec<std::path::PathBuf> = Vec::new();
    for entry in WalkDir::new(&src_canon)
        .follow_links(false)
        .into_iter()
        .filter_entry(|e| {
            let name = e.file_name().to_string_lossy();
            if e.depth() == 0 {
                return true;
            }
            !(name == ".obsidian"
                || name == ".trash"
                || name == ".git"
                || name == ".noty"
                || name == "node_modules")
        })
        .flatten()
    {
        if entry.file_type().is_file() {
            files.push(entry.path().to_path_buf());
        }
    }
    files.sort();
    for file in files {
        let Ok(rel) = file.strip_prefix(&src_canon) else {
            continue;
        };
        let rel_s = rel.to_string_lossy().replace('\\', "/");
        let target_rel = format!("{dest_root}/{rel_s}");
        let ext = file
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .unwrap_or_default();
        let res: Result<()> = (|| {
            if ext == "md" || ext == "markdown" {
                let bytes = std::fs::read(&file)?;
                let content = String::from_utf8_lossy(&bytes);
                let clean = vault.write_atomic(&target_rel, &content)?;
                let _ = index.index_file(vault, &clean);
                report.imported_notes += 1;
            } else {
                let bytes = std::fs::read(&file)?;
                let (_, target) = vault.resolve_for_write(&target_rel)?;
                std::fs::write(target, bytes)?;
                report.imported_assets += 1;
            }
            Ok(())
        })();
        if let Err(e) = res {
            report.skipped += 1;
            report.warnings.push(format!("{rel_s}: {e}"));
        }
    }
    Ok(report)
}

fn csv_to_db(
    vault: &Vault,
    index: &mut Index,
    name: &str,
    bytes: &[u8],
    report: &mut ImportReport,
) -> Result<()> {
    let mut rdr = csv::ReaderBuilder::new().flexible(true).from_reader(bytes);
    let headers: Vec<String> = rdr
        .headers()?
        .iter()
        .map(|h| h.trim().to_string())
        .collect();
    if headers.is_empty() {
        report.skipped += 1;
        report.warnings.push(format!("{name}.csv: пустой файл"));
        return Ok(());
    }
    let mut props: Vec<PropertyDef> = Vec::new();
    let mut seen = HashSet::new();
    for (i, h) in headers.iter().enumerate() {
        let mut pname = if h.is_empty() {
            format!("Колонка {}", i + 1)
        } else {
            h.clone()
        };
        let mut n = 2;
        while !seen.insert(pname.to_lowercase()) {
            pname = format!("{h} {n}");
            n += 1;
        }
        props.push(PropertyDef {
            name: pname,
            kind: "text".into(),
            options: vec![],
            relation: None,
            rollup: None,
            formula: None,
        });
    }
    let base_name = format!("Notion {}", name);
    let id = format!("notion-{}", &uuid::Uuid::new_v4().simple().to_string()[..8]);
    let def = DatabaseDef {
        id: id.clone(),
        name: base_name,
        properties: props.clone(),
        views: default_views()
            .into_iter()
            .filter(|v| matches!(v.view_type.as_str(), "table" | "list" | "gallery"))
            .collect::<Vec<ViewDef>>(),
    };
    save_db(vault, &def)?;
    report.databases += 1;
    let mut count = 0usize;
    for rec in rdr.records() {
        let Ok(rec) = rec else { continue };
        if count >= MAX_CSV_ROWS {
            report.warnings.push(format!(
                "{name}.csv: импортированы первые {MAX_CSV_ROWS} строк"
            ));
            break;
        }
        let first = rec.get(0).unwrap_or("").trim().to_string();
        let title = if first.is_empty() {
            format!("Строка {}", count + 1)
        } else {
            first
        };
        let mut map = serde_json::Map::new();
        for (idx, p) in props.iter().enumerate().skip(1) {
            if let Some(v) = rec.get(idx) {
                if !v.trim().is_empty() {
                    map.insert(p.name.clone(), json!(v.trim()));
                }
            }
        }
        match create_row(vault, index, &id, &title, &map) {
            Ok(_) => {
                report.imported_notes += 1;
                count += 1;
            }
            Err(e) => {
                report.skipped += 1;
                report
                    .warnings
                    .push(format!("{name}.csv: строка {}: {e}", count + 2));
            }
        }
    }
    Ok(())
}

/// Import a Notion export ZIP. Handles Markdown, HTML (converted), CSV (as a database) and assets.
pub fn import_notion(vault: &Vault, index: &mut Index, zip_path: &str) -> Result<ImportReport> {
    let file = File::open(zip_path)?;
    let mut archive = zip::ZipArchive::new(file)?;
    let mut report = ImportReport {
        source: zip_path.to_string(),
        ..Default::default()
    };
    let dest_root = unique_rel(vault, "Notion Import");
    let mut total: u64 = 0;
    let mut count = 0usize;
    for i in 0..archive.len() {
        if count >= MAX_ZIP_ENTRIES {
            report.skipped += 1;
            report
                .warnings
                .push("слишком много файлов в архиве — импорт остановлен".into());
            break;
        }
        let mut entry = archive.by_index(i)?;
        if entry.is_dir() {
            continue;
        }
        count += 1;
        let Some(enclosed) = entry.enclosed_name().map(|p| p.to_path_buf()) else {
            report.skipped += 1;
            report
                .warnings
                .push("пропущен подозрительный путь в архиве".into());
            continue;
        };
        let rel_s = enclosed.to_string_lossy().replace('\\', "/");
        let lower = rel_s.to_lowercase();
        if lower.starts_with("__macosx/")
            || lower.ends_with(".ds_store")
            || rel_s.split('/').any(|c| c == "..")
            || rel_s.starts_with('/')
        {
            report.skipped += 1;
            continue;
        }
        if entry.size() > MAX_UNCOMPRESSED_BYTES || total + entry.size() > MAX_UNCOMPRESSED_BYTES {
            report.skipped += 1;
            report
                .warnings
                .push(format!("{rel_s}: превышен лимит размера"));
            continue;
        }
        let mut bytes = Vec::with_capacity(entry.size() as usize);
        entry.read_to_end(&mut bytes)?;
        total += bytes.len() as u64;
        let ext = Path::new(&rel_s)
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .unwrap_or_default();
        let target_rel = format!("{dest_root}/{rel_s}");
        let outcome: Result<()> = (|| {
            match ext.as_str() {
                "md" | "markdown" => {
                    let content = String::from_utf8_lossy(&bytes);
                    let clean = vault.write_atomic(&target_rel, &content)?;
                    let _ = index.index_file(vault, &clean);
                    report.imported_notes += 1;
                }
                "html" | "htm" => {
                    let content = String::from_utf8_lossy(&bytes);
                    let md = convert_html_to_markdown(&content);
                    let md_rel = format!(
                        "{}.md",
                        target_rel
                            .trim_end_matches(".html")
                            .trim_end_matches(".htm")
                    );
                    let clean = vault.write_atomic(&md_rel, &md)?;
                    let _ = index.index_file(vault, &clean);
                    report.imported_notes += 1;
                }
                "csv" => {
                    let stem = Path::new(&rel_s)
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("table")
                        .to_string();
                    csv_to_db(vault, index, &stem, &bytes, &mut report)?;
                }
                _ => {
                    let (_, target) = vault.resolve_for_write(&target_rel)?;
                    std::fs::write(target, &bytes)?;
                    report.imported_assets += 1;
                }
            }
            Ok(())
        })();
        if let Err(e) = outcome {
            report.skipped += 1;
            report.warnings.push(format!("{rel_s}: {e}"));
        }
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::tempdir;

    #[test]
    fn html_conversion_strips_scripts_and_keeps_structure() {
        let html = r#"<html><head><style>p{color:red}</style><script>alert(1)</script></head><body>
            <h1>Заголовок</h1><p>Текст <strong>жирный</strong> и <a href="https://example.test">ссылка</a>.</p>
            <ul><li>Пункт 1</li><li>Пункт 2</li></ul>
            <pre><code>let x = 1;</code></pre>
            <p><a href="javascript:alert(1)">опасная</a></p>
        </body></html>"#;
        let md = convert_html_to_markdown(html);
        assert!(md.contains("# Заголовок"));
        assert!(md.contains("**жирный**"));
        assert!(md.contains("[ссылка](https://example.test)"));
        assert!(md.contains("- Пункт 1"));
        assert!(md.contains("```"));
        assert!(md.contains("let x = 1;"));
        assert!(!md.contains("script"));
        assert!(!md.contains("javascript:"));
        assert!(!md.contains("<p>"));
    }

    #[test]
    fn import_obsidian_copies_notes_assets_and_skips_service_dirs() {
        let dir = tempdir().unwrap();
        let vault = Vault::open(dir.path().join("vault")).unwrap();
        let src = dir.path().join("src_vault");
        std::fs::create_dir_all(src.join(".obsidian")).unwrap();
        std::fs::create_dir_all(src.join("sub")).unwrap();
        std::fs::write(src.join("Note.md"), "# Note\n\nLink [[sub/Other]] #tag").unwrap();
        std::fs::write(src.join("sub/Other.md"), "# Other\n\nBody").unwrap();
        std::fs::write(src.join("pic.png"), [1u8, 2, 3]).unwrap();
        std::fs::write(src.join(".obsidian/app.json"), "{}").unwrap();
        let mut index = Index::open_in_memory().unwrap();
        let report = import_obsidian(&vault, &mut index, src.to_str().unwrap()).unwrap();
        assert_eq!(report.imported_notes, 2);
        assert_eq!(report.imported_assets, 1);
        assert_eq!(report.skipped, 0);
        assert!(vault.read_note("Imported/src_vault/Note.md").is_ok());
        assert!(vault
            .read_note("Imported/src_vault/.obsidian/app.json")
            .is_err());
        assert!(index
            .search("Link")
            .unwrap()
            .iter()
            .any(|h| h.path.contains("Note.md")));
        // importing the same folder again creates a suffixed destination
        let report2 = import_obsidian(&vault, &mut index, src.to_str().unwrap()).unwrap();
        assert_eq!(report2.imported_notes, 2);
        assert!(vault.read_note("Imported/src_vault-2/Note.md").is_ok());
    }

    #[test]
    fn import_notion_zip_handles_md_html_csv_assets_and_traversal() {
        let dir = tempdir().unwrap();
        let vault = Vault::open(dir.path().join("vault")).unwrap();
        let zip_path = dir.path().join("export.zip");
        {
            let file = File::create(&zip_path).unwrap();
            let mut zip = zip::ZipWriter::new(file);
            let opts = zip::write::SimpleFileOptions::default();
            zip.start_file("Page.md", opts).unwrap();
            zip.write_all("# Page\n\nHello from Notion [[Other]]".as_bytes())
                .unwrap();
            zip.start_file("Tasks.csv", opts).unwrap();
            zip.write_all("Name,Status\nTask 1,Todo\nTask 2,Done\n".as_bytes())
                .unwrap();
            zip.start_file("sub/HTML Page.html", opts).unwrap();
            zip.write_all("<h2>HTML</h2><p>Body <b>bold</b></p><script>evil()</script>".as_bytes())
                .unwrap();
            zip.start_file("assets/pic.png", opts).unwrap();
            zip.write_all(&[9u8, 8, 7, 6]).unwrap();
            zip.start_file("../evil.md", opts).unwrap();
            zip.write_all(b"evil").unwrap();
            zip.finish().unwrap();
        }
        let mut index = Index::open_in_memory().unwrap();
        let report = import_notion(&vault, &mut index, zip_path.to_str().unwrap()).unwrap();
        assert_eq!(report.databases, 1);
        assert!(report.imported_notes >= 4, "report = {report:?}");
        assert!(report.imported_assets >= 1);
        assert!(report.skipped >= 1);
        assert!(vault.read_note("Notion Import/Page.md").is_ok());
        assert!(vault
            .read_note("Notion Import/sub/HTML Page.md")
            .unwrap()
            .contains("## HTML"));
        assert!(!vault
            .read_note("Notion Import/sub/HTML Page.md")
            .unwrap()
            .contains("evil"));
        assert!(!dir.path().join("evil.md").exists());
        let dbs = crate::databases::list_databases(&vault).unwrap();
        assert_eq!(dbs.len(), 1);
        assert_eq!(dbs[0].name, "Notion Tasks");
        let view = crate::databases::load_db_view(&vault, &index, &dbs[0].id).unwrap();
        assert_eq!(view.rows.len(), 2);
        assert!(view
            .rows
            .iter()
            .any(|r| r.title == "Task 2" && r.cells["Status"] == json!("Done")));
    }

    #[test]
    fn import_rejects_missing_sources_and_self_import() {
        let dir = tempdir().unwrap();
        let vault = Vault::open(dir.path().join("vault")).unwrap();
        let mut index = Index::open_in_memory().unwrap();
        assert!(import_obsidian(
            &vault,
            &mut index,
            dir.path().join("nope").to_str().unwrap()
        )
        .is_err());
        let root = vault.root_string();
        assert!(import_obsidian(&vault, &mut index, &root).is_err());
        assert!(import_notion(
            &vault,
            &mut index,
            dir.path().join("nope.zip").to_str().unwrap()
        )
        .is_err());
    }
}
