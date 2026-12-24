use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

pub(crate) fn timestamp() -> String {
    chrono::Local::now()
        .format("%Y-%m-%dT%H:%M:%S%.6f")
        .to_string()
}

/// Write beside the destination, so interruption cannot truncate the previous version.
pub fn atomic_write(path: &Path, data: &[u8]) -> Result<()> {
    use io::Write;
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(dir)?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    tmp.write_all(data)?;
    tmp.as_file().sync_all()?;
    tmp.persist(path)?;
    Ok(())
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Message {
    pub role: String,
    pub content: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub timestamp: String,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}
impl Message {
    pub fn new(role: impl Into<String>, content: impl Into<String>) -> Self {
        Self {
            role: role.into(),
            content: content.into(),
            timestamp: timestamp(),
            extra: Map::new(),
        }
    }
    pub fn api(&self) -> Value {
        json!({"role":self.role,"content":self.content})
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ChatSession {
    pub session_id: String,
    pub messages: Vec<Message>,
    pub created_at: String,
    pub updated_at: String,
    #[serde(default)]
    pub metadata: Map<String, Value>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}
impl Default for ChatSession {
    fn default() -> Self {
        Self::new(chrono::Local::now().format("%Y%m%d_%H%M%S_%9f").to_string())
    }
}
impl ChatSession {
    pub fn new(id: impl Into<String>) -> Self {
        let now = timestamp();
        Self {
            session_id: id.into(),
            messages: Vec::new(),
            created_at: now.clone(),
            updated_at: now,
            metadata: Map::new(),
            extra: Map::new(),
        }
    }
    pub fn add_message(&mut self, role: &str, content: impl Into<String>) -> &mut Message {
        let msg = Message::new(role, content);
        self.updated_at = msg.timestamp.clone();
        self.messages.push(msg);
        self.messages.last_mut().unwrap()
    }
    pub fn get_messages(&self) -> Vec<Value> {
        self.messages.iter().map(Message::api).collect()
    }
    pub fn export_markdown(&self) -> String {
        let created = self
            .created_at
            .get(..19)
            .unwrap_or(&self.created_at)
            .replace('T', " ");
        let mut out = format!(
            "# Chat Session: {}\n\n**Created**: {created}\n**Messages**: {}\n\n---\n",
            self.session_id,
            self.messages.len()
        );
        for msg in &self.messages {
            let role = if msg.role == "user" {
                "👤 User"
            } else {
                "🤖 LLM"
            };
            let time = msg
                .timestamp
                .get(11..19)
                .map(|t| format!(" [{t}]"))
                .unwrap_or_default();
            out.push_str(&format!("\n## {role}{time}\n\n{}\n", msg.content));
        }
        out
    }
}
#[derive(Debug, Serialize, Deserialize)]
pub struct SessionInfo {
    pub id: String,
    pub messages: usize,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Clone)]
pub struct SessionManager {
    pub base_dir: PathBuf,
}
impl SessionManager {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self {
            base_dir: dir.into(),
        }
    }
    fn path(&self, id: &str, ext: &str) -> Result<PathBuf> {
        ensure!(
            !id.trim().is_empty()
                && !id.contains(['/', '\\', '\0', ':'])
                && !matches!(id, "." | ".."),
            "Invalid session ID"
        );
        Ok(self.base_dir.join(format!("{id}.{ext}")))
    }
    pub fn save(&self, session: &ChatSession) -> Result<PathBuf> {
        let path = self.path(&session.session_id, "json")?;
        atomic_write(&path, &serde_json::to_vec_pretty(session)?)?;
        Ok(path)
    }
    pub fn load(&self, id: &str) -> Result<Option<ChatSession>> {
        let path = self.path(id, "json")?;
        if !path.try_exists()? {
            return Ok(None);
        }
        ensure!(!path.is_symlink(), "Refusing to load a symlink");
        let session: ChatSession = serde_json::from_slice(&fs::read(path)?)?;
        ensure!(session.session_id == id, "Session ID mismatch");
        Ok(Some(session))
    }
    pub fn list_sessions(&self, limit: Option<usize>) -> Result<Vec<SessionInfo>> {
        let mut items = vec![];
        if !self.base_dir.try_exists()? {
            return Ok(items);
        }
        for entry in fs::read_dir(&self.base_dir)? {
            let name = entry?.file_name();
            if let Some(id) = name.to_str().and_then(|s| s.strip_suffix(".json"))
                && let Ok(Some(s)) = self.load(id)
            {
                items.push(SessionInfo {
                    id: s.session_id,
                    messages: s.messages.len(),
                    created_at: s.created_at,
                    updated_at: s.updated_at,
                });
            }
        }
        items.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
        if let Some(n) = limit {
            items.truncate(n)
        }
        Ok(items)
    }
    pub fn delete(&self, id: &str) -> Result<bool> {
        match fs::remove_file(self.path(id, "json")?) {
            Ok(()) => Ok(true),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(e.into()),
        }
    }
    pub fn export_markdown(&self, id: &str) -> Result<Option<PathBuf>> {
        let Some(s) = self.load(id)? else {
            return Ok(None);
        };
        let path = self.path(id, "md")?;
        atomic_write(&path, s.export_markdown().as_bytes())?;
        Ok(Some(path))
    }
}
