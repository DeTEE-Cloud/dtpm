use serde::{Deserialize, Serialize};
use std::fs;

#[derive(Debug, Serialize, Deserialize)]
struct FileEntry {
    path: String,
    content: String,
}

#[derive(Debug, Serialize, Deserialize)]
struct EnvironmentEntry {
    name: String,
    value: String,
}

#[derive(Debug, Serialize, Deserialize)]
struct ChildProcess {
    path: String,
    arguments: String,
}

#[derive(Debug, Serialize, Deserialize)]
struct Config {
    filesystem: Vec<FileEntry>,
    environment: Vec<EnvironmentEntry>,
    child_processes: Vec<ChildProcess>,
}

fn main() {
    println!("Detee manager");

    let config_file_name = "test_config.yaml";
    let test_confi_str = fs::read_to_string(config_file_name);
    let config = serde_yml::from_str::<Config>(&test_confi_str.unwrap()).unwrap();

    println!("Config: {:#?}", config);
}
