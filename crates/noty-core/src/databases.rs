//! Databases over notes: schema in .noty/databases/<id>.json, rows are Markdown notes
//! with frontmatter `noty_db: <id>`. Relations, rollups and formulas are computed in Rust.

use crate::error::{NotyError, Result};
use crate::formula::{self, Value as FValue};
use crate::index::Index;
use crate::markdown::{frontmatter_json, set_frontmatter_fields};
use crate::vault::{clean_rel, Vault};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value as Json};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RelationDef {
    pub database: String,
    #[serde(default)]
    pub two_way_property: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RollupDef {
    pub relation_property: String,
    pub target_property: String,
    pub aggregate: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FormulaDef {
    pub expression: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PropertyDef {
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub options: Vec<String>,
    #[serde(default)]
    pub relation: Option<RelationDef>,
    #[serde(default)]
    pub rollup: Option<RollupDef>,
    #[serde(default)]
    pub formula: Option<FormulaDef>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct SortDef {
    pub property: String,
    #[serde(default = "default_dir")]
    pub direction: String,
}
fn default_dir() -> String {
    "asc".into()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct ViewConfig {
    #[serde(default)]
    pub group_by: Option<String>,
    #[serde(default)]
    pub date_property: Option<String>,
    #[serde(default)]
    pub start_property: Option<String>,
    #[serde(default)]
    pub end_property: Option<String>,
    #[serde(default)]
    pub sort: Option<SortDef>,
    #[serde(default)]
    pub visible_properties: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ViewDef {
    pub id: String,
    pub name: String,
    #[serde(rename = "type")]
    pub view_type: String,
    #[serde(default)]
    pub config: ViewConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DatabaseDef {
    pub id: String,
    pub name: String,
    pub properties: Vec<PropertyDef>,
    pub views: Vec<ViewDef>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Row {
    pub path: String,
    pub title: String,
    pub cells: Map<String, Json>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DbViewData {
    pub database: DatabaseDef,
    pub rows: Vec<Row>,
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn db_rel(id: &str) -> Result<String> {
    if !valid_id(id) {
        return Err(NotyError::InvalidInput(format!(
            "некорректный id базы: {id}"
        )));
    }
    Ok(format!(".noty/databases/{id}.json"))
}

pub fn slugify(name: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = false;
    for ch in name.trim().chars() {
        if ch.is_alphanumeric() {
            out.extend(ch.to_lowercase());
            prev_dash = false;
        } else if (ch.is_whitespace() || ch == '-' || ch == '_') && !out.is_empty() && !prev_dash {
            out.push('-');
            prev_dash = true;
        }
    }
    let out = out.trim_matches('-').chars().take(60).collect::<String>();
    if out.is_empty() {
        "database".into()
    } else {
        out
    }
}

pub fn list_databases(vault: &Vault) -> Result<Vec<DatabaseDef>> {
    let dir = vault.db_dir();
    let mut defs = Vec::new();
    if let Ok(rd) = std::fs::read_dir(&dir) {
        for entry in rd.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("json") {
                if let Ok(text) = std::fs::read_to_string(&path) {
                    if let Ok(def) = serde_json::from_str::<DatabaseDef>(&text) {
                        defs.push(def);
                    }
                }
            }
        }
    }
    defs.sort_by_key(|a| a.name.to_lowercase());
    Ok(defs)
}

pub fn load_db(vault: &Vault, id: &str) -> Result<DatabaseDef> {
    let rel = db_rel(id)?;
    let text = vault
        .read_note(&rel)
        .map_err(|_| NotyError::NotFound(format!("база не найдена: {id}")))?;
    Ok(serde_json::from_str(&text)?)
}

pub fn save_db(vault: &Vault, def: &DatabaseDef) -> Result<()> {
    let rel = db_rel(&def.id)?;
    let data = serde_json::to_string_pretty(def)?;
    vault.write_atomic(&rel, &data)?;
    Ok(())
}

pub fn default_properties() -> Vec<PropertyDef> {
    vec![
        PropertyDef {
            name: "Статус".into(),
            kind: "status".into(),
            options: vec!["К выполнению".into(), "В работе".into(), "Готово".into()],
            relation: None,
            rollup: None,
            formula: None,
        },
        PropertyDef {
            name: "Приоритет".into(),
            kind: "select".into(),
            options: vec!["Низкий".into(), "Средний".into(), "Высокий".into()],
            relation: None,
            rollup: None,
            formula: None,
        },
        PropertyDef {
            name: "Срок".into(),
            kind: "date".into(),
            options: vec![],
            relation: None,
            rollup: None,
            formula: None,
        },
        PropertyDef {
            name: "Описание".into(),
            kind: "text".into(),
            options: vec![],
            relation: None,
            rollup: None,
            formula: None,
        },
        PropertyDef {
            name: "Сводка".into(),
            kind: "formula".into(),
            options: vec![],
            relation: None,
            rollup: None,
            formula: Some(FormulaDef {
                expression: "concat(prop(\"Статус\"), \" · \", prop(\"Срок\"))".into(),
            }),
        },
    ]
}

pub fn default_views() -> Vec<ViewDef> {
    vec![
        ViewDef {
            id: "table".into(),
            name: "Таблица".into(),
            view_type: "table".into(),
            config: ViewConfig::default(),
        },
        ViewDef {
            id: "board".into(),
            name: "Доска".into(),
            view_type: "board".into(),
            config: ViewConfig {
                group_by: Some("Статус".into()),
                ..Default::default()
            },
        },
        ViewDef {
            id: "calendar".into(),
            name: "Календарь".into(),
            view_type: "calendar".into(),
            config: ViewConfig {
                date_property: Some("Срок".into()),
                ..Default::default()
            },
        },
        ViewDef {
            id: "list".into(),
            name: "Список".into(),
            view_type: "list".into(),
            config: ViewConfig::default(),
        },
        ViewDef {
            id: "gallery".into(),
            name: "Галерея".into(),
            view_type: "gallery".into(),
            config: ViewConfig::default(),
        },
        ViewDef {
            id: "timeline".into(),
            name: "Таймлайн".into(),
            view_type: "timeline".into(),
            config: ViewConfig {
                start_property: Some("Срок".into()),
                end_property: Some("Срок".into()),
                date_property: Some("Срок".into()),
                ..Default::default()
            },
        },
    ]
}

pub fn create_db(vault: &Vault, name: &str) -> Result<DatabaseDef> {
    let name = name.trim();
    if name.is_empty() {
        return Err(NotyError::InvalidInput(
            "имя базы не может быть пустым".into(),
        ));
    }
    let existing = list_databases(vault)?;
    if existing
        .iter()
        .any(|d| d.name.to_lowercase() == name.to_lowercase())
    {
        return Err(NotyError::InvalidInput(format!(
            "база уже существует: {name}"
        )));
    }
    let id = format!("db-{}", &uuid::Uuid::new_v4().simple().to_string()[..8]);
    let def = DatabaseDef {
        id,
        name: name.to_string(),
        properties: default_properties(),
        views: default_views(),
    };
    save_db(vault, &def)?;
    Ok(def)
}

pub fn delete_db(vault: &Vault, id: &str) -> Result<()> {
    let rel = db_rel(id)?;
    vault.delete_note(&rel)?;
    Ok(())
}

pub fn add_property(vault: &Vault, id: &str, prop: PropertyDef) -> Result<DatabaseDef> {
    if prop.name.trim().is_empty() {
        return Err(NotyError::InvalidInput(
            "имя свойства не может быть пустым".into(),
        ));
    }
    let mut def = load_db(vault, id)?;
    if def
        .properties
        .iter()
        .any(|p| p.name.to_lowercase() == prop.name.to_lowercase())
    {
        return Err(NotyError::InvalidInput(format!(
            "свойство уже существует: {}",
            prop.name
        )));
    }
    validate_property(&prop)?;
    def.properties.push(prop);
    save_db(vault, &def)?;
    Ok(def)
}

pub fn validate_property(p: &PropertyDef) -> Result<()> {
    let known = [
        "text",
        "number",
        "select",
        "multi_select",
        "status",
        "date",
        "checkbox",
        "url",
        "email",
        "tags",
        "relation",
        "rollup",
        "formula",
    ];
    if !known.contains(&p.kind.as_str()) {
        return Err(NotyError::InvalidInput(format!(
            "неизвестный тип свойства: {}",
            p.kind
        )));
    }
    match p.kind.as_str() {
        "relation" => {
            if p.relation.is_none() {
                return Err(NotyError::InvalidInput(
                    "relation требует relation.database".into(),
                ));
            }
        }
        "rollup" => {
            let r = p
                .rollup
                .as_ref()
                .ok_or_else(|| NotyError::InvalidInput("rollup требует rollup-конфиг".into()))?;
            if !AGGREGATES.contains(&r.aggregate.as_str()) {
                return Err(NotyError::InvalidInput(format!(
                    "неизвестный агрегат: {}",
                    r.aggregate
                )));
            }
        }
        "formula"
            if p.formula
                .as_ref()
                .map(|f| f.expression.trim().is_empty())
                .unwrap_or(true)
            => {
                return Err(NotyError::InvalidInput("formula требует expression".into()));
            }
        _ => {}
    }
    Ok(())
}

pub const AGGREGATES: &[&str] = &[
    "show_original",
    "show_unique",
    "count_all",
    "count_values",
    "sum",
    "average",
    "min",
    "max",
    "range",
    "median",
    "percent_empty",
    "checked",
    "unchecked",
];

fn raw_targets(v: &Json) -> Vec<String> {
    match v {
        Json::String(s) => s
            .split(',')
            .map(|x| x.trim().to_string())
            .filter(|x| !x.is_empty())
            .collect(),
        Json::Array(arr) => arr
            .iter()
            .filter_map(|x| x.as_str().map(|s| s.to_string()))
            .filter(|s| !s.is_empty())
            .collect(),
        _ => Vec::new(),
    }
}

fn json_is_empty(v: &Json) -> bool {
    match v {
        Json::Null => true,
        Json::String(s) => s.trim().is_empty(),
        Json::Array(a) => a.is_empty(),
        _ => false,
    }
}

fn json_number(v: &Json) -> Option<f64> {
    match v {
        Json::Number(n) => n.as_f64(),
        Json::String(s) => s.trim().replace(',', ".").parse().ok(),
        Json::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
        _ => None,
    }
}

fn median(mut nums: Vec<f64>) -> f64 {
    nums.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let n = nums.len();
    if n == 0 {
        return 0.0;
    }
    if n % 2 == 1 {
        nums[n / 2]
    } else {
        (nums[n / 2 - 1] + nums[n / 2]) / 2.0
    }
}

pub fn aggregate_rows(agg: &str, related: &[&Row], target_property: &str) -> Json {
    let values: Vec<&Json> = related
        .iter()
        .filter_map(|r| r.cells.get(target_property))
        .collect();
    let non_empty: Vec<&Json> = values
        .iter()
        .copied()
        .filter(|v| !json_is_empty(v))
        .collect();
    let numbers: Vec<f64> = non_empty.iter().filter_map(|v| json_number(v)).collect();
    let rounded = |x: f64| -> Json {
        let r = (x * 1_000_000.0).round() / 1_000_000.0;
        if r.fract() == 0.0 && r.abs() < 1e15 {
            json!(r as i64)
        } else {
            json!(r)
        }
    };
    match agg {
        "count_all" => json!(related.len()),
        "count_values" => json!(non_empty.len()),
        "percent_empty" => {
            if related.is_empty() {
                json!(0)
            } else {
                rounded(100.0 * (related.len() - non_empty.len()) as f64 / related.len() as f64)
            }
        }
        "show_original" => Json::Array(non_empty.into_iter().cloned().collect()),
        "show_unique" => {
            let mut seen = HashSet::new();
            let mut out = Vec::new();
            for v in non_empty {
                let key = v.to_string();
                if seen.insert(key) {
                    out.push(v.clone());
                }
            }
            Json::Array(out)
        }
        "checked" => json!(related
            .iter()
            .filter(|r| r.cells.get(target_property).and_then(|v| v.as_bool()) == Some(true))
            .count()),
        "unchecked" => json!(related
            .iter()
            .filter(|r| r.cells.get(target_property).and_then(|v| v.as_bool()) != Some(true))
            .count()),
        "sum" => rounded(numbers.iter().sum()),
        "average" => {
            if numbers.is_empty() {
                Json::Null
            } else {
                rounded(numbers.iter().sum::<f64>() / numbers.len() as f64)
            }
        }
        "min" => numbers
            .iter()
            .cloned()
            .fold(None, |acc: Option<f64>, n| {
                Some(acc.map_or(n, |a| a.min(n)))
            })
            .map(rounded)
            .unwrap_or(Json::Null),
        "max" => numbers
            .iter()
            .cloned()
            .fold(None, |acc: Option<f64>, n| {
                Some(acc.map_or(n, |a| a.max(n)))
            })
            .map(rounded)
            .unwrap_or(Json::Null),
        "range" => {
            if numbers.is_empty() {
                Json::Null
            } else {
                let mn = numbers.iter().cloned().fold(f64::INFINITY, f64::min);
                let mx = numbers.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
                rounded(mx - mn)
            }
        }
        "median" => {
            if numbers.is_empty() {
                Json::Null
            } else {
                rounded(median(numbers))
            }
        }
        _ => Json::Null,
    }
}

fn target_candidates(row: &Row, def: &DatabaseDef) -> Vec<String> {
    let mut c = vec![
        row.path.to_lowercase(),
        row.path.trim_end_matches(".md").to_lowercase(),
        row.title.to_lowercase(),
    ];
    c.push(crate::index::normalize_target(&row.path));
    let _ = def;
    c.sort();
    c.dedup();
    c
}

fn resolve_row_path(target: &str, rows: &[Row], def: &DatabaseDef) -> Option<String> {
    let norm = crate::index::normalize_target(target);
    for r in rows {
        if target_candidates(r, def).iter().any(|c| c == &norm) {
            return Some(r.path.clone());
        }
    }
    None
}

fn build_rows_for(def: &DatabaseDef, notes: &[crate::index::NoteJson]) -> Vec<Row> {
    let mut rows = Vec::new();
    for n in notes {
        if n.frontmatter.get("noty_db").and_then(|v| v.as_str()) != Some(def.id.as_str()) {
            continue;
        }
        let mut cells = Map::new();
        for p in &def.properties {
            let v = n.frontmatter.get(&p.name).cloned().unwrap_or(Json::Null);
            cells.insert(p.name.clone(), v);
        }
        rows.push(Row {
            path: n.path.clone(),
            title: n.title.clone(),
            cells,
        });
    }
    rows.sort_by_key(|a| a.title.to_lowercase());
    rows
}

/// Load all databases with computed relation/rollup/formula cells, then return the requested one.
pub fn load_db_view(vault: &Vault, index: &Index, id: &str) -> Result<DbViewData> {
    let defs = list_databases(vault)?;
    let Some(target_def) = defs.iter().find(|d| d.id == id).cloned() else {
        return Err(NotyError::NotFound(format!("база не найдена: {id}")));
    };
    let notes = index.notes_with_frontmatter()?;
    let mut rows_by_db: HashMap<String, Vec<Row>> = HashMap::new();
    for def in &defs {
        rows_by_db.insert(def.id.clone(), build_rows_for(def, &notes));
    }
    let defs_by_id: HashMap<String, DatabaseDef> =
        defs.iter().map(|d| (d.id.clone(), d.clone())).collect();

    // Pass 1: resolve relation values to target row paths.
    for def in &defs {
        let rows_snapshot: Vec<Row> = rows_by_db.get(&def.id).cloned().unwrap_or_default();
        for i in 0..rows_snapshot.len() {
            for p in &def.properties {
                if p.kind != "relation" {
                    continue;
                }
                let Some(rel) = &p.relation else { continue };
                let Some(target_rows) = rows_by_db.get(&rel.database) else {
                    continue;
                };
                let Some(target_def) = defs_by_id.get(&rel.database) else {
                    continue;
                };
                let Some(current) = rows_by_db.get(&def.id).and_then(|r| r.get(i)).cloned() else {
                    continue;
                };
                let raw = current.cells.get(&p.name).cloned().unwrap_or(Json::Null);
                let targets = raw_targets(&raw);
                let resolved: Vec<Json> = targets
                    .iter()
                    .map(|t| match resolve_row_path(t, target_rows, target_def) {
                        Some(p) => Json::String(p),
                        None => Json::String(t.clone()),
                    })
                    .collect();
                if let Some(rows) = rows_by_db.get_mut(&def.id) {
                    if let Some(row) = rows.get_mut(i) {
                        row.cells.insert(p.name.clone(), Json::Array(resolved));
                    }
                }
            }
        }
    }

    // Pass 2: rollups (depend on relations).
    for def in &defs {
        for p in &def.properties {
            if p.kind != "rollup" {
                continue;
            }
            let Some(rollup) = &p.rollup else { continue };
            let Some(rel_prop) = def
                .properties
                .iter()
                .find(|rp| rp.name == rollup.relation_property)
            else {
                continue;
            };
            let Some(rel) = &rel_prop.relation else {
                continue;
            };
            let target_rows = rows_by_db.get(&rel.database).cloned().unwrap_or_default();
            let target_def =
                defs_by_id
                    .get(&rel.database)
                    .cloned()
                    .unwrap_or_else(|| DatabaseDef {
                        id: String::new(),
                        name: String::new(),
                        properties: vec![],
                        views: vec![],
                    });
            let rows_len = rows_by_db.get(&def.id).map(|r| r.len()).unwrap_or(0);
            for i in 0..rows_len {
                let link_values = rows_by_db
                    .get(&def.id)
                    .and_then(|r| r.get(i))
                    .and_then(|row| row.cells.get(&rollup.relation_property))
                    .cloned()
                    .unwrap_or(Json::Null);
                let mut related: Vec<&Row> = Vec::new();
                for t in raw_targets(&link_values) {
                    match resolve_row_path(&t, &target_rows, &target_def) {
                        Some(p) => {
                            if let Some(r) = target_rows.iter().find(|r| r.path == p) {
                                related.push(r);
                            }
                        }
                        None => {
                            if let Some(r) = target_rows.iter().find(|r| r.path == t) {
                                related.push(r);
                            }
                        }
                    }
                }
                let agg = aggregate_rows(&rollup.aggregate, &related, &rollup.target_property);
                if let Some(rows) = rows_by_db.get_mut(&def.id) {
                    if let Some(row) = rows.get_mut(i) {
                        row.cells.insert(p.name.clone(), agg);
                    }
                }
            }
        }
    }

    // Pass 3: formulas (depend on relations and rollups).
    for def in &defs {
        for p in &def.properties {
            if p.kind != "formula" {
                continue;
            }
            let Some(f) = &p.formula else { continue };
            let rows_len = rows_by_db.get(&def.id).map(|r| r.len()).unwrap_or(0);
            for i in 0..rows_len {
                let cells = rows_by_db
                    .get(&def.id)
                    .and_then(|r| r.get(i))
                    .map(|r| r.cells.clone())
                    .unwrap_or_default();
                let ctx: HashMap<String, FValue> = cells
                    .iter()
                    .map(|(k, v)| (k.clone(), FValue::from_json(v)))
                    .collect();
                let result = match formula::evaluate(&f.expression, &ctx) {
                    Ok(v) => v.to_json(),
                    Err(e) => Json::String(format!("#ОШИБКА: {e}")),
                };
                if let Some(rows) = rows_by_db.get_mut(&def.id) {
                    if let Some(row) = rows.get_mut(i) {
                        row.cells.insert(p.name.clone(), result);
                    }
                }
            }
        }
    }

    let rows = rows_by_db.remove(&target_def.id).unwrap_or_default();
    Ok(DbViewData {
        database: target_def,
        rows,
    })
}

fn row_folder(def: &DatabaseDef) -> String {
    format!("databases/{}", slugify(&def.name))
}

/// Create a row (a Markdown note with frontmatter) in the database folder and index it.
pub fn create_row(
    vault: &Vault,
    index: &mut Index,
    id: &str,
    title: &str,
    props: &Map<String, Json>,
) -> Result<String> {
    let def = load_db(vault, id)?;
    let title = if title.trim().is_empty() {
        "Новая строка".to_string()
    } else {
        title.trim().to_string()
    };
    let folder = row_folder(&def);
    let base: String = title
        .chars()
        .map(|c| {
            if matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') {
                '-'
            } else {
                c
            }
        })
        .collect();
    let base = base.trim().trim_matches('.').trim().to_string();
    let base = if base.is_empty() {
        "row".to_string()
    } else {
        base.chars().take(100).collect()
    };
    let mut rel = format!("{folder}/{base}.md");
    let mut n = 2;
    while vault.resolve_for_write(&rel)?.1.exists() {
        rel = format!("{folder}/{base}-{n}.md");
        n += 1;
        if n > 999 {
            return Err(NotyError::InvalidInput(
                "не удалось подобрать имя файла строки".into(),
            ));
        }
    }
    let mut updates: Vec<(String, Option<Json>)> =
        vec![("noty_db".into(), Some(Json::String(id.to_string())))];
    for p in &def.properties {
        if p.kind == "formula" || p.kind == "rollup" {
            continue;
        }
        if let Some(v) = props.get(&p.name) {
            if !v.is_null() {
                updates.push((p.name.clone(), Some(v.clone())));
            }
        }
    }
    let base_content = format!("# {title}\n\n");
    let content = set_frontmatter_fields(&base_content, &updates)?;
    let clean = clean_rel(&vault.write_atomic(&rel, &content)?)?;
    index.index_file(vault, &clean)?;
    Ok(clean)
}

pub fn delete_row(vault: &Vault, index: &mut Index, row_path: &str) -> Result<()> {
    vault.delete_note(row_path)?;
    index.remove_path(row_path)?;
    Ok(())
}

/// Set a cell value on a row; writes frontmatter atomically, updates two-way relations.
pub fn set_cell(
    vault: &Vault,
    index: &mut Index,
    id: &str,
    row_path: &str,
    prop: &str,
    value: Option<Json>,
) -> Result<()> {
    let def = load_db(vault, id)?;
    let Some(pdef) = def.properties.iter().find(|p| p.name == prop).cloned() else {
        return Err(NotyError::InvalidInput(format!(
            "свойство не найдено: {prop}"
        )));
    };
    if pdef.kind == "formula" || pdef.kind == "rollup" {
        return Err(NotyError::InvalidInput(
            "вычисляемое свойство нельзя редактировать".into(),
        ));
    }
    let content = vault.read_note(row_path)?;
    let old_fm = frontmatter_json(&content);
    let old_targets = if pdef.kind == "relation" {
        raw_targets(
            old_fm
                .as_ref()
                .and_then(|f| f.get(prop))
                .unwrap_or(&Json::Null),
        )
    } else {
        Vec::new()
    };
    let new_content = set_frontmatter_fields(&content, &[(prop.to_string(), value.clone())])?;
    vault.write_atomic(row_path, &new_content)?;
    index.index_file(vault, row_path)?;

    if pdef.kind == "relation" {
        if let Some(rel) = &pdef.relation {
            if let Some(two_way) = &rel.two_way_property {
                let new_targets = raw_targets(value.as_ref().unwrap_or(&Json::Null));
                let view = load_db_view(vault, index, &rel.database)?;
                let resolve =
                    |t: &str| -> Option<String> { resolve_row_path(t, &view.rows, &view.database) };
                let old_resolved: HashSet<String> =
                    old_targets.iter().filter_map(|t| resolve(t)).collect();
                let new_resolved: HashSet<String> =
                    new_targets.iter().filter_map(|t| resolve(t)).collect();
                for removed in old_resolved.difference(&new_resolved) {
                    let Ok(tcontent) = vault.read_note(removed) else {
                        continue;
                    };
                    let tfm = frontmatter_json(&tcontent);
                    let mut rev = raw_targets(
                        tfm.as_ref()
                            .and_then(|f| f.get(two_way))
                            .unwrap_or(&Json::Null),
                    );
                    let before = rev.len();
                    rev.retain(|x| {
                        x != row_path
                            && crate::index::normalize_target(x)
                                != crate::index::normalize_target(row_path)
                    });
                    if rev.len() != before {
                        let updated = set_frontmatter_fields(
                            &tcontent,
                            &[(two_way.clone(), Some(json!(rev)))],
                        )?;
                        vault.write_atomic(removed, &updated)?;
                        let _ = index.index_file(vault, removed);
                    }
                }
                for added in new_resolved.difference(&old_resolved) {
                    let Ok(tcontent) = vault.read_note(added) else {
                        continue;
                    };
                    let tfm = frontmatter_json(&tcontent);
                    let mut rev = raw_targets(
                        tfm.as_ref()
                            .and_then(|f| f.get(two_way))
                            .unwrap_or(&Json::Null),
                    );
                    if !rev.iter().any(|x| x == row_path) {
                        rev.push(row_path.to_string());
                        let updated = set_frontmatter_fields(
                            &tcontent,
                            &[(two_way.clone(), Some(json!(rev)))],
                        )?;
                        vault.write_atomic(added, &updated)?;
                        let _ = index.index_file(vault, added);
                    }
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    fn setup() -> (tempfile::TempDir, Vault, Index) {
        let dir = tempdir().unwrap();
        let vault = Vault::open(dir.path()).unwrap();
        let index = Index::open_in_memory().unwrap();
        (dir, vault, index)
    }

    #[test]
    fn create_db_has_six_views_and_default_props() {
        let (_d, vault, _idx) = setup();
        let db = create_db(&vault, "Задачи").unwrap();
        assert_eq!(db.views.len(), 6);
        let types: Vec<&str> = db.views.iter().map(|v| v.view_type.as_str()).collect();
        for t in ["table", "board", "calendar", "list", "gallery", "timeline"] {
            assert!(types.contains(&t), "missing view {t}");
        }
        assert!(db.properties.iter().any(|p| p.kind == "formula"));
        assert!(create_db(&vault, "задачи").is_err());
        assert_eq!(list_databases(&vault).unwrap().len(), 1);
    }

    #[test]
    fn create_row_and_set_cells_with_formula() {
        let (_d, vault, mut index) = setup();
        let db = create_db(&vault, "Задачи").unwrap();
        let mut props = Map::new();
        props.insert("Статус".into(), json!("К выполнению"));
        props.insert("Приоритет".into(), json!("Высокий"));
        props.insert("Срок".into(), json!("2026-12-31"));
        let path = create_row(&vault, &mut index, &db.id, "Подготовить релиз", &props).unwrap();
        assert_eq!(path, "databases/задачи/Подготовить релиз.md");
        let view = load_db_view(&vault, &index, &db.id).unwrap();
        assert_eq!(view.rows.len(), 1);
        let row = &view.rows[0];
        assert_eq!(row.title, "Подготовить релиз");
        assert_eq!(row.cells["Статус"], json!("К выполнению"));
        assert_eq!(row.cells["Сводка"], json!("К выполнению · 2026-12-31"));

        set_cell(
            &vault,
            &mut index,
            &db.id,
            &path,
            "Статус",
            Some(json!("Готово")),
        )
        .unwrap();
        let view = load_db_view(&vault, &index, &db.id).unwrap();
        assert_eq!(view.rows[0].cells["Статус"], json!("Готово"));
        assert_eq!(view.rows[0].cells["Сводка"], json!("Готово · 2026-12-31"));
        // formula is read-only
        assert!(set_cell(
            &vault,
            &mut index,
            &db.id,
            &path,
            "Сводка",
            Some(json!("x"))
        )
        .is_err());
        // source of truth is the markdown file
        let raw = vault.read_note(&path).unwrap();
        assert!(raw.contains("noty_db:"));
        assert!(raw.contains("Статус: Готово"));
    }

    #[test]
    fn relation_two_way_and_rollup() {
        let (_d, vault, mut index) = setup();
        let mut projects = DatabaseDef {
            id: "projects".into(),
            name: "Проекты".into(),
            properties: vec![
                PropertyDef {
                    name: "Задачи".into(),
                    kind: "relation".into(),
                    options: vec![],
                    relation: Some(RelationDef {
                        database: "tasks".into(),
                        two_way_property: Some("Проект".into()),
                    }),
                    rollup: None,
                    formula: None,
                },
                PropertyDef {
                    name: "Всего задач".into(),
                    kind: "rollup".into(),
                    options: vec![],
                    relation: None,
                    rollup: Some(RollupDef {
                        relation_property: "Задачи".into(),
                        target_property: "Статус".into(),
                        aggregate: "count_all".into(),
                    }),
                    formula: None,
                },
                PropertyDef {
                    name: "Готово задач".into(),
                    kind: "rollup".into(),
                    options: vec![],
                    relation: None,
                    rollup: Some(RollupDef {
                        relation_property: "Задачи".into(),
                        target_property: "Статус".into(),
                        aggregate: "show_unique".into(),
                    }),
                    formula: None,
                },
            ],
            views: vec![],
        };
        let tasks = DatabaseDef {
            id: "tasks".into(),
            name: "Задачи".into(),
            properties: vec![
                PropertyDef {
                    name: "Статус".into(),
                    kind: "select".into(),
                    options: vec!["Todo".into(), "Done".into()],
                    relation: None,
                    rollup: None,
                    formula: None,
                },
                PropertyDef {
                    name: "Проект".into(),
                    kind: "relation".into(),
                    options: vec![],
                    relation: Some(RelationDef {
                        database: "projects".into(),
                        two_way_property: Some("Задачи".into()),
                    }),
                    rollup: None,
                    formula: None,
                },
            ],
            views: vec![],
        };
        save_db(&vault, &projects).unwrap();
        save_db(&vault, &tasks).unwrap();
        projects.properties.push(PropertyDef {
            name: "Формула".into(),
            kind: "formula".into(),
            options: vec![],
            relation: None,
            rollup: None,
            formula: Some(FormulaDef {
                expression: "concat(prop(\"Всего задач\"), \" задач\")".into(),
            }),
        });
        save_db(&vault, &projects).unwrap();

        let p1 = create_row(&vault, &mut index, "projects", "Проект А", &Map::new()).unwrap();
        let t1 = create_row(&vault, &mut index, "tasks", "Задача 1", &Map::new()).unwrap();
        let t2 = create_row(&vault, &mut index, "tasks", "Задача 2", &Map::new()).unwrap();
        set_cell(
            &vault,
            &mut index,
            "tasks",
            &t1,
            "Статус",
            Some(json!("Todo")),
        )
        .unwrap();
        set_cell(
            &vault,
            &mut index,
            "tasks",
            &t2,
            "Статус",
            Some(json!("Done")),
        )
        .unwrap();
        set_cell(
            &vault,
            &mut index,
            "tasks",
            &t1,
            "Проект",
            Some(json!([p1])),
        )
        .unwrap();
        set_cell(
            &vault,
            &mut index,
            "tasks",
            &t2,
            "Проект",
            Some(json!([p1])),
        )
        .unwrap();

        // two-way updated the project note
        let project_raw = vault.read_note(&p1).unwrap();
        assert!(project_raw.contains(&t1) && project_raw.contains(&t2));

        let pv = load_db_view(&vault, &index, "projects").unwrap();
        let row = &pv.rows[0];
        assert_eq!(row.cells["Всего задач"], json!(2));
        let uniq = row.cells["Готово задач"].as_array().unwrap();
        assert_eq!(uniq.len(), 2);
        assert_eq!(row.cells["Формула"], json!("2 задач"));

        // removing relation updates rollup and the reverse side
        set_cell(&vault, &mut index, "tasks", &t2, "Проект", Some(json!([]))).unwrap();
        let pv = load_db_view(&vault, &index, "projects").unwrap();
        assert_eq!(pv.rows[0].cells["Всего задач"], json!(1));
        assert!(!vault.read_note(&p1).unwrap().contains(&format!("- {t2}")));
    }

    #[test]
    fn rollup_over_rollup_is_not_supported_but_validation_catches_unknown_types() {
        let (_d, vault, _idx) = setup();
        let db = create_db(&vault, "Задачи").unwrap();
        let bad_type = PropertyDef {
            name: "X".into(),
            kind: "weird".into(),
            options: vec![],
            relation: None,
            rollup: None,
            formula: None,
        };
        assert!(add_property(&vault, &db.id, bad_type).is_err());
        let bad_formula = PropertyDef {
            name: "Y".into(),
            kind: "formula".into(),
            options: vec![],
            relation: None,
            rollup: None,
            formula: None,
        };
        assert!(add_property(&vault, &db.id, bad_formula).is_err());
        let ok = PropertyDef {
            name: "Оценка".into(),
            kind: "number".into(),
            options: vec![],
            relation: None,
            rollup: None,
            formula: None,
        };
        let updated = add_property(&vault, &db.id, ok).unwrap();
        assert!(updated.properties.iter().any(|p| p.name == "Оценка"));
        assert!(add_property(
            &vault,
            &db.id,
            PropertyDef {
                name: "оценка".into(),
                kind: "text".into(),
                options: vec![],
                relation: None,
                rollup: None,
                formula: None
            }
        )
        .is_err());
    }

    #[test]
    fn aggregates_math() {
        let mk = |v: Json| Row {
            path: "r".into(),
            title: "r".into(),
            cells: Map::from_iter([("n".to_string(), v)]),
        };
        let rows = [
            mk(json!(2)),
            mk(json!(4)),
            mk(json!(6)),
            mk(Json::Null),
            mk(json!("8")),
        ];
        let refs: Vec<&Row> = rows.iter().collect();
        assert_eq!(aggregate_rows("count_all", &refs, "n"), json!(5));
        assert_eq!(aggregate_rows("count_values", &refs, "n"), json!(4));
        assert_eq!(aggregate_rows("sum", &refs, "n"), json!(20));
        assert_eq!(aggregate_rows("average", &refs, "n"), json!(5));
        assert_eq!(aggregate_rows("min", &refs, "n"), json!(2));
        assert_eq!(aggregate_rows("max", &refs, "n"), json!(8));
        assert_eq!(aggregate_rows("range", &refs, "n"), json!(6));
        assert_eq!(aggregate_rows("median", &refs, "n"), json!(5));
        assert_eq!(aggregate_rows("percent_empty", &refs, "n"), json!(20));
    }

    #[test]
    fn row_folder_is_safe_and_unique() {
        let (_d, vault, mut index) = setup();
        let db = create_db(&vault, "My / Weird: DB").unwrap();
        let p1 = create_row(&vault, &mut index, &db.id, "A/B", &Map::new()).unwrap();
        let p2 = create_row(&vault, &mut index, &db.id, "A/B", &Map::new()).unwrap();
        assert!(p1.starts_with("databases/my-weird-db/"));
        assert_ne!(p1, p2);
        assert!(p1.contains("A-B"));
    }
}
