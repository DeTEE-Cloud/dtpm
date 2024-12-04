use serde::{Deserialize, Serialize};

use crate::error::ManagerError;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum FileContent {
    #[serde(rename = "path")]
    Path(String),
    #[serde(rename = "data")]
    Data(String),
}

impl Default for FileContent {
    fn default() -> Self {
        FileContent::Data("".to_string())
    }
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct FileEntry {
    pub path: String,
    pub content: FileContent,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct EnvironmentEntry {
    pub name: String,
    pub value: String,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct ChildProcess {
    pub path: String,
    pub arguments: String,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct Config {
    pub filesystem: Vec<FileEntry>,
    pub environment: Vec<EnvironmentEntry>,
    pub child_processes: Vec<ChildProcess>,
}

impl Config {
    #[allow(dead_code)]
    pub fn from_path(path: &str) -> Result<Self, ManagerError> {
        let config_str = std::fs::read_to_string(path)?;
        Ok(serde_yml::from_str(&config_str)?)
    }

    pub fn _print_sample() {
        println!(
            "{}",
            serde_yml::to_string(&Config {
                filesystem: vec![FileEntry {
                    path: "/etc/hostname".to_string(),
                    content: FileContent::Data("foo".to_string()),
                }],
                ..Default::default()
            })
            .unwrap()
        );
    }
}
