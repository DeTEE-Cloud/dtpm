use detee_shared::config::Config;
use manager::MyChildProcesses;
use std::sync::Arc;
use tokio::sync::{mpsc, Mutex};

pub mod config;
pub mod error;
pub mod manager;
pub mod manager_utils;
mod server;

use config::DtpmExt;

const CONFIG_PATH: &str = "/host/manager_config.yaml";

#[tokio::main]
async fn main() {
    env_logger::init_from_env(env_logger::Env::default().default_filter_or("info"));
    println!("Detee manager running");

    let manager = Arc::new(Mutex::new(manager::ProcessManager::default()));
    let _ = manager.lock().await.measure_initial_disk_usage().await;

    match Config::read_and_unseal_config() {
        Ok(config) => {
            println!("unsealed config");
            let _ = config.load_to_enclave();
            let mut mgr = manager.lock().await;
            let mgr_clone = Arc::clone(&manager);
            tokio::spawn(async move {
                log::info!("spawning monitor manager");
                // TODO: fix this deadlock
                let _ = mgr_clone.lock().await.monitor_manager().await;
            });
            mgr.set_config(config);
            let _ = mgr.spawn_processes().await;
            let env = mgr.env_vars.clone();
            let child_process = Arc::clone(&mgr.child_processes);

            let (tx, rx) = mpsc::channel(9);
            mgr.kill_channel = Some(tx);

            let _tokio_monitor_handle = tokio::spawn(async move {
                let mut child = child_process.write().await;
                MyChildProcesses::monitor_processes(&mut child, &env, rx).await;
                log::info!("Monitor process exiting");
                drop(child);
                log::info!("child dropped");
            });
        }

        Err(e) => {
            println!("Error loading config: {:?}", e);
            println!("Waiting for config to spawn enclave");
        }
    };

    server::ManagerServer::init(manager).start().await.unwrap();
}
