//! Tauri IPC layer for NotY. All filesystem access is validated inside noty-core.

use noty_core::ai::{self, ContextChunk};
use noty_core::databases::{self, DatabaseDef, DbViewData, PropertyDef};
use noty_core::import::{self, ImportReport};
use noty_core::index::{Backlinks, GraphData, SearchHit, TagCount};
use noty_core::markdown::{parse_note, LinkRef};
use noty_core::vault::{AiConfig, TemplateInfo, TreeNode, Vault};
use noty_core::Index;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value as Json};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};

struct OpenVault {
    vault: Vault,
    index: Index,
}

struct WatcherHandle {
    _watcher: notify::RecommendedWatcher,
}

struct AppState {
    inner: Mutex<Option<OpenVault>>,
    watcher: Mutex<Option<WatcherHandle>>,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            inner: Mutex::new(None),
            watcher: Mutex::new(None),
        }
    }
}

#[derive(Debug, Serialize)]
struct VaultInfo {
    path: String,
    name: String,
    notes: usize,
    links: usize,
    tags: usize,
    theme: String,
}

#[derive(Debug, Serialize, Deserialize)]
struct NoteDoc {
    path: String,
    title: String,
    content: String,
    frontmatter: Json,
    links: Vec<LinkRef>,
    tags: Vec<String>,
    backlinks: Backlinks,
    templates: Vec<TemplateInfo>,
}

type CmdResult<T> = Result<T, String>;

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

fn vault_info(vault: &Vault, index: &Index) -> CmdResult<VaultInfo> {
    let stats = index.stats().map_err(err)?;
    let name = vault
        .root()
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "Vault".into());
    Ok(VaultInfo {
        path: vault.root_string(),
        name,
        notes: stats.notes,
        links: stats.links,
        tags: stats.tags,
        theme: vault.settings().theme,
    })
}

fn note_doc(vault: &Vault, index: &Index, path: &str) -> CmdResult<NoteDoc> {
    let content = vault.read_note(path).map_err(err)?;
    let parsed = parse_note(path, &content);
    let backlinks = index.backlinks(path).map_err(err)?;
    let templates = vault.list_templates().unwrap_or_default();
    let frontmatter = parsed.frontmatter.unwrap_or(Json::Null);
    Ok(NoteDoc {
        path: path.to_string(),
        title: parsed.title,
        content,
        frontmatter,
        links: parsed.links,
        tags: parsed.tags,
        backlinks,
        templates,
    })
}

#[tauri::command]
fn vault_open(path: String, state: State<'_, AppState>, app: AppHandle) -> CmdResult<VaultInfo> {
    let vault = Vault::open(&path).map_err(err)?;
    vault.seed_defaults().map_err(err)?;
    let mut index = Index::open(&vault.root().join(".noty").join("index.db")).map_err(err)?;
    index.reindex_vault(&vault).map_err(err)?;
    let info = vault_info(&vault, &index)?;
    let root = vault.root().to_path_buf();
    {
        let mut guard = state
            .inner
            .lock()
            .map_err(|_| "state poisoned".to_string())?;
        *guard = Some(OpenVault { vault, index });
    }
    let handle = start_watcher(app.clone(), root);
    if let Ok(mut w) = state.watcher.lock() {
        *w = handle;
    }
    Ok(info)
}

#[tauri::command]
fn vault_info_cmd(state: State<'_, AppState>) -> CmdResult<VaultInfo> {
    let guard = state
        .inner
        .lock()
        .map_err(|_| "state poisoned".to_string())?;
    let open = guard
        .as_ref()
        .ok_or_else(|| "хранилище не открыто".to_string())?;
    vault_info(&open.vault, &open.index)
}

#[tauri::command]
fn vault_tree(state: State<'_, AppState>) -> CmdResult<Vec<TreeNode>> {
    let guard = state
        .inner
        .lock()
        .map_err(|_| "state poisoned".to_string())?;
    let open = guard
        .as_ref()
        .ok_or_else(|| "хранилище не открыто".to_string())?;
    open.vault.tree().map_err(err)
}

#[tauri::command]
fn vault_sync(state: State<'_, AppState>) -> CmdResult<VaultInfo> {
    let mut guard = state
        .inner
        .lock()
        .map_err(|_| "state poisoned".to_string())?;
    let open = guard
        .as_mut()
        .ok_or_else(|| "хранилище не открыто".to_string())?;
    open.index.reindex_vault(&open.vault).map_err(err)?;
    vault_info(&open.vault, &open.index)
}

#[tauri::command]
fn note_read(path: String, state: State<'_, AppState>) -> CmdResult<NoteDoc> {
    let guard = state
        .inner
        .lock()
        .map_err(|_| "state poisoned".to_string())?;
    let open = guard
        .as_ref()
        .ok_or_else(|| "хранилище не открыто".to_string())?;
    note_doc(&open.vault, &open.index, &path)
}

#[tauri::command]
fn note_save(path: String, content: String, state: State<'_, AppState>) -> CmdResult<NoteDoc> {
    let mut guard = state
        .inner
        .lock()
        .map_err(|_| "state poisoned".to_string())?;
    let open = guard
        .as_mut()
        .ok_or_else(|| "хранилище не открыто".to_string())?;
    let clean = open.vault.write_atomic(&path, &content).map_err(err)?;
    open.index.index_file(&open.vault, &clean).map_err(err)?;
    note_doc(&open.vault, &open.index, &clean)
}

#[tauri::command]
fn note_create(
    title: String,
    template: Option<String>,
    state: State<'_, AppState>,
) -> CmdResult<NoteDoc> {
    let mut guard = state
        .inner
        .lock()
        .map_err(|_| "state poisoned".to_string())?;
    let open = guard
        .as_mut()
        .ok_or_else(|| "хранилище не открыто".to_string())?;
    let (path, _) = match template.as_deref().filter(|t| !t.trim().is_empty()) {
        Some(tpl) => open.vault.create_from_template(tpl, &title).map_err(err)?,
        None => open.vault.create_note_titled(&title).map_err(err)?,
    };
    open.index.index_file(&open.vault, &path).map_err(err)?;
    note_doc(&open.vault, &open.index, &path)
}

#[tauri::command]
fn note_rename(from: String, to: String, state: State<'_, AppState>) -> CmdResult<String> {
    let mut guard = state
        .inner
        .lock()
        .map_err(|_| "state poisoned".to_string())?;
    let open = guard
        .as_mut()
        .ok_or_else(|| "хранилище не открыто".to_string())?;
    let clean_to = open.vault.rename_note(&from, &to).map_err(err)?;
    let _ = open.index.remove_path(&from);
    open.index.index_file(&open.vault, &clean_to).map_err(err)?;
    Ok(clean_to)
}

#[tauri::command]
fn note_delete(path: String, state: State<'_, AppState>) -> CmdResult<()> {
    let mut guard = state
        .inner
        .lock()
        .map_err(|_| "state poisoned".to_string())?;
    let open = guard
        .as_mut()
        .ok_or_else(|| "хранилище не открыто".to_string())?;
    open.vault.delete_note(&path).map_err(err)?;
    open.index.remove_path(&path).map_err(err)?;
    Ok(())
}

#[tauri::command]
fn daily_note(date: Option<String>, state: State<'_, AppState>) -> CmdResult<NoteDoc> {
    let mut guard = state
        .inner
        .lock()
        .map_err(|_| "state poisoned".to_string())?;
    let open = guard
        .as_mut()
        .ok_or_else(|| "хранилище не открыто".to_string())?;
    let (path, _, _) = open.vault.daily_note(date.as_deref()).map_err(err)?;
    open.index.index_file(&open.vault, &path).map_err(err)?;
    note_doc(&open.vault, &open.index, &path)
}

#[tauri::command]
fn search(query: String, state: State<'_, AppState>) -> CmdResult<Vec<SearchHit>> {
    let guard = state
        .inner
        .lock()
        .map_err(|_| "state poisoned".to_string())?;
    let open = guard
        .as_ref()
        .ok_or_else(|| "хранилище не открыто".to_string())?;
    open.index.search(&query).map_err(err)
}

#[tauri::command]
fn graph(
    center: Option<String>,
    depth: Option<usize>,
    state: State<'_, AppState>,
) -> CmdResult<GraphData> {
    let guard = state
        .inner
        .lock()
        .map_err(|_| "state poisoned".to_string())?;
    let open = guard
        .as_ref()
        .ok_or_else(|| "хранилище не открыто".to_string())?;
    open.index
        .graph(center.as_deref(), depth.unwrap_or(2))
        .map_err(err)
}

#[tauri::command]
fn backlinks(path: String, state: State<'_, AppState>) -> CmdResult<Backlinks> {
    let guard = state
        .inner
        .lock()
        .map_err(|_| "state poisoned".to_string())?;
    let open = guard
        .as_ref()
        .ok_or_else(|| "хранилище не открыто".to_string())?;
    open.index.backlinks(&path).map_err(err)
}

#[tauri::command]
fn tags(state: State<'_, AppState>) -> CmdResult<Vec<TagCount>> {
    let guard = state
        .inner
        .lock()
        .map_err(|_| "state poisoned".to_string())?;
    let open = guard
        .as_ref()
        .ok_or_else(|| "хранилище не открыто".to_string())?;
    open.index.tags().map_err(err)
}

#[tauri::command]
fn templates_list(state: State<'_, AppState>) -> CmdResult<Vec<TemplateInfo>> {
    let guard = state
        .inner
        .lock()
        .map_err(|_| "state poisoned".to_string())?;
    let open = guard
        .as_ref()
        .ok_or_else(|| "хранилище не открыто".to_string())?;
    open.vault.list_templates().map_err(err)
}

#[tauri::command]
fn db_list(state: State<'_, AppState>) -> CmdResult<Vec<DatabaseDef>> {
    let guard = state
        .inner
        .lock()
        .map_err(|_| "state poisoned".to_string())?;
    let open = guard
        .as_ref()
        .ok_or_else(|| "хранилище не открыто".to_string())?;
    databases::list_databases(&open.vault).map_err(err)
}

#[tauri::command]
fn db_create(name: String, state: State<'_, AppState>) -> CmdResult<DatabaseDef> {
    let guard = state
        .inner
        .lock()
        .map_err(|_| "state poisoned".to_string())?;
    let open = guard
        .as_ref()
        .ok_or_else(|| "хранилище не открыто".to_string())?;
    databases::create_db(&open.vault, &name).map_err(err)
}

#[tauri::command]
fn db_delete(id: String, state: State<'_, AppState>) -> CmdResult<()> {
    let guard = state
        .inner
        .lock()
        .map_err(|_| "state poisoned".to_string())?;
    let open = guard
        .as_ref()
        .ok_or_else(|| "хранилище не открыто".to_string())?;
    databases::delete_db(&open.vault, &id).map_err(err)
}

#[tauri::command]
fn db_get(id: String, state: State<'_, AppState>) -> CmdResult<DbViewData> {
    let guard = state
        .inner
        .lock()
        .map_err(|_| "state poisoned".to_string())?;
    let open = guard
        .as_ref()
        .ok_or_else(|| "хранилище не открыто".to_string())?;
    databases::load_db_view(&open.vault, &open.index, &id).map_err(err)
}

#[tauri::command]
fn db_add_row(
    id: String,
    title: String,
    props: Option<Json>,
    state: State<'_, AppState>,
) -> CmdResult<DbViewData> {
    let mut guard = state
        .inner
        .lock()
        .map_err(|_| "state poisoned".to_string())?;
    let open = guard
        .as_mut()
        .ok_or_else(|| "хранилище не открыто".to_string())?;
    let map = props
        .and_then(|p| p.as_object().cloned())
        .unwrap_or_default();
    databases::create_row(&open.vault, &mut open.index, &id, &title, &map).map_err(err)?;
    databases::load_db_view(&open.vault, &open.index, &id).map_err(err)
}

#[tauri::command]
fn db_set_cell(
    id: String,
    row_path: String,
    prop: String,
    value: Option<Json>,
    state: State<'_, AppState>,
) -> CmdResult<DbViewData> {
    let mut guard = state
        .inner
        .lock()
        .map_err(|_| "state poisoned".to_string())?;
    let open = guard
        .as_mut()
        .ok_or_else(|| "хранилище не открыто".to_string())?;
    databases::set_cell(&open.vault, &mut open.index, &id, &row_path, &prop, value).map_err(err)?;
    databases::load_db_view(&open.vault, &open.index, &id).map_err(err)
}

#[tauri::command]
fn db_delete_row(
    id: String,
    row_path: String,
    state: State<'_, AppState>,
) -> CmdResult<DbViewData> {
    let mut guard = state
        .inner
        .lock()
        .map_err(|_| "state poisoned".to_string())?;
    let open = guard
        .as_mut()
        .ok_or_else(|| "хранилище не открыто".to_string())?;
    databases::delete_row(&open.vault, &mut open.index, &row_path).map_err(err)?;
    databases::load_db_view(&open.vault, &open.index, &id).map_err(err)
}

#[tauri::command]
fn db_add_property(
    id: String,
    prop: PropertyDef,
    state: State<'_, AppState>,
) -> CmdResult<DatabaseDef> {
    let guard = state
        .inner
        .lock()
        .map_err(|_| "state poisoned".to_string())?;
    let open = guard
        .as_ref()
        .ok_or_else(|| "хранилище не открыто".to_string())?;
    databases::add_property(&open.vault, &id, prop).map_err(err)
}

#[tauri::command]
fn import_obsidian_cmd(path: String, state: State<'_, AppState>) -> CmdResult<ImportReport> {
    let mut guard = state
        .inner
        .lock()
        .map_err(|_| "state poisoned".to_string())?;
    let open = guard
        .as_mut()
        .ok_or_else(|| "хранилище не открыто".to_string())?;
    import::import_obsidian(&open.vault, &mut open.index, &path).map_err(err)
}

#[tauri::command]
fn import_notion_cmd(path: String, state: State<'_, AppState>) -> CmdResult<ImportReport> {
    let mut guard = state
        .inner
        .lock()
        .map_err(|_| "state poisoned".to_string())?;
    let open = guard
        .as_mut()
        .ok_or_else(|| "хранилище не открыто".to_string())?;
    import::import_notion(&open.vault, &mut open.index, &path).map_err(err)
}

#[tauri::command]
fn ai_config_get(state: State<'_, AppState>) -> CmdResult<ai::AiConfigView> {
    let guard = state
        .inner
        .lock()
        .map_err(|_| "state poisoned".to_string())?;
    let open = guard
        .as_ref()
        .ok_or_else(|| "хранилище не открыто".to_string())?;
    Ok(ai::config_view(&open.vault.settings().ai))
}

#[tauri::command]
fn ai_config_set(
    config: AiConfig,
    api_key: Option<String>,
    clear_key: bool,
    state: State<'_, AppState>,
) -> CmdResult<ai::AiConfigView> {
    let guard = state
        .inner
        .lock()
        .map_err(|_| "state poisoned".to_string())?;
    let open = guard
        .as_ref()
        .ok_or_else(|| "хранилище не открыто".to_string())?;
    if clear_key {
        ai::set_api_key(None).map_err(err)?;
    } else if let Some(key) = api_key.as_deref().filter(|k| !k.trim().is_empty()) {
        ai::set_api_key(Some(key)).map_err(err)?;
    }
    let mut settings = open.vault.settings();
    settings.ai = AiConfig {
        provider: if config.provider == "ollama" {
            "ollama".into()
        } else {
            "openai".into()
        },
        base_url: config.base_url.trim().to_string(),
        model: config.model.trim().to_string(),
    };
    open.vault.save_settings(&settings).map_err(err)?;
    Ok(ai::config_view(&settings.ai))
}

#[derive(Serialize)]
struct AiContextView {
    chunks: Vec<ContextChunk>,
    provider: String,
    model: String,
    has_key: bool,
    configured: bool,
}

fn ai_context_inner(
    open: &OpenVault,
    mode: &str,
    prompt: &str,
    note_path: Option<&str>,
) -> CmdResult<(Vec<ContextChunk>, bool)> {
    let settings = open.vault.settings();
    let cfg = settings.ai;
    let has_key = ai::get_api_key().is_some();
    let configured = cfg.provider == "ollama" || has_key;
    let current: Option<(String, String)> = if matches!(mode, "summarize" | "draft") {
        note_path.and_then(|p| open.vault.read_note(p).ok().map(|c| (p.to_string(), c)))
    } else {
        None
    };
    let chunks = ai::build_context(
        &open.index,
        if mode == "qa" { prompt } else { "" },
        current.as_ref().map(|(p, c)| (p.as_str(), c.as_str())),
        6,
    )
    .map_err(err)?;
    Ok((chunks, configured))
}

#[tauri::command]
fn ai_context(
    mode: String,
    prompt: String,
    note_path: Option<String>,
    state: State<'_, AppState>,
) -> CmdResult<AiContextView> {
    let guard = state
        .inner
        .lock()
        .map_err(|_| "state poisoned".to_string())?;
    let open = guard
        .as_ref()
        .ok_or_else(|| "хранилище не открыто".to_string())?;
    let (chunks, configured) = ai_context_inner(open, &mode, &prompt, note_path.as_deref())?;
    let cfg = open.vault.settings().ai;
    Ok(AiContextView {
        chunks,
        provider: cfg.provider.clone(),
        model: cfg.model.clone(),
        has_key: ai::get_api_key().is_some(),
        configured,
    })
}

#[derive(Serialize)]
struct AiAnswer {
    answer: String,
    sources: Vec<Json>,
}

#[tauri::command]
fn ai_generate(
    mode: String,
    prompt: String,
    note_path: Option<String>,
    state: State<'_, AppState>,
) -> CmdResult<AiAnswer> {
    let guard = state
        .inner
        .lock()
        .map_err(|_| "state poisoned".to_string())?;
    let open = guard
        .as_ref()
        .ok_or_else(|| "хранилище не открыто".to_string())?;
    let (chunks, configured) = ai_context_inner(open, &mode, &prompt, note_path.as_deref())?;
    if !configured {
        return Err(
            "AI не настроен: укажите API-ключ или выберите локальный Ollama в настройках".into(),
        );
    }
    if chunks.is_empty() {
        return Err(
            "Не найдено заметок для контекста. Уточните запрос или добавьте ключевые слова.".into(),
        );
    }
    let (system, user) = ai::build_messages(&mode, &prompt, &chunks);
    let answer = ai::generate(&open.vault.settings().ai, &system, &user).map_err(err)?;
    let sources = chunks
        .iter()
        .map(|c| json!({"path": c.path, "title": c.title}))
        .collect();
    Ok(AiAnswer { answer, sources })
}

/// Android WebView's `navigator.onLine` stays true in airplane mode, so ask ConnectivityManager natively.
/// Returns None on desktop (the frontend falls back to navigator.onLine).
#[tauri::command]
fn network_online() -> Option<bool> {
    #[cfg(target_os = "android")]
    {
        android_network_online()
    }
    #[cfg(not(target_os = "android"))]
    {
        None
    }
}

#[cfg(target_os = "android")]
fn android_network_online() -> Option<bool> {
    use jni::objects::{JObject, JValue};
    use jni::JavaVM;
    let ctx = ndk_context::android_context();
    let vm = unsafe { JavaVM::from_raw(ctx.vm().cast()) }.ok()?;
    let mut env = vm.attach_current_thread().ok()?;
    let result = (|| -> Option<bool> {
        let context = unsafe { JObject::from_raw(ctx.context().cast()) };
        // Airplane mode is authoritative: a stale VPN network can still look "active" to ConnectivityManager.
        let resolver = env
            .call_method(
                &context,
                "getContentResolver",
                "()Landroid/content/ContentResolver;",
                &[],
            )
            .ok()?
            .l()
            .ok()?;
        let key = JObject::from(env.new_string("airplane_mode_on").ok()?);
        let global_cls = env.find_class("android/provider/Settings$Global").ok()?;
        let airplane = env
            .call_static_method(
                global_cls,
                "getInt",
                "(Landroid/content/ContentResolver;Ljava/lang/String;I)I",
                &[
                    JValue::Object(&resolver),
                    JValue::Object(&key),
                    JValue::Int(0),
                ],
            )
            .ok()?
            .i()
            .ok()?;
        if airplane != 0 {
            return Some(false);
        }
        let service = JObject::from(env.new_string("connectivity").ok()?);
        let cm = env
            .call_method(
                &context,
                "getSystemService",
                "(Ljava/lang/String;)Ljava/lang/Object;",
                &[JValue::Object(&service)],
            )
            .ok()?
            .l()
            .ok()?;
        if cm.is_null() {
            return None;
        }
        let network = env
            .call_method(&cm, "getActiveNetwork", "()Landroid/net/Network;", &[])
            .ok()?
            .l()
            .ok()?;
        if network.is_null() {
            return Some(false);
        }
        let caps = env
            .call_method(
                &cm,
                "getNetworkCapabilities",
                "(Landroid/net/Network;)Landroid/net/NetworkCapabilities;",
                &[JValue::Object(&network)],
            )
            .ok()?
            .l()
            .ok()?;
        if caps.is_null() {
            return Some(false);
        }
        // android.net.NetworkCapabilities.NET_CAPABILITY_INTERNET == 12
        let has_internet = env
            .call_method(&caps, "hasCapability", "(I)Z", &[JValue::Int(12)])
            .ok()?
            .z()
            .ok()?;
        Some(has_internet)
    })();
    // Never leave a pending Java exception on the IPC thread (it would crash the JVM).
    if env.exception_check().unwrap_or(false) {
        let _ = env.exception_clear();
        return None;
    }
    result
}

#[tauri::command]
fn default_vault() -> Option<String> {
    std::env::var("NOTY_VAULT")
        .ok()
        .filter(|v| !v.trim().is_empty())
}

#[tauri::command]
fn vault_open_demo(state: State<'_, AppState>, app: AppHandle) -> CmdResult<VaultInfo> {
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|e| e.to_string())?
        .join("NotY Demo Vault");
    std::fs::create_dir_all(&dir).map_err(err)?;
    let vault = Vault::open(&dir).map_err(err)?;
    vault.seed_defaults().map_err(err)?;
    let mut index = Index::open(&vault.root().join(".noty").join("index.db")).map_err(err)?;
    index.reindex_vault(&vault).map_err(err)?;
    // Templates are seeded before this point, so check for the demo marker note instead of notes == 0.
    if !vault.root().join("Добро пожаловать.md").exists() {
        let _ = vault.write_atomic(
            "Добро пожаловать.md",
            "# Добро пожаловать в NotY\n\nЭто демо-хранилище. Попробуйте:\n\n- открыть [[Проект запуска]]\n- посмотреть #демо теги\n- нажать «Граф связей» слева\n- открыть базу «Задачи» и переключить представления\n\n> [!TIP] Всё хранится в обычных Markdown-файлах\n> Папку можно открыть в любом редакторе.\n",
        );
        let _ = vault.write_atomic(
            "Проект запуска.md",
            "---\ntitle: Проект запуска\ntags: [проект, демо]\n---\n# Проект запуска\n\nСвязан с [[Идеи]] и [[Добро пожаловать]].\n\n## Этапы\n\n- [x] Описать идею\n- [ ] Подготовить прототип\n- [ ] Провести демо\n\n## Решения\n\n- Используем Markdown как источник истины.\n",
        );
        let _ = vault.write_atomic(
            "Идеи.md",
            "# Идеи\n\n- [ ] Добавить ещё одну заметку\n- [ ] Связать её с [[Проект запуска]]\n\n#идеи #демо\n",
        );
        if let Ok(db) = databases::create_db(&vault, "Задачи") {
            let mut p1 = serde_json::Map::new();
            p1.insert("Статус".into(), json!("В работе"));
            p1.insert("Приоритет".into(), json!("Высокий"));
            p1.insert("Срок".into(), json!("2026-12-30"));
            let _ = databases::create_row(&vault, &mut index, &db.id, "Подготовить прототип", &p1);
            let mut p2 = serde_json::Map::new();
            p2.insert("Статус".into(), json!("Готово"));
            p2.insert("Приоритет".into(), json!("Средний"));
            let _ = databases::create_row(&vault, &mut index, &db.id, "Описать идею", &p2);
            let mut p3 = serde_json::Map::new();
            p3.insert("Статус".into(), json!("К выполнению"));
            p3.insert("Приоритет".into(), json!("Высокий"));
            let _ = databases::create_row(&vault, &mut index, &db.id, "Провести демо", &p3);
        }
        let _ = index.reindex_vault(&vault);
    }
    let info = vault_info(&vault, &index)?;
    let root = vault.root().to_path_buf();
    {
        let mut guard = state
            .inner
            .lock()
            .map_err(|_| "state poisoned".to_string())?;
        *guard = Some(OpenVault { vault, index });
    }
    let handle = start_watcher(app.clone(), root);
    if let Ok(mut w) = state.watcher.lock() {
        *w = handle;
    }
    Ok(info)
}

#[tauri::command]
fn app_info(state: State<'_, AppState>) -> CmdResult<Json> {
    let has_vault = state.inner.lock().map(|g| g.is_some()).unwrap_or(false);
    Ok(json!({
        "version": env!("CARGO_PKG_VERSION"),
        "telemetry": false,
        "network": "on-demand",
        "hasVault": has_vault,
        "aiKeySources": ai::key_source(),
    }))
}

fn start_watcher(app: AppHandle, root: PathBuf) -> Option<WatcherHandle> {
    use notify::Watcher;
    let (tx, rx) = std::sync::mpsc::channel::<notify::Result<notify::Event>>();
    let mut watcher = notify::recommended_watcher(move |res| {
        let _ = tx.send(res);
    })
    .ok()?;
    watcher
        .watch(&root, notify::RecursiveMode::Recursive)
        .ok()?;
    let app_handle = app.clone();
    std::thread::spawn(move || {
        loop {
            match rx.recv_timeout(Duration::from_millis(400)) {
                Ok(_) => {
                    // Debounce: collect further events for a short window.
                    while rx.recv_timeout(Duration::from_millis(250)).is_ok() {}
                    let _ =
                        app_handle.emit("vault-changed", serde_json::json!({"reason": "external"}));
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => continue,
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
    });
    Some(WatcherHandle { _watcher: watcher })
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(AppState::default())
        .setup(|app| {
            // Allow the frontend to be opened without a vault; nothing else to initialise here.
            let _ = app.get_webview_window("main");
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            vault_open,
            vault_info_cmd,
            vault_tree,
            vault_sync,
            note_read,
            note_save,
            note_create,
            note_rename,
            note_delete,
            daily_note,
            search,
            graph,
            backlinks,
            tags,
            templates_list,
            db_list,
            db_create,
            db_delete,
            db_get,
            db_add_row,
            db_set_cell,
            db_delete_row,
            db_add_property,
            import_obsidian_cmd,
            import_notion_cmd,
            ai_config_get,
            ai_config_set,
            ai_context,
            ai_generate,
            app_info,
            network_online,
            default_vault,
            vault_open_demo,
        ])
        .run(tauri::generate_context!())
        .expect("error while running NotY");
}
