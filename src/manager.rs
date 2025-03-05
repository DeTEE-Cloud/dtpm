use anyhow::Result;
use derive_more::derive::{Add, AddAssign as AddAssignDerive};
use std::{
    collections::HashMap,
    os::unix::fs::PermissionsExt,
    process::{Child, Command},
    sync::Arc,
};
use tokio::sync::RwLock;

use detee_shared::sgx::types::dtpm::{DtpmConfig, RestartPolicyType};

#[derive(Debug, Default, Clone, Copy, Add, AddAssignDerive)]
pub struct Resource {
    pub cpu_time: f64,
    pub memory_usage: u64,
    pub disk_usage: u64,
    pub current_disk_usage: u64,
    pub network_rx: u64,
    pub network_tx: u64,
}

#[derive(Debug, Default)]
pub struct DtpmChild {
    pub process: Option<Child>,
    pub path: String,
    pub arguments: Vec<String>,
    pub exit_code: Option<i32>,
    pub restarts: u32,
    pub restart_limit: u32,
    pub restart_delay: u32,
    pub restart_always_or_non_zero_exit: bool,
}

#[derive(Debug, Default)]
pub struct ChildProcesses(pub Vec<RwLock<DtpmChild>>);

#[derive(Debug, Default)]
pub struct ProcessManager {
    pub manager_config: Option<DtpmConfig>,
    pub child_processes: Arc<ChildProcesses>,
    pub env_vars: HashMap<String, String>,
    pub total_consumed_resources: Resource,
    pub initial_disk_usage: u64, // seal and save it on start
    pub kill_channel: Option<tokio::sync::mpsc::Sender<()>>,
}

impl ProcessManager {
    pub fn set_config(&mut self, mgr_config: DtpmConfig) {
        self.manager_config.replace(mgr_config);
    }

    pub async fn spawn_processes(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        if let Some(conf) = self.manager_config.as_ref() {
            log::info!("Starting to Spawn child processes");
            let env_vars: HashMap<_, _> = conf
                .environments
                .iter()
                .map(|env| (env.name.to_string(), env.value.to_string()))
                .collect();
            self.env_vars = env_vars.clone();

            let my_processes = conf
                .child_processes
                .iter()
                .map(|child| {
                    log::trace!("setting executable permission: {:?}", &child);
                    let _ = std::fs::set_permissions(
                        &child.path,
                        std::fs::Permissions::from_mode(0o100),
                    );

                    let mut process = DtpmChild {
                        process: None,
                        path: child.path.clone(),
                        arguments: child.arguments.clone(),
                        restart_delay: child.restart.unwrap_or_default().delay_seconds,
                        restart_limit: child.restart.unwrap_or_default().max_retries,
                        restart_always_or_non_zero_exit: child.restart.as_ref().is_some_and(|r| {
                            matches!(r.policy, Some(RestartPolicyType::Always(_)))
                        }),
                        ..Default::default()
                    };

                    log::trace!("process preparing to spawn: {:?}", &process);
                    if let Err(e) = Self::spawn_process(&mut process, &env_vars) {
                        log::error!("Failed to spawn process: {:?}", e);
                    }
                    RwLock::new(process)
                })
                .collect::<Vec<RwLock<DtpmChild>>>();

            self.child_processes = Arc::new(ChildProcesses(my_processes));
        }
        Ok(())
    }

    pub fn spawn_process(
        process: &mut DtpmChild,
        env_vars: &HashMap<String, String>,
    ) -> Result<(), Box<dyn std::error::Error>> {
        log::trace!("spawning process: {}", &process.path);
        let program_name = process.path.split('/').next_back().unwrap_or(&process.path);
        // TODO: implement grpc method to get those logs
        match Command::new(&process.path)
            .args(&process.arguments)
            .envs(env_vars.clone())
            .stdout(
                std::fs::OpenOptions::new()
                    .append(true)
                    .create(true)
                    .open(format!("/host/{program_name}.out"))?,
            )
            .stderr(
                std::fs::OpenOptions::new()
                    .append(true)
                    .create(true)
                    .open(format!("/host/{program_name}.err"))
                    .unwrap(),
            )
            .spawn()
        {
            Ok(child) => {
                process.process = Some(child);
                log::info!("Successfully spawned process: {:?}", &process.path);
                Ok(())
            }
            Err(e) => {
                log::error!("Error spawning process {}: {:?}", &process.path, e);
                Err(Box::new(e))
            }
        }
    }

    pub async fn kill_all_child(&mut self) {
        log::info!("Killing all child processes");
        for child in self.child_processes.0.iter() {
            let mut child_lock = child.write().await;
            log::trace!(
                "got the lock on child process: {:?}; killing",
                &child_lock.path
            );
            if let Some(child_process) = child_lock.process.as_mut() {
                if let Err(e) = child_process.kill() {
                    log::error!("Error killing process: {:?}", e);
                }
            }
        }
    }
}
