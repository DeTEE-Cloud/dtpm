use std::{
    collections::HashMap,
    os::unix::fs::PermissionsExt,
    path::Path,
    process::{Child, Command},
    sync::Arc,
    time::Duration,
};

use anyhow::{anyhow, Result};
use derive_more::derive::{Add, AddAssign as AddAssignDerive};
use detee_shared::config::{Config, RestartPolicyType};

use fs_extra::dir::get_size;
use tokio::{fs, sync::RwLock};

use crate::manager_utils::{get_cpu_time_clock, show_if_stats};

#[derive(Debug, Default, Clone, Copy, Add, AddAssignDerive)]
pub struct Resource {
    cpu_time: f64,
    memory_usage: u64,
    disk_usage: u64,
    current_disk_usage: u64,
    network_rx: u64,
    network_tx: u64,
}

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
pub struct MyChildProcesses(Vec<RwLock<MyProcess>>);

#[derive(Debug, Default)]
pub struct ProcessManager {
    pub manager_config: Option<Config>,
    pub child_processes: Arc<MyChildProcesses>,
    pub env_vars: HashMap<String, String>,
    pub total_consumed_resources: Resource,
    pub initial_disk_usage: u64, // seal and save it on start
    pub kill_channel: Option<tokio::sync::mpsc::Sender<()>>,
    // metrics
    // logs
    // uptime
}

impl ProcessManager {
    pub async fn measure_initial_disk_usage(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        log::info!("Measuring initial disk usage");

        let disk_size = compute_disk_usage()?;

        log::info!("Initial disk size: {:?}", &disk_size);

        self.initial_disk_usage = disk_size;
        Ok(())
    }

    pub async fn monitor_manager(
        mgr: Arc<RwLock<ProcessManager>>,
    ) -> Result<(), Box<dyn std::error::Error>> {
        log::info!("Starting to Monitor resource usage");
        let mut computing_resource = Resource::default();

        let (cpu_ch_tx, mut cpu_ch_rx) = tokio::sync::mpsc::channel(10);
        let (memory_ch_tx, mut memory_ch_rx) = tokio::sync::mpsc::channel(10);
        let (net_ch_tx, mut net_ch_rx) = tokio::sync::mpsc::channel(10);
        let (disk_ch_tx, mut disk_ch_rx) = tokio::sync::mpsc::channel(10);

        let (state_update_ch_tx, mut state_update_ch_rx) = tokio::sync::mpsc::channel(10);

        // cpu time
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_secs(1));
            loop {
                interval.tick().await;
                let _ = cpu_ch_tx.send(get_cpu_time_clock()).await;
            }
        });

        // memory usage
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_secs(2));
            loop {
                interval.tick().await;
                if let Ok(mem_usage) = Self::monitor_memory_usage().await {
                    let _ = memory_ch_tx.send(mem_usage).await;
                }
            }
        });

        // network usage
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_secs(1));
            loop {
                interval.tick().await;
                if let Ok(network_usage) = Self::network_resource_usage().await {
                    let _ = net_ch_tx.send(network_usage).await;
                }
            }
        });

        // disk usage
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_secs(10));
            loop {
                interval.tick().await;
                if let Ok(disk_usage) = compute_disk_usage() {
                    let _ = disk_ch_tx.send(disk_usage).await;
                }
            }
        });

        // state management
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_secs(5));
            loop {
                interval.tick().await;
                let _ = state_update_ch_tx.send(()).await;
            }
        });

        loop {
            // log::info!("inside monitor_manager loop");
            tokio::select! {
                Some(data) = cpu_ch_rx.recv() => {
                        // log::info!("inside cpu recv arm");
                        computing_resource.cpu_time = data;
                },
                Some(data) = memory_ch_rx.recv() => {
                        // log::info!("inside memory recv arm");
                        computing_resource.memory_usage = data;
                },
                Some(data) = net_ch_rx.recv() => {
                        // log::info!("inside network recv arm");
                        computing_resource.network_rx = data.0;
                        computing_resource.network_tx = data.1;
                },
                Some(data) = disk_ch_rx.recv() => {
                        // log::info!("inside disk recv arm");
                        computing_resource.current_disk_usage = data;
                },
                _ = state_update_ch_rx.recv() => {
                    let mut mgr = mgr.write().await;
                    mgr.total_consumed_resources.cpu_time = computing_resource.cpu_time;
                    mgr.total_consumed_resources.memory_usage = computing_resource.memory_usage;
                    mgr.total_consumed_resources.network_rx = computing_resource.network_rx;
                    mgr.total_consumed_resources.network_tx = computing_resource.network_tx;
                    mgr.total_consumed_resources.current_disk_usage = computing_resource.current_disk_usage;
                    mgr.total_consumed_resources.disk_usage = mgr.total_consumed_resources.current_disk_usage - mgr.initial_disk_usage

                }


            };
        }
    }

    async fn network_resource_usage() -> Result<(u64, u64)> {
        let mut usage: Option<(u64, u64)> = None;
        let interfaces = pnet::datalink::interfaces();
        let iface = interfaces
            .iter()
            .find(|iface| iface.is_up() && !iface.is_loopback() && !iface.ips.is_empty());
        if let Some(iface) = iface {
            let usage_returned = show_if_stats(&iface.name).await?;
            usage = Some(usage_returned);
        };

        tokio::time::sleep(Duration::from_secs(1)).await;
        if let Some((rx_bytes, tx_bytes)) = usage {
            Ok((rx_bytes, tx_bytes))
        } else {
            Err(anyhow!("Interface Not found"))
        }
    }

    async fn monitor_memory_usage() -> Result<u64> {
        // TODO: fix memory usage its not chaing after child exits
        let meminfo = fs::read_to_string("/proc/self/meminfo").await?;
        let mut mem_total = 0;
        let mut mem_free = 0;

        for line in meminfo.lines() {
            if line.starts_with("MemTotal:") {
                let parts: Vec<&str> = line.split_whitespace().collect();
                if parts.len() == 3 {
                    mem_total = parts[1].parse::<u64>()?;
                }
            } else if line.starts_with("MemFree:") {
                let parts: Vec<&str> = line.split_whitespace().collect();
                if parts.len() == 3 {
                    mem_free = parts[1].parse::<u64>()?;
                }
            }
        }

        let mem_used = mem_total - mem_free;
        Ok(mem_used)
    }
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
                    RwLock::new(process)
                })
                .collect::<Vec<RwLock<MyProcess>>>();

            self.child_processes = Arc::new(MyChildProcesses(my_processes));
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

impl MyChildProcesses {
    pub async fn monitor_processes(
        child_mut: Arc<MyChildProcesses>,
        env_vars: &HashMap<String, String>,
        mut rx: tokio::sync::mpsc::Receiver<()>,
    ) {
        log::info!("Starting to Monitor restart child processes");
        loop {
            tokio::select! {
                _ = MyChildProcesses::monitor_uptime_restart_child(Arc::clone(&child_mut), env_vars) => {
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
    async fn monitor_uptime_restart_child(
        child_arc: Arc<MyChildProcesses>,
        env_vars: &HashMap<String, String>,
    ) -> Result<(), Box<dyn std::error::Error>> {
        // log::info!("Monitoring child processes");
        let mut restart_actions = Vec::new();
        for (index, child_process) in child_arc.0.iter().enumerate() {
            // restart policy not set
            let process = child_process.read().await;
            if process.restart_limit == 0 {
                log::info!("Restart policy not set for process: {:?}", process.path);
                log::trace!("Restart policy not set for process: {:?}", process.path);
                continue;
            } else if !process.restart_always_or_non_zero_exit
                && process.exit_code.is_some_and(|code| code == 0)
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
            } else if process.process.is_some() {
                drop(process); // release read lock
                let process = &mut child_arc.0[index].write().await;
                let child = process.process.as_mut().unwrap();

                match child.try_wait() {
                    Ok(Some(status)) => {
                        // process.exit_code = status.code();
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
                // drop lock
            } else {
                log::info!("child process not found, scheduling restart");
                // maybe panicked while spawning
                restart_actions.push((index, None));
            }
        }

        let processes = &child_arc.0;

        for (index, status) in restart_actions {
            let process = &mut processes[index].write().await;
            // let process = &mut self.0[index];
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
        Ok(())
    }
}

pub fn compute_disk_usage() -> Result<u64> {
    let mut disk_size = 0;

    for entry in std::fs::read_dir("/")? {
        let entry = entry?;
        if entry.path() == Path::new("/dev")
            || entry.path() == Path::new("/host")
            || entry.path() == Path::new("/proc")
        {
            continue;
        }

        if let Ok(entry_size) = get_size(entry.path()) {
            disk_size += entry_size;
        } else {
            log::error!("Failed to get size of {:?}", entry.path());
        }
    }
    Ok(disk_size)
}
