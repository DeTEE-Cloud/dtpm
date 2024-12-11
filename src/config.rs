use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
use detee_sgx::prelude::*;

use detee_shared::config::{Config, FileContent};

use crate::{error::ManagerError, CONFIG_PATH};

pub trait DtpmExt: Sized {
    fn validate_config_and_save(&self) -> Result<(), ManagerError>;
    fn read_and_unseal_config() -> Result<Self, ManagerError>;
    fn load_to_enclave(&self) -> Result<(), ManagerError>;
}
impl DtpmExt for Config {
    /// validating the config fs is only have base64 encoded data
    fn validate_config_and_save(&self) -> Result<(), ManagerError> {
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

    // read the sealed config from /host
    fn read_and_unseal_config() -> Result<Self, ManagerError> {
        let sealed_content = std::fs::read(CONFIG_PATH)?;
        let config_bytes =
            SealingConfig::with_policy(SealingKeyPolicy::MrSigner)?.un_seal_data(sealed_content)?;
        Ok(serde_yml::from_slice(&config_bytes)?)
    }

    // loading the program into the enclave
    fn load_to_enclave(&self) -> Result<(), ManagerError> {
        log::info!("Loading config to enclave");
        for entry in &self.filesystem {
            if let Some(FileContent::Data(data)) = &entry.content {
                let data = BASE64.decode(data).map_err(|e| {
                    ManagerError::Config(format!("Error decoding base64 data: {:?}", e))
                })?;
                log::info!("Writing to {:?}", entry.path);
                std::fs::write(&entry.path, &data)?;
            }
        }
        Ok(())
    }
}
