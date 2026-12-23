use serde::Serialize;

#[derive(Debug, thiserror::Error)]
pub enum NotyError {
    #[error("ошибка ввода-вывода: {0}")]
    Io(#[from] std::io::Error),
    #[error("ошибка базы данных: {0}")]
    Db(#[from] rusqlite::Error),
    #[error("ошибка YAML: {0}")]
    Yaml(#[from] serde_yaml::Error),
    #[error("ошибка JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("ошибка ZIP: {0}")]
    Zip(#[from] zip::result::ZipError),
    #[error("ошибка CSV: {0}")]
    Csv(#[from] csv::Error),
    #[error("путь вне хранилища: {0}")]
    Path(String),
    #[error("некорректные данные: {0}")]
    InvalidInput(String),
    #[error("не найдено: {0}")]
    NotFound(String),
    #[error("ошибка формулы: {0}")]
    Formula(String),
    #[error("ошибка AI: {0}")]
    Ai(String),
    #[error("ошибка плагина: {0}")]
    Plugin(String),
    #[error("{0}")]
    Other(String),
}

pub type Result<T> = std::result::Result<T, NotyError>;

#[derive(Debug, Serialize)]
pub struct ErrorPayload {
    pub message: String,
}

impl serde::Serialize for NotyError {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}
