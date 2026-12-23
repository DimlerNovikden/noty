//! Markdown / YAML frontmatter parsing shared by the vault index.
//! Clean-room: original implementation, no code from Obsidian or Notion.

use crate::error::{NotyError, Result};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use std::sync::OnceLock;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LinkRef {
    pub target: String,
    pub alias: Option<String>,
    pub anchor: Option<String>,
    /// wikilink | embed | markdown
    pub kind: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ParsedNote {
    pub title: String,
    pub frontmatter: Option<Json>,
    pub links: Vec<LinkRef>,
    pub tags: Vec<String>,
    pub headings: Vec<String>,
    pub search_text: String,
}

fn wikilink_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(!?)\[\[([^\[\]\n]+)\]\]").expect("wikilink regex"))
}

fn mdlink_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r#"(!?)\[([^\]\n]*)\]\(([^)\s]+)(?:\s+"[^"]*")?\)"#).expect("mdlink regex")
    })
}

fn tag_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?:^|[\s(\[{>])#([\p{L}\p{N}_][\p{L}\p{N}_/\-]*)").expect("tag regex")
    })
}

fn heading_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^(#{1,6})\s+(.+?)\s*#*\s*$").expect("heading regex"))
}

/// Split content into optional YAML frontmatter block and body.
/// Frontmatter must start at the very beginning of the file with `---` on its own line.
pub fn split_frontmatter(content: &str) -> (Option<&str>, &str) {
    let content = content.strip_prefix('\u{feff}').unwrap_or(content);
    let mut lines = content.split_inclusive('\n');
    let Some(first) = lines.next() else {
        return (None, content);
    };
    if first.trim_end_matches(['\r', '\n']).trim() != "---" {
        return (None, content);
    }
    let mut offset = first.len();
    for line in lines {
        let trimmed = line.trim_end_matches(['\r', '\n']).trim();
        if trimmed == "---" || trimmed == "..." {
            let yaml = &content[first.len()..offset];
            let body = &content[offset + line.len()..];
            return (Some(yaml), body);
        }
        offset += line.len();
    }
    (None, content)
}

/// Replace fenced code blocks and inline code with spaces, keeping line structure.
pub fn strip_code(body: &str) -> String {
    let mut out = String::with_capacity(body.len());
    let mut in_fence = false;
    let mut fence_marker = String::new();
    for line in body.split_inclusive('\n') {
        let trimmed = line.trim_start();
        if !in_fence {
            if let Some(rest) = trimmed
                .strip_prefix("```")
                .or_else(|| trimmed.strip_prefix("~~~"))
            {
                in_fence = true;
                fence_marker = rest.chars().take(8).collect::<String>().trim().to_string();
                out.push('\n');
                continue;
            }
        } else {
            let marker_ok = if let Some(rest) = trimmed.strip_prefix("```") {
                fence_marker.is_empty() || rest.trim().is_empty()
            } else if let Some(rest) = trimmed.strip_prefix("~~~") {
                fence_marker.is_empty() || rest.trim().is_empty()
            } else {
                false
            };
            if marker_ok {
                in_fence = false;
                fence_marker.clear();
            }
            out.push('\n');
            continue;
        }
        out.push_str(line);
    }
    // strip inline code spans
    let body_owned = out;
    let body = body_owned.as_str();
    let mut result = String::with_capacity(body.len());
    let bytes = body.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'`' {
            let mut ticks = 0;
            while i + ticks < bytes.len() && bytes[i + ticks] == b'`' {
                ticks += 1;
            }
            let needle = "`".repeat(ticks);
            if let Some(rel) = body[i + ticks..].find(&needle) {
                let end = i + ticks + rel + ticks;
                for ch in body[i..end].chars() {
                    result.push(if ch == '\n' { '\n' } else { ' ' });
                }
                i = end;
                continue;
            }
        }
        let ch = body[i..].chars().next().unwrap();
        result.push(ch);
        i += ch.len_utf8();
    }
    result
}

fn url_decode_light(s: &str) -> String {
    s.replace("%20", " ")
        .replace("%23", "#")
        .replace("%5B", "[")
        .replace("%5D", "]")
}

pub fn extract_links(body: &str) -> Vec<LinkRef> {
    let cleaned = strip_code(body);
    let mut links = Vec::new();
    for cap in wikilink_re().captures_iter(&cleaned) {
        let embed = !cap[1].is_empty();
        let inner = &cap[2];
        let (left, alias) = match inner.split_once('|') {
            Some((l, a)) => (l, Some(a.trim().to_string()).filter(|s| !s.is_empty())),
            None => (inner, None),
        };
        let (target, anchor) = match left.split_once('#') {
            Some((t, a)) => (
                t.trim(),
                Some(a.trim().to_string()).filter(|s| !s.is_empty()),
            ),
            None => (left.trim(), None),
        };
        if target.is_empty() {
            continue;
        }
        links.push(LinkRef {
            target: target.to_string(),
            alias,
            anchor,
            kind: if embed {
                "embed".into()
            } else {
                "wikilink".into()
            },
        });
    }
    for cap in mdlink_re().captures_iter(&cleaned) {
        let target = &cap[3];
        let lower = target.to_ascii_lowercase();
        if lower.starts_with("http://")
            || lower.starts_with("https://")
            || lower.starts_with("mailto:")
            || lower.starts_with("obsidian:")
            || lower.starts_with('#')
        {
            continue;
        }
        let clean = url_decode_light(target.split('#').next().unwrap_or(target));
        if !(clean.to_ascii_lowercase().ends_with(".md")
            || clean.starts_with("./")
            || clean.starts_with("../"))
        {
            continue;
        }
        let embed = !cap[1].is_empty();
        links.push(LinkRef {
            target: clean,
            alias: None,
            anchor: target.split_once('#').map(|(_, a)| a.to_string()),
            kind: if embed {
                "embed".into()
            } else {
                "markdown".into()
            },
        });
    }
    links
}

pub fn extract_tags(body: &str) -> Vec<String> {
    let cleaned = strip_code(body);
    let mut tags: Vec<String> = tag_re()
        .captures_iter(&cleaned)
        .map(|c| c[1].to_lowercase())
        .filter(|t| t.chars().any(|c| c.is_alphabetic()))
        .collect();
    tags.sort();
    tags.dedup();
    tags
}

pub fn extract_headings(body: &str) -> Vec<String> {
    let cleaned = strip_code(body);
    cleaned
        .lines()
        .filter_map(|line| heading_re().captures(line.trim()))
        .map(|c| c[2].trim().to_string())
        .filter(|h| !h.is_empty())
        .collect()
}

fn yaml_to_json(v: serde_yaml::Value) -> Option<Json> {
    serde_json::to_value(v).ok()
}

/// Turn markdown body into plain-ish text for FTS indexing.
pub fn make_search_text(body: &str) -> String {
    let cleaned = strip_code(body);
    let mut text = wikilink_re()
        .replace_all(&cleaned, |c: &regex::Captures| {
            let inner = &c[2];
            match inner.split_once('|') {
                Some((_, a)) => a.trim().to_string(),
                None => inner.split('#').next().unwrap_or(inner).trim().to_string(),
            }
        })
        .into_owned();
    text = mdlink_re()
        .replace_all(&text, |c: &regex::Captures| {
            let label = c[2].trim();
            if label.is_empty() {
                c[3].to_string()
            } else {
                label.to_string()
            }
        })
        .into_owned();
    // strip html tags
    let html = Regex::new(r"<[^>]+>").expect("html regex");
    text = html.replace_all(&text, " ").into_owned();
    // strip leading heading/list markers per line
    text = text
        .lines()
        .map(|l| {
            l.trim_start()
                .trim_start_matches(['#', '>', '-', '*', '+', '|'])
                .trim()
        })
        .collect::<Vec<_>>()
        .join("\n");
    text
}

pub fn parse_note(file_name: &str, content: &str) -> ParsedNote {
    let (yaml, body) = split_frontmatter(content);
    let frontmatter = yaml
        .and_then(|y| serde_yaml::from_str::<serde_yaml::Value>(y).ok())
        .and_then(yaml_to_json);
    let stem = file_name
        .rsplit('/')
        .next()
        .unwrap_or(file_name)
        .trim_end_matches(".md");
    let headings = extract_headings(body);
    let title = frontmatter
        .as_ref()
        .and_then(|f| f.get("title"))
        .and_then(|t| t.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| headings.first().cloned())
        .unwrap_or_else(|| stem.to_string());
    ParsedNote {
        title,
        frontmatter,
        links: extract_links(body),
        tags: extract_tags(body),
        headings,
        search_text: make_search_text(body),
    }
}

/// Apply updates to YAML frontmatter, preserving body. `None` removes the key.
pub fn set_frontmatter_fields(content: &str, updates: &[(String, Option<Json>)]) -> Result<String> {
    let (yaml, body) = split_frontmatter(content);
    let mut mapping: serde_yaml::Mapping = match yaml {
        Some(y) if !y.trim().is_empty() => match serde_yaml::from_str::<serde_yaml::Value>(y) {
            Ok(serde_yaml::Value::Mapping(m)) => m,
            Ok(_) => serde_yaml::Mapping::new(),
            Err(e) => return Err(NotyError::Yaml(e)),
        },
        _ => serde_yaml::Mapping::new(),
    };
    for (key, value) in updates {
        let ykey = serde_yaml::Value::String(key.clone());
        match value {
            Some(v) => {
                let yval = serde_yaml::to_value(v)?;
                mapping.insert(ykey, yval);
            }
            None => {
                mapping.remove(&ykey);
            }
        }
    }
    if mapping.is_empty() {
        return Ok(body.to_string());
    }
    let mut yaml_out = serde_yaml::to_string(&serde_yaml::Value::Mapping(mapping))?;
    if !yaml_out.ends_with('\n') {
        yaml_out.push('\n');
    }
    Ok(format!("---\n{yaml_out}---\n{body}"))
}

/// Remove all frontmatter, returning body only.
pub fn body_only(content: &str) -> &str {
    split_frontmatter(content).1
}

pub fn frontmatter_json(content: &str) -> Option<Json> {
    split_frontmatter(content)
        .0
        .and_then(|y| serde_yaml::from_str::<serde_yaml::Value>(y).ok())
        .and_then(yaml_to_json)
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use serde_json::json;

    #[test]
    fn parses_frontmatter_and_body() {
        let src = "---\ntitle: Моя заметка\ntags: [a, b]\ncount: 3\n---\n# Заголовок\n\nТекст [[Цель|алиас]] и #тег\n";
        let note = parse_note("file.md", src);
        assert_eq!(note.title, "Моя заметка");
        let fm = note.frontmatter.unwrap();
        assert_eq!(fm["count"], json!(3));
        assert_eq!(note.links.len(), 1);
        assert_eq!(note.links[0].target, "Цель");
        assert_eq!(note.links[0].alias.as_deref(), Some("алиас"));
        assert_eq!(note.tags, vec!["тег"]);
        assert!(note.headings.contains(&"Заголовок".to_string()));
    }

    #[test]
    fn title_falls_back_to_heading_then_filename() {
        let n1 = parse_note("dir/My Note.md", "# Heading One\nbody");
        assert_eq!(n1.title, "Heading One");
        let n2 = parse_note("dir/My Note.md", "body only");
        assert_eq!(n2.title, "My Note");
    }

    #[test]
    fn parses_wikilink_variants() {
        let links = extract_links(
            "[[A]] [[B|alias]] [[C#Head]] [[D#^block|x]] ![[img.png]] [[#only-anchor]]",
        );
        assert_eq!(links.len(), 5);
        assert_eq!(links[0].target, "A");
        assert_eq!(links[1].alias.as_deref(), Some("alias"));
        assert_eq!(links[2].anchor.as_deref(), Some("Head"));
        assert_eq!(links[3].target, "D");
        assert_eq!(links[3].anchor.as_deref(), Some("^block"));
        assert_eq!(links[3].alias.as_deref(), Some("x"));
        assert_eq!(links[4].kind, "embed");
    }

    #[test]
    fn ignores_links_and_tags_inside_code() {
        let body = "```rust\n// [[Hidden]] #hiddentag\n```\n\n`[[Inline]] #inline`\n\nVisible [[Shown]] #visible";
        let links = extract_links(body);
        assert_eq!(links.len(), 1);
        assert_eq!(links[0].target, "Shown");
        let tags = extract_tags(body);
        assert_eq!(tags, vec!["visible"]);
    }

    #[test]
    fn parses_markdown_links_but_skips_external() {
        let links = extract_links(
            "[a](Other%20Note.md) [b](https://x.test/a.md) [c](note.md#part) ![d](img.png)",
        );
        assert_eq!(links.len(), 2);
        assert_eq!(links[0].target, "Other Note.md");
        assert_eq!(links[1].target, "note.md");
        assert_eq!(links[1].anchor.as_deref(), Some("part"));
    }

    #[test]
    fn heading_tags_not_treated_as_tags() {
        let tags = extract_tags("# Heading\n\n## Sub\n\nText #real and #nested/tag and word#notag");
        assert_eq!(tags, vec!["nested/tag", "real"]);
    }

    #[test]
    fn frontmatter_roundtrip_update_and_remove() {
        let src = "---\ntitle: T\nnoty_db: tasks\nstatus: Todo\n---\n# Body\n\nText\n";
        let out = set_frontmatter_fields(
            src,
            &[
                ("status".into(), Some(json!("Done"))),
                ("priority".into(), Some(json!("High"))),
                ("noty_db".into(), None),
            ],
        )
        .unwrap();
        let fm = frontmatter_json(&out).unwrap();
        assert_eq!(fm["status"], json!("Done"));
        assert_eq!(fm["priority"], json!("High"));
        assert!(fm.get("noty_db").is_none());
        assert!(body_only(&out).contains("# Body"));
        // removing all keys strips frontmatter
        let cleared =
            set_frontmatter_fields("---\na: 1\n---\nbody", &[("a".into(), None)]).unwrap();
        assert_eq!(cleared, "body");
    }

    #[test]
    fn malformed_frontmatter_does_not_crash() {
        let n = parse_note("x.md", "---\nthis: [is: bad\n---\nBody");
        assert!(n.frontmatter.is_none());
        assert!(n.search_text.contains("Body"));
    }

    #[test]
    fn handles_crlf_and_bom() {
        let src = "\u{feff}---\r\ntitle: Win\r\n---\r\nBody [[X]]\r\n";
        let n = parse_note("win.md", src);
        assert_eq!(n.title, "Win");
        assert_eq!(n.links.len(), 1);
    }

    proptest! {
        #[test]
        fn parse_never_panics(s in ".*") {
            let _ = parse_note("f.md", &s);
        }

        #[test]
        fn frontmatter_field_roundtrip(key in "[a-z][a-z0-9_]{0,12}", val in "[a-zA-Z0-9 ]{0,20}", body in "[a-zA-Z0-9 \n]{0,40}") {
            let out = set_frontmatter_fields(&body, &[(key.clone(), Some(json!(val)))]).unwrap();
            let fm = frontmatter_json(&out).unwrap();
            prop_assert_eq!(fm.get(&key).and_then(|v| v.as_str()), Some(val.as_str()));
            prop_assert!(body_only(&out).ends_with(&body));
        }

        #[test]
        fn wikilink_target_roundtrip(target in "[A-Za-zА-Яа-я0-9_-]{1,20}", alias in "[A-Za-zА-Яа-я0-9_-]{1,20}") {
            let text = format!("[[{target}|{alias}]]");
            let links = extract_links(&text);
            prop_assert_eq!(links.len(), 1);
            prop_assert_eq!(&links[0].target, &target);
            prop_assert_eq!(links[0].alias.as_deref(), Some(alias.as_str()));
        }
    }
}
