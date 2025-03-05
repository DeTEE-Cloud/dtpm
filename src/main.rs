use detee_shared::sgx::types::dtpm::DtpmConfig;
use manager::ChildProcesses;
use std::sync::Arc;
use tokio::sync::{mpsc, RwLock};

pub mod config;
pub mod error;
pub mod manager;
pub mod monitor;
pub mod monitor_utils;
pub mod server;

use crate::manager::ProcessManager;

use config::DtpmExt;

const CONFIG_PATH: &str = "/host/manager_config.yaml";

#[tokio::main]
async fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info"))
        .filter_module("dtpm", log::LevelFilter::Trace)
        .init();
    println!("Detee manager running");

    let manager = Arc::new(RwLock::new(ProcessManager::default()));
    let _ = manager.write().await.measure_initial_disk_usage().await;

    // monitoring resource usage in background
    let mgr_clone = Arc::clone(&manager);
    tokio::spawn(async move {
        log::info!("spawning monitor manager");
        let _ = ProcessManager::monitor_manager(mgr_clone).await;
    });

    match DtpmConfig::read_and_unseal_config() {
        Ok(config) => {
            println!("unsealed config");
            let _ = config.load_to_enclave();
            let mut mgr = manager.write().await;
            mgr.set_config(config);
            let _ = mgr.spawn_processes().await;
            let env = mgr.env_vars.clone();
            let child_process = Arc::clone(&mgr.child_processes);

            let (tx, rx) = mpsc::channel(9);
            mgr.kill_channel = Some(tx);

            tokio::spawn(async move {
                log::info!("spawing restart process monitor");
                ChildProcesses::monitor_processes(child_process, &env, rx).await;
            });
        }

        Err(e) => {
            println!("Error loading config: {:?}", e);
            println!("Waiting for config to spawn enclave");
        }
    };

    server::ManagerServer::init(manager).start().await.unwrap();
}
