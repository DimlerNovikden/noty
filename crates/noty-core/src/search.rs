//! Parsing of the NotY search query language into a safe FTS5 expression + SQL filters.

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ParsedQuery {
    /// Full FTS5 expression (may use AND/OR/NOT/parentheses).
    pub fts: Option<String>,
    /// Conservative fallback: all terms joined by AND.
    pub plain: Option<String>,
    pub path: Vec<String>,
    pub tag: Vec<String>,
    pub title: Vec<String>,
}

fn escape_fts(s: &str) -> String {
    s.replace('"', "\"\"")
}

fn tokenize(raw: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut cur = String::new();
    let mut in_quote = false;
    for ch in raw.chars() {
        if ch == '"' {
            in_quote = !in_quote;
            cur.push(ch);
        } else if !in_quote && ch.is_whitespace() {
            if !cur.is_empty() {
                tokens.push(std::mem::take(&mut cur));
            }
        } else if !in_quote && (ch == '(' || ch == ')') {
            if !cur.is_empty() {
                tokens.push(std::mem::take(&mut cur));
            }
            tokens.push(ch.to_string());
        } else {
            cur.push(ch);
        }
    }
    if !cur.is_empty() {
        tokens.push(cur);
    }
    tokens
}

fn strip_quotes(s: &str) -> String {
    let t = s.trim();
    if t.len() >= 2 && t.starts_with('"') && t.ends_with('"') {
        t[1..t.len() - 1].to_string()
    } else {
        t.to_string()
    }
}

pub fn parse_query(raw: &str) -> ParsedQuery {
    let mut q = ParsedQuery::default();
    let mut fts_parts: Vec<String> = Vec::new();
    let mut plain_terms: Vec<String> = Vec::new();

    for tok in tokenize(raw) {
        // filters: path:, tag:, title:
        if let Some((prefix, value)) = tok.split_once(':') {
            let p = prefix.to_ascii_lowercase();
            if matches!(p.as_str(), "path" | "tag" | "title") {
                let v = strip_quotes(value);
                if !v.is_empty() {
                    match p.as_str() {
                        "path" => q.path.push(v.clone()),
                        "tag" => q.tag.push(v.to_lowercase()),
                        _ => q.title.push(v.clone()),
                    }
                }
                continue;
            }
        }
        let upper = tok.to_ascii_uppercase();
        if upper == "AND" || upper == "OR" || upper == "NOT" {
            if !fts_parts.is_empty() {
                fts_parts.push(upper);
            }
            continue;
        }
        if tok == "(" {
            fts_parts.push(tok);
            continue;
        }
        if tok == ")" {
            while matches!(
                fts_parts.last().map(|s| s.as_str()),
                Some("AND" | "OR" | "NOT") | None
            ) {
                if fts_parts.pop().is_none() {
                    break;
                }
            }
            if !fts_parts.is_empty() {
                fts_parts.push(tok);
            }
            continue;
        }
        let (neg, body) = match tok.strip_prefix('-') {
            Some(rest) if !rest.is_empty() => (true, rest),
            _ => (false, tok.as_str()),
        };
        let (phrase, prefix_star) = if body.starts_with('"') {
            (strip_quotes(body), false)
        } else if let Some(w) = body.strip_suffix('*') {
            (w.to_string(), true)
        } else {
            (body.to_string(), false)
        };
        if phrase.trim().is_empty() {
            continue;
        }
        // Reject tokens made only of FTS punctuation.
        if !phrase.chars().any(|c| c.is_alphanumeric() || c == '_') {
            continue;
        }
        let esc = escape_fts(phrase.trim());
        let term = if prefix_star {
            format!("\"{esc}\"*")
        } else {
            format!("\"{esc}\"")
        };
        plain_terms.push(term.clone());
        if neg && !fts_parts.is_empty() {
            fts_parts.push("NOT".into());
        }
        fts_parts.push(term);
    }

    // Drop dangling operators/parentheses at the edges.
    while let Some(last) = fts_parts.last() {
        if matches!(last.as_str(), "AND" | "OR" | "NOT" | "(") {
            fts_parts.pop();
        } else {
            break;
        }
    }
    while matches!(
        fts_parts.first().map(|s| s.as_str()),
        Some("AND" | "OR" | "NOT" | ")")
    ) {
        fts_parts.remove(0);
    }
    let balanced = {
        let mut depth: i32 = 0;
        let mut ok = true;
        for p in &fts_parts {
            if p == "(" {
                depth += 1;
            } else if p == ")" {
                depth -= 1;
                if depth < 0 {
                    ok = false;
                    break;
                }
            }
        }
        ok && depth == 0
    };
    if !fts_parts.is_empty() && balanced {
        q.fts = Some(fts_parts.join(" "));
    }
    if !plain_terms.is_empty() {
        q.plain = Some(plain_terms.join(" "));
    }
    q
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simple_terms_are_quoted() {
        let q = parse_query("проект план");
        assert_eq!(q.fts.as_deref(), Some("\"проект\" \"план\""));
        assert_eq!(q.plain, q.fts);
    }

    #[test]
    fn boolean_and_phrases() {
        let q = parse_query("\"точный запрос\" OR проект NOT архив*");
        assert_eq!(
            q.fts.as_deref(),
            Some("\"точный запрос\" OR \"проект\" NOT \"архив\"*")
        );
    }

    #[test]
    fn filters_are_extracted() {
        let q = parse_query("path:\"Мои заметки\" tag:работа title:план отпуск");
        assert_eq!(q.path, vec!["Мои заметки"]);
        assert_eq!(q.tag, vec!["работа"]);
        assert_eq!(q.title, vec!["план"]);
        assert_eq!(q.fts.as_deref(), Some("\"отпуск\""));
    }

    #[test]
    fn injection_attempt_is_quoted() {
        let q = parse_query("foo\"bar OR 1=1 --");
        let fts = q.fts.unwrap_or_default();
        // quotes inside a term are doubled; the whole term stays inside one quoted phrase
        assert!(fts.starts_with("\"foo\"\"bar"), "fts = {fts}");
        assert!(!fts.contains("NEAR("), "fts = {fts}");
        // unbalanced parentheses fall back to the conservative plain expression with quoted terms
        let q2 = parse_query("NEAR( OR проект");
        assert!(q2.fts.is_none());
        assert_eq!(q2.plain.as_deref(), Some("\"NEAR\" \"проект\""));
    }

    #[test]
    fn only_filters_no_fts() {
        let q = parse_query("tag:работа");
        assert!(q.fts.is_none());
        assert!(q.plain.is_none());
        assert_eq!(q.tag, vec!["работа"]);
    }

    #[test]
    fn dangling_operators_are_dropped() {
        let q = parse_query("AND OR проект OR");
        assert_eq!(q.fts.as_deref(), Some("\"проект\""));
        let q2 = parse_query("(проект OR план");
        assert!(q2.plain.is_some());
    }

    #[test]
    fn empty_or_punctuation_only() {
        assert_eq!(parse_query("   "), ParsedQuery::default());
        assert_eq!(parse_query("!!! ???").fts, None);
    }

    #[test]
    fn negative_term() {
        let q = parse_query("проект -архив");
        assert_eq!(q.fts.as_deref(), Some("\"проект\" NOT \"архив\""));
        assert_eq!(q.plain.as_deref(), Some("\"проект\" \"архив\""));
    }
}
