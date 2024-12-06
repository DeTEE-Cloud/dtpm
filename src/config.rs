use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
use detee_sgx::prelude::*;
use serde::{Deserialize, Serialize};

use crate::{error::ManagerError, manager::ProcessManager, CONFIG_PATH};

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

    #[allow(dead_code)]
    pub fn print_sample() {
        println!(
            "{:?}",
            serde_yml::to_string(&Config {
                filesystem: vec![FileEntry {
                    path: "/etc/hostname".to_string(),
                    content: FileContent::Data("foo".to_string()),
                }],
                ..Default::default()
            })
        );
    }

    /// validating the config fs is only have base64 encoded data
    pub fn validate_config_and_save(&self) -> Result<(), ManagerError> {
        log::trace!("Validating config");
        if self
            .filesystem
            .iter()
            .any(|fs_entry| matches!(fs_entry.content, FileContent::Path(_)))
        {
            log::trace!("found path content in config");
            return Err(ManagerError::Config(
                "Config filesystem contains path content".to_string(),
            ));
        }

        log::info!("Config validated");

        // write the config to a file
        let config_bytes = serde_yml::to_string(&self)?.as_bytes().to_vec();
        let sealed_content =
            SealingConfig::with_policy(SealingKeyPolicy::MrSigner)?.seal_data(config_bytes)?;
        std::fs::write(CONFIG_PATH, sealed_content)?;
        log::info!("Config sealed and saved to {:?}", CONFIG_PATH);

        Ok(())
    }

    pub fn read_and_unseal_config() -> Result<Self, ManagerError> {
        let sealed_content = std::fs::read(CONFIG_PATH)?;
        let config_bytes =
            SealingConfig::with_policy(SealingKeyPolicy::MrSigner)?.un_seal_data(sealed_content)?;
        Ok(serde_yml::from_slice(&config_bytes)?)
    }

    pub fn load_to_enclave(&self) -> Result<(), ManagerError> {
        log::info!("Loading config to enclave");
        for entry in &self.filesystem {
            if let FileContent::Data(data) = &entry.content {
                let data = BASE64.decode(data).map_err(|e| {
                    ManagerError::Config(format!("Error decoding base64 data: {:?}", e))
                })?;
                log::trace!("Writing to {:?}", entry.path);
                std::fs::write(&entry.path, &data)?;
            }
        }
        Ok(())
    }

    pub fn spawn_child_processes(&self) -> Result<(), ManagerError> {
        log::info!("Spawning child processes");
        let paths = self
            .child_processes
            .iter()
            .map(|ele| ele.path.clone())
            .collect::<Vec<String>>();
        let mgr = ProcessManager::spawn_processes(&paths).unwrap();
        dbg!(mgr);
        Ok(())
    }
}
