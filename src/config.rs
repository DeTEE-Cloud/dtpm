use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
use detee_sgx::prelude::*;
use serde::{Deserialize, Serialize};

use crate::{error::ManagerError, manager::ProcessManager, CONFIG_PATH};

#[derive(Clone, Serialize, Deserialize, prost::Oneof)]
pub enum FileContent {
    #[serde(rename = "path")]
    #[prost(string, tag = "2")]
    Path(String),
    #[serde(rename = "data")]
    #[prost(string, tag = "3")]
    Data(String),
}

impl Default for FileContent {
    fn default() -> Self {
        FileContent::Data("".to_string())
    }
}

#[derive(Clone, Serialize, Deserialize, prost::Message)]
pub struct FileEntry {
    #[prost(string, tag = "1")]
    pub path: String,
    #[prost(oneof = "FileContent", tags = "2, 3")]
    pub content: Option<FileContent>,
}

#[derive(Clone, Serialize, Deserialize, prost::Message)]
pub struct EnvironmentEntry {
    #[prost(string, tag = "1")]
    pub name: String,
    #[prost(string, tag = "2")]
    pub value: String,
}

#[derive(Clone, Serialize, Deserialize, prost::Message)]
pub struct ChildProcess {
    #[prost(string, tag = "1")]
    pub path: String,
    #[prost(string, tag = "2")]
    pub arguments: String,
}

#[derive(Clone, Serialize, Deserialize, prost::Message)]
pub struct Config {
    #[prost(message, repeated, tag = "1")]
    pub filesystem: Vec<FileEntry>,
    #[prost(message, repeated, tag = "2")]
    pub environment: Vec<EnvironmentEntry>,
    #[prost(message, repeated, tag = "3")]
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
                    content: Some(FileContent::Data("foo".to_string())),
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
            .any(|fs_entry| matches!(fs_entry.content, Some(FileContent::Path(_))))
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
            if let Some(FileContent::Data(data)) = &entry.content {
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
