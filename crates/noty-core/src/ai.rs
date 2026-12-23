//! Optional AI assistant client. No network call happens unless the user explicitly triggers it.
//! API keys are stored in the OS keychain (keyring) with an environment-variable fallback.

use crate::error::{NotyError, Result};
use crate::index::Index;
use crate::vault::AiConfig;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::time::Duration;

#[cfg(not(target_os = "android"))]
const KEYCHAIN_SERVICE: &str = "noty";
#[cfg(not(target_os = "android"))]
const KEYCHAIN_USER: &str = "ai_api_key";
const ENV_KEY: &str = "NOTY_AI_API_KEY";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContextChunk {
    pub path: String,
    pub title: String,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiConfigView {
    pub provider: String,
    pub base_url: String,
    pub model: String,
    pub has_key: bool,
    pub key_source: Option<String>,
}

#[cfg(not(target_os = "android"))]
pub fn get_api_key() -> Option<String> {
    if let Ok(entry) = keyring::Entry::new(KEYCHAIN_SERVICE, KEYCHAIN_USER) {
        if let Ok(pw) = entry.get_password() {
            if !pw.trim().is_empty() {
                return Some(pw);
            }
        }
    }
    std::env::var(ENV_KEY).ok().filter(|k| !k.trim().is_empty())
}

#[cfg(target_os = "android")]
pub fn get_api_key() -> Option<String> {
    std::env::var(ENV_KEY).ok().filter(|k| !k.trim().is_empty())
}

#[cfg(not(target_os = "android"))]
pub fn key_source() -> Option<String> {
    if let Ok(entry) = keyring::Entry::new(KEYCHAIN_SERVICE, KEYCHAIN_USER) {
        if entry
            .get_password()
            .map(|p| !p.trim().is_empty())
            .unwrap_or(false)
        {
            return Some("keychain".into());
        }
    }
    if std::env::var(ENV_KEY)
        .map(|k| !k.trim().is_empty())
        .unwrap_or(false)
    {
        return Some("env".into());
    }
    None
}

#[cfg(target_os = "android")]
pub fn key_source() -> Option<String> {
    if std::env::var(ENV_KEY)
        .map(|k| !k.trim().is_empty())
        .unwrap_or(false)
    {
        Some("env".into())
    } else {
        None
    }
}

/// Store or clear the API key in the OS keychain. Empty/None clears the stored key.
#[cfg(not(target_os = "android"))]
pub fn set_api_key(key: Option<&str>) -> Result<()> {
    let entry = keyring::Entry::new(KEYCHAIN_SERVICE, KEYCHAIN_USER)
        .map_err(|e| NotyError::Ai(format!("keychain недоступен: {e}")))?;
    match key.map(|k| k.trim()).filter(|k| !k.is_empty()) {
        Some(k) => entry
            .set_password(k)
            .map_err(|e| NotyError::Ai(format!("не удалось сохранить ключ в keychain: {e}"))),
        None => match entry.delete_credential() {
            Ok(()) => Ok(()),
            Err(_) => Ok(()),
        },
    }
}

/// On Android the OS keychain bridge is not wired yet; keys come from NOTY_AI_API_KEY only.
#[cfg(target_os = "android")]
pub fn set_api_key(key: Option<&str>) -> Result<()> {
    match key.map(|k| k.trim()).filter(|k| !k.is_empty()) {
        Some(_) => Err(NotyError::Ai(
            "на Android ключ задаётся через переменную окружения NOTY_AI_API_KEY (системное хранилище ключей пока не подключено)".into(),
        )),
        None => Ok(()),
    }
}

pub fn config_view(cfg: &AiConfig) -> AiConfigView {
    AiConfigView {
        provider: cfg.provider.clone(),
        base_url: cfg.base_url.clone(),
        model: cfg.model.clone(),
        has_key: get_api_key().is_some(),
        key_source: key_source(),
    }
}

pub fn build_context(
    index: &Index,
    query: &str,
    current_note: Option<(&str, &str)>,
    max_chunks: usize,
) -> Result<Vec<ContextChunk>> {
    let mut chunks: Vec<ContextChunk> = Vec::new();
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    if let Some((path, content)) = current_note {
        let text: String = content.chars().take(6000).collect();
        chunks.push(ContextChunk {
            path: path.to_string(),
            title: path.to_string(),
            text,
        });
        seen.insert(path.to_string());
    }
    let q = query.trim();
    if !q.is_empty() {
        let mut hits = index.search(q).unwrap_or_default();
        if hits.is_empty() {
            // Natural-language questions rarely match every word with implicit AND:
            // retry with OR over significant words, then with each word separately.
            let words: Vec<&str> = q
                .split(|c: char| !c.is_alphanumeric() && c != '_' && c != '-')
                .filter(|w| w.chars().count() >= 3)
                .take(8)
                .collect();
            if words.len() > 1 {
                hits = index.search(&words.join(" OR ")).unwrap_or_default();
            }
            if hits.is_empty() {
                for w in &words {
                    if let Ok(mut part) = index.search(w) {
                        hits.append(&mut part);
                        if hits.len() >= max_chunks.max(1) {
                            break;
                        }
                    }
                }
            }
        }
        for h in hits {
            if chunks.len() >= max_chunks.max(1) {
                break;
            }
            if !seen.insert(h.path.clone()) {
                continue;
            }
            let content = index.note_content(&h.path)?.unwrap_or_default();
            let text: String = crate::markdown::make_search_text(&content)
                .chars()
                .take(1500)
                .collect();
            chunks.push(ContextChunk {
                path: h.path,
                title: h.title,
                text,
            });
        }
    }
    Ok(chunks)
}

pub fn build_messages(mode: &str, prompt: &str, chunks: &[ContextChunk]) -> (String, String) {
    let system = "Ты — локальный AI-ассистент NotY. Отвечай на языке пользователя. Используй только предоставленные фрагменты заметок. \
Приводи названия заметок как источники. Не выдумывай факты; если данных недостаточно, прямо скажи об этом и отдели предположения от фактов.";
    let mut ctx = String::new();
    for (i, c) in chunks.iter().enumerate() {
        ctx.push_str(&format!(
            "\n--- Источник {}: {} ({}) ---\n{}\n",
            i + 1,
            c.title,
            c.path,
            c.text
        ));
    }
    let task = match mode {
        "summarize" => format!("Сделай краткую сводку заметки: выдели главные мысли, решения и следующие шаги.\n\nЗапрос пользователя: {}", prompt),
        "draft" => format!("Помоги написать черновик текста на основе заметок. Сохрани факты и тон пользователя.\n\nЗапрос пользователя: {}", prompt),
        _ => format!("Ответь на вопрос, опираясь на источники.\n\nВопрос: {}", prompt),
    };
    let user = if ctx.trim().is_empty() {
        task
    } else {
        format!("{task}\n\nФрагменты заметок (уже выбраны пользователем для отправки):{ctx}")
    };
    (system.to_string(), user)
}

fn post_json(url: &str, auth: Option<&str>, body: &serde_json::Value) -> Result<serde_json::Value> {
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(90))
        .build();
    let mut req = agent.post(url).set("Content-Type", "application/json");
    if let Some(key) = auth {
        req = req.set("Authorization", &format!("Bearer {key}"));
    }
    match req.send_json(body.clone()) {
        Ok(resp) => resp
            .into_json::<serde_json::Value>()
            .map_err(|e| NotyError::Ai(format!("некорректный ответ провайдера: {e}"))),
        Err(ureq::Error::Status(code, resp)) => {
            let text = resp.into_string().unwrap_or_default();
            let short: String = text.chars().take(300).collect();
            Err(NotyError::Ai(format!(
                "провайдер вернул HTTP {code}: {short}"
            )))
        }
        Err(e) => Err(NotyError::Ai(format!("сетевая ошибка: {e}"))),
    }
}

/// Perform a chat completion. Only called from an explicit user action in the UI.
pub fn generate(cfg: &AiConfig, system: &str, user: &str) -> Result<String> {
    let provider = cfg.provider.to_lowercase();
    let base = cfg.base_url.trim_end_matches('/');
    let body = if provider == "ollama" {
        json!({
            "model": cfg.model,
            "stream": false,
            "messages": [
                {"role": "system", "content": system},
                {"role": "user", "content": user}
            ]
        })
    } else {
        json!({
            "model": cfg.model,
            "temperature": 0.2,
            "messages": [
                {"role": "system", "content": system},
                {"role": "user", "content": user}
            ]
        })
    };
    let (url, auth) = if provider == "ollama" {
        (format!("{base}/api/chat"), None)
    } else {
        let key = get_api_key().ok_or_else(|| {
            NotyError::Ai("AI не настроен: добавьте API-ключ в настройках (он хранится в системном хранилище ключей)".into())
        })?;
        (format!("{base}/chat/completions"), Some(key))
    };
    let v = post_json(&url, auth.as_deref(), &body)?;
    let content = if provider == "ollama" {
        v.pointer("/message/content").and_then(|x| x.as_str())
    } else {
        v.pointer("/choices/0/message/content")
            .and_then(|x| x.as_str())
    };
    content
        .map(|s| s.to_string())
        .ok_or_else(|| NotyError::Ai("провайдер вернул ответ без текста".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn context_includes_current_note_and_search_hits() {
        let mut index = Index::open_in_memory().unwrap();
        index
            .index_content(
                "Проект.md",
                "# Проект\n\nЗапуск релиза запланирован на пятницу. #релиз",
                0,
                10,
            )
            .unwrap();
        index
            .index_content(
                "Идея.md",
                "# Идея\n\nРелиз можно анонсировать в блоге.",
                0,
                10,
            )
            .unwrap();
        let chunks = build_context(
            &index,
            "релиз",
            Some(("Текущая.md", "# Текущая\n\nЗаметка")),
            4,
        )
        .unwrap();
        assert_eq!(chunks[0].path, "Текущая.md");
        assert!(chunks.iter().any(|c| c.path == "Проект.md"));
        assert!(chunks.iter().any(|c| c.path == "Идея.md"));
        // no duplicates
        let unique: std::collections::HashSet<_> = chunks.iter().map(|c| c.path.clone()).collect();
        assert_eq!(unique.len(), chunks.len());
    }

    #[test]
    fn natural_language_question_finds_sources() {
        let mut index = Index::open_in_memory().unwrap();
        index
            .index_content(
                "Идеи.md",
                "# Идеи\n\nНемного текста про космос и звёзды.",
                0,
                10,
            )
            .unwrap();
        let chunks = build_context(&index, "Что известно про космос?", None, 4).unwrap();
        assert!(
            chunks.iter().any(|c| c.path == "Идеи.md"),
            "chunks = {chunks:?}"
        );
    }

    #[test]
    fn messages_include_sources_and_mode() {
        let chunks = vec![ContextChunk {
            path: "a.md".into(),
            title: "A".into(),
            text: "content".into(),
        }];
        let (sys, user) = build_messages("qa", "Что нового?", &chunks);
        assert!(sys.contains("только предоставленные"));
        assert!(user.contains("Вопрос: Что нового?"));
        assert!(user.contains("a.md"));
        let (_, draft) = build_messages("draft", "письмо", &[]);
        assert!(draft.contains("черновик"));
    }

    #[test]
    fn missing_key_is_reported_only_when_calling_openai() {
        if std::env::var(ENV_KEY).is_ok() {
            return;
        }
        let cfg = AiConfig {
            provider: "openai".into(),
            base_url: "http://127.0.0.1:9/v1".into(),
            model: "x".into(),
        };
        // If a key exists in the real keychain, skip the assertion; otherwise expect a clear config error.
        if get_api_key().is_none() {
            let err = generate(&cfg, "s", "u").unwrap_err().to_string();
            assert!(err.contains("AI не настроен"), "err = {err}");
        }
    }
}
