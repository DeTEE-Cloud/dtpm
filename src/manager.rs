use std::{
    collections::HashMap,
    os::unix::fs::PermissionsExt,
    process::{Child, Command},
    sync::Arc,
    time::Duration,
};

use detee_shared::config::{Config, RestartPolicyType};
use tokio::sync::Mutex;

#[derive(Debug, Default)]
pub struct MyProcess {
    process: Option<Child>,
    path: String,
    arguments: Vec<String>,
    exit_code: Option<i32>,
    restarts: u32,
    restart_limit: u32,
    restart_delay: u32,
    restart_always_or_non_zero_exit: bool,
}

#[derive(Debug, Default)]
pub struct MyChildProcesses(Vec<MyProcess>);

#[derive(Debug, Default)]
pub struct ProcessManager {
    pub manager_config: Option<Config>,
    pub child_processes: Arc<Mutex<MyChildProcesses>>,
    pub env_vars: HashMap<String, String>,
    pub monitor_handle: Option<tokio::task::JoinHandle<()>>,
    pub kill_channel: Option<tokio::sync::mpsc::Sender<()>>,
    // metrics
    // logs
    // uptime
}

impl ProcessManager {
    pub fn set_config(&mut self, mgr_config: Config) {
        self.manager_config.replace(mgr_config);
    }

    pub async fn spawn_processes(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        if let Some(conf) = self.manager_config.as_ref() {
            log::info!("Starting to Spawn child processes");
            let env_vars: HashMap<_, _> = conf
                .environment
                .iter()
                .map(|env| (env.name.to_string(), env.value.to_string()))
                .collect();
            self.env_vars = env_vars.clone();

            let my_processes = conf
                .child_processes
                .iter()
                .map(|ele| {
                    log::trace!("setting executable permission: {:?}", &ele);
                    let _ =
                        std::fs::set_permissions(&ele.path, std::fs::Permissions::from_mode(0o755));

                    let mut process = MyProcess {
                        process: None,
                        path: ele.path.clone(),
                        arguments: ele.arguments.clone(),
                        restart_delay: ele.restart.unwrap_or_default().delay_seconds,
                        restart_limit: ele.restart.unwrap_or_default().max_retries,
                        restart_always_or_non_zero_exit: ele.restart.as_ref().map_or(false, |r| {
                            matches!(r.policy, Some(RestartPolicyType::Always(_)))
                        }),
                        ..Default::default()
                    };

                    log::trace!("process preparing to spawn: {:?}", &process);
                    if let Err(e) = Self::spawn_process(&mut process, &env_vars) {
                        log::error!("Failed to spawn process: {:?}", e);
                    }
                    process
                })
                .collect::<Vec<MyProcess>>();

            self.child_processes = Arc::new(Mutex::new(MyChildProcesses(my_processes)));
        }
        Ok(())
    }

    fn spawn_process(
        process: &mut MyProcess,
        env_vars: &HashMap<String, String>,
    ) -> Result<(), Box<dyn std::error::Error>> {
        log::trace!("spawning process: {}", &process.path);
        match Command::new(&process.path)
            .args(&process.arguments)
            .envs(env_vars.clone())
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
        let mut child_lock = self.child_processes.lock().await;
        log::trace!("got the lock on child_processes mutex: {:?}", &child_lock);
        for child in child_lock.0.iter_mut() {
            log::info!("Killing process: {:?}", child.path);
            if let Some(child_process) = child.process.as_mut() {
                if let Err(e) = child_process.kill() {
                    log::error!("Error killing process: {:?}", e);
                }
            }
        }
    }
}

impl MyChildProcesses {
    pub async fn monitor_processes(
        &mut self,
        env_vars: &HashMap<String, String>,
        mut rx: tokio::sync::mpsc::Receiver<()>,
    ) {
        log::info!("Starting to Monitor child processes");
        loop {
            tokio::select! {
                _ = self.monitor_internal(env_vars) => {
                    log::trace!("inside monitor_internal select arm");
                },
                _ = rx.recv() => {
                    log::info!("Received kill signal. Killing all child processes");
                    break;
                }
            }
        }
        log::info!("Exiting monitor_processes loop");
    }

    async fn monitor_internal(&mut self, env_vars: &HashMap<String, String>) {
        let mut restart_actions = Vec::new();
        for (index, process) in self.0.iter_mut().enumerate() {
            // restart policy not set
            if process.restart_limit == 0 {
                log::info!("Restart policy not set for process: {:?}", process.path);
                log::trace!("Restart policy not set for process: {:?}", process.path);
                continue;
            } else if !process.restart_always_or_non_zero_exit
                && process.exit_code.is_some_and(|code| code == 0)
            // && !process.exit_code.is_none_or(|code| code != 0)
            // && !process.exit_code.is_some_and(|code| code == 0)
            {
                // for restart policy on_non_zero_exit
                log::info!(
                    "skiping restart for process: {:?}, status: {:?}",
                    process.path,
                    process.exit_code
                );

                continue;
            }

            if process.restarts > process.restart_limit {
                log::info!(
                    "Process {:?} exceeded restart limit. Will not restart, status: {:?}",
                    process.path,
                    process.exit_code
                );
                continue;
            } else if let Some(child) = process.process.as_mut() {
                match child.try_wait() {
                    Ok(Some(status)) => {
                        process.exit_code = status.code();
                        if process.restart_always_or_non_zero_exit {
                            log::info!(
                                "Process {:?} exited with status: {:?}",
                                process.path,
                                status
                            );
                        }
                        restart_actions.push((index, Some(status)));
                    }
                    Ok(None) => {
                        // Process is still running
                        log::trace!("Process {:?} still running", process.path);
                    }
                    Err(e) => {
                        log::error!("Error monitoring process: {:?}", e);
                    }
                }
            } else {
                log::info!("child process not found, scheduling restart");
                // maybe panicked while spawning
                restart_actions.push((index, None));
            }
        }

        for (index, status) in restart_actions {
            let process = &mut self.0[index];
            if process.restarts < process.restart_limit {
                process.restarts += 1;
                log::info!(
                    "Restarting process {:?}. Attempt {}/{}",
                    process.path,
                    process.restarts,
                    process.restart_limit
                );
                // TODO: fix me: if user delayes more on 1 child, it will effect all other child on this implementation
                //               also it will effect monitoring of all child process on each second
                log::info!(
                    "Restarting process after delay: {:?}",
                    process.restart_delay
                );
                tokio::time::sleep(Duration::from_secs(process.restart_delay.into())).await;
                if let Err(e) = ProcessManager::spawn_process(process, env_vars) {
                    log::error!("Failed to restart process: {:?}", e);
                }
            } else if !status.is_some_and(|data| data.success()) {
                log::info!(
                    "Process {:?} exceeded restart limit. Will not restart.",
                    process.path
                );
            } else {
                log::info!(
                    "Process {:?} exited with status: {:?}",
                    process.path,
                    status
                );
            }
        }

        // thread::sleep(Duration::from_secs(1));
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
}
