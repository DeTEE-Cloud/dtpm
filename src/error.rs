use std::error::Error;
use std::fmt;

#[derive(Debug)]
pub enum ManagerError {
    IoError(std::io::Error),
    Config(String),
    Serde(serde_yml::Error),
    Sgx(detee_sgx::SgxError),
}

impl fmt::Display for ManagerError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            ManagerError::IoError(e) => write!(f, "IO error: {}", e),
            ManagerError::Config(e) => write!(f, "ConfigError error: {}", e),
            ManagerError::Serde(e) => write!(f, "Serde error: {}", e),
            ManagerError::Sgx(e) => write!(f, "Sgx error: {}", e),
        }
    }
}

impl Error for ManagerError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            ManagerError::IoError(e) => Some(e),
            ManagerError::Serde(e) => Some(e),
            ManagerError::Sgx(e) => Some(e),
            _ => None,
        }
    }
}

impl From<std::io::Error> for ManagerError {
    fn from(e: std::io::Error) -> Self {
        ManagerError::IoError(e)
    }
}

impl From<serde_yml::Error> for ManagerError {
    fn from(e: serde_yml::Error) -> Self {
        ManagerError::Serde(e)
    }
}

impl From<detee_sgx::SgxError> for ManagerError {
    fn from(e: detee_sgx::SgxError) -> Self {
        ManagerError::Sgx(e)
    }
}

impl From<ManagerError> for tonic::Status {
    fn from(e: ManagerError) -> Self {
        tonic::Status::internal(e.to_string())
    }
}
