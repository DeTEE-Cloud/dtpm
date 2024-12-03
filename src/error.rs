use std::error::Error;
use std::fmt;

#[derive(Debug)]
pub enum ManagerError {
    IoError(std::io::Error),
    SerdeError(serde_yml::Error),
}

impl fmt::Display for ManagerError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            ManagerError::IoError(e) => write!(f, "IO error: {}", e),
            ManagerError::SerdeError(e) => write!(f, "Serde error: {}", e),
        }
    }
}

impl Error for ManagerError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            ManagerError::IoError(e) => Some(e),
            ManagerError::SerdeError(e) => Some(e),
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
        ManagerError::SerdeError(e)
    }
}
