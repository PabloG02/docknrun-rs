use std::fs;
use std::path::{Path, PathBuf};

use directories::ProjectDirs;

use crate::error::{DocknrunError, Result};
use crate::models::{AppSettings, PastInvocation};

const MAX_HISTORY_ENTRIES: usize = 300;

/// Fresh, self-contained application storage rooted in OS-standard config/data/cache
/// directories (`ProjectDirs::from("pt", "i3s", "docknrun")`).
#[derive(Debug, Clone)]
pub struct AppStorage {
    config_dir: PathBuf,
    data_dir: PathBuf,
    cache_dir: PathBuf,
}

impl AppStorage {
    pub fn open_default() -> Result<Self> {
        let dirs = ProjectDirs::from("pt", "i3s", "docknrun").ok_or_else(|| {
            DocknrunError::Other("could not determine OS application directories".to_string())
        })?;
        Self::from_dirs(
            dirs.config_dir().to_path_buf(),
            dirs.data_dir().to_path_buf(),
            dirs.cache_dir().to_path_buf(),
        )
    }

    pub fn from_dirs(config_dir: PathBuf, data_dir: PathBuf, cache_dir: PathBuf) -> Result<Self> {
        fs::create_dir_all(&config_dir)?;
        fs::create_dir_all(data_dir.join("notes"))?;
        fs::create_dir_all(&cache_dir)?;
        Ok(Self {
            config_dir,
            data_dir,
            cache_dir,
        })
    }

    pub fn settings_path(&self) -> PathBuf {
        self.config_dir.join("settings.json")
    }

    pub fn history_path(&self) -> PathBuf {
        self.data_dir.join("history.json")
    }

    pub fn cache_dir(&self) -> &Path {
        &self.cache_dir
    }

    pub fn note_path(&self, image_name: &str) -> PathBuf {
        let safe: String = image_name
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        self.data_dir.join("notes").join(format!("{safe}.md"))
    }

    pub fn load_settings(&self) -> AppSettings {
        let path = self.settings_path();
        if let Ok(raw) = fs::read_to_string(&path)
            && let Ok(parsed) = serde_json::from_str::<AppSettings>(&raw)
        {
            return parsed;
        }
        AppSettings::default()
    }

    pub fn save_settings(&self, settings: &AppSettings) -> Result<()> {
        let json = serde_json::to_string_pretty(settings)?;
        fs::write(self.settings_path(), json)?;
        Ok(())
    }

    pub fn ensure_workspace_dirs(&self, workspace_dir: &Path) -> Result<()> {
        fs::create_dir_all(workspace_dir)?;
        fs::create_dir_all(workspace_dir.join("output"))?;
        fs::create_dir_all(workspace_dir.join("test_data"))?;
        fs::create_dir_all(workspace_dir.join("test_results"))?;
        fs::create_dir_all(workspace_dir.join("scripts"))?;
        Ok(())
    }

    pub fn load_user_note(&self, image_name: &str) -> String {
        fs::read_to_string(self.note_path(image_name)).unwrap_or_default()
    }

    pub fn save_user_note(&self, image_name: &str, content: &str) -> Result<()> {
        let path = self.note_path(image_name);
        if content.trim().is_empty() {
            if path.exists() {
                let _ = fs::remove_file(path);
            }
        } else {
            fs::write(path, content)?;
        }
        Ok(())
    }

    pub fn load_history(&self) -> Vec<PastInvocation> {
        let path = self.history_path();
        if let Ok(raw) = fs::read_to_string(&path)
            && let Ok(parsed) = serde_json::from_str::<Vec<PastInvocation>>(&raw)
        {
            return parsed;
        }
        Vec::new()
    }

    pub fn record_invocation(&self, entry: PastInvocation) -> Result<Vec<PastInvocation>> {
        let mut history = self.load_history();
        history.insert(0, entry);
        history.truncate(MAX_HISTORY_ENTRIES);
        let json = serde_json::to_string_pretty(&history)?;
        fs::write(self.history_path(), json)?;
        Ok(history)
    }

    pub fn update_invocation_exit_code(&self, id: &str, exit_code: i32) -> Result<()> {
        let mut history = self.load_history();
        if let Some(item) = history.iter_mut().find(|h| h.id == id) {
            item.exit_code = Some(exit_code);
            let json = serde_json::to_string_pretty(&history)?;
            fs::write(self.history_path(), json)?;
        }
        Ok(())
    }

    pub fn write_cache_file(&self, name: &str, contents: &str) -> Result<()> {
        fs::write(self.cache_dir.join(name), contents)?;
        Ok(())
    }

    pub fn read_cache_file(&self, name: &str) -> Option<String> {
        fs::read_to_string(self.cache_dir.join(name)).ok()
    }

    pub fn clear_cache(&self) -> Result<()> {
        for entry in fs::read_dir(&self.cache_dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.is_file() {
                let _ = fs::remove_file(path);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{RunMode, ThemePreference};
    use chrono::Utc;

    #[test]
    fn persists_settings_notes_and_history() {
        let tmp = tempfile::tempdir().unwrap();
        let storage = AppStorage::from_dirs(
            tmp.path().join("cfg"),
            tmp.path().join("data"),
            tmp.path().join("cache"),
        )
        .unwrap();

        let settings = AppSettings {
            theme: ThemePreference::Light,
            metadata_owner: "PabloG02".to_string(),
            ..Default::default()
        };
        storage.save_settings(&settings).unwrap();

        let loaded = storage.load_settings();
        assert_eq!(loaded.theme, ThemePreference::Light);
        assert_eq!(loaded.metadata_owner, "PabloG02");

        storage.save_user_note("clustalomega", "Used --threads=8").unwrap();
        assert_eq!(storage.load_user_note("clustalomega"), "Used --threads=8");

        let inv = PastInvocation {
            id: "inv-1".to_string(),
            image_name: "clustalomega".to_string(),
            tag: "1.2.4".to_string(),
            mode: RunMode::Cli,
            inner_command: "clustalo -i /data/in.fa".to_string(),
            full_command: "docker run ...".to_string(),
            timestamp: Utc::now(),
            exit_code: None,
        };
        let hist = storage.record_invocation(inv).unwrap();
        assert_eq!(hist.len(), 1);

        storage.update_invocation_exit_code("inv-1", 0).unwrap();
        assert_eq!(storage.load_history()[0].exit_code, Some(0));
    }
}
