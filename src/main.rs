use detee_shared::config::Config;
use manager::MyChildProcesses;
use std::sync::Arc;
use tokio::sync::{mpsc, Mutex};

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
            let _ = mgr.spawn_processes().await;

            let env = mgr.env_vars.clone();

            let child_process = Arc::clone(&mgr.child_processes);

            let (tx, rx) = mpsc::channel(9);
            mgr.kill_channel = Some(tx);

            let tokio_monitor_handle = tokio::spawn(async move {
                let mut child = child_process.lock().await;
                MyChildProcesses::monitor_processes(&mut child, &env, rx).await;
                log::info!("Monitor process exiting");
                drop(child);
                log::info!("child dropped");
            });

            mgr.monitor_handle = Some(tokio_monitor_handle);

            println!("Manager handle : {:?} ", mgr.monitor_handle);

            drop(mgr)
        }

        Err(e) => {
            println!("Error loading config: {:?}", e);
            println!("Waiting for config to spawn enclave");
        }
    };

    server::ManagerServer::init(manager).start().await.unwrap();
}
