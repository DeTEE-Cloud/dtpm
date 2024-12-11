use detee_shared::config::Config;
use std::sync::Arc;
use tokio::sync::Mutex;

pub mod config;
pub mod error;
pub mod manager;
mod server;

use config::DtpmExt;

const CONFIG_PATH: &str = "/host/manager_config.yaml";

#[tokio::main]
async fn main() {
    env_logger::init_from_env(env_logger::Env::default().default_filter_or("info"));
    println!("Detee manager running");

    let manager = Arc::new(Mutex::new(manager::ProcessManager::default()));

    match Config::read_and_unseal_config() {
        Ok(config) => {
            println!("unsealed config");
            let _ = config.load_to_enclave();
            let mut mgr = manager.lock().await;
            mgr.set_config(config);
            let _ = mgr.spawn_processes();
        }
        Err(e) => {
            println!("Error loading config: {:?}", e);
            println!("Waiting for config to spawn enclave");
        }
    };

    server::ManagerServer::init(manager).start().await.unwrap();
}
