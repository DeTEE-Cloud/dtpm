use std::{
    collections::HashMap,
    os::unix::fs::PermissionsExt,
    process::{Child, Command},
};

use detee_shared::config::Config;

#[derive(Debug, Default)]
pub struct ProcessManager {
    pub manager_config: Option<Config>,
    pub child_processes: Vec<Child>,
    // metrics
    // logs
    // uptime
}

impl ProcessManager {
    pub fn set_config(&mut self, mgr_config: Config) {
        self.manager_config.replace(mgr_config);
    }

    pub fn spawn_processes(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        if let Some(conf) = self.manager_config.as_ref() {
            log::info!("Spawning child processes");
            let env_vars: HashMap<_, _> = conf
                .environment
                .iter()
                .map(|env| (env.name.as_str(), env.value.as_str()))
                .collect();

            conf.child_processes.iter().for_each(|ele| {
                let _ = std::fs::set_permissions(&ele.path, std::fs::Permissions::from_mode(0o755));
                log::info!("Spawning child process: {:?}", &ele);
                let child_spawn_result = Command::new(&ele.path)
                    .args(&ele.arguments)
                    .envs(env_vars.clone())
                    .spawn();
                // TODO: wait until it exits and handle state

                if let Ok(child) = child_spawn_result {
                    self.child_processes.push(child);
                }
            });
        }
        Ok(())
    }

    /*
    pub fn wait_for_all_children(&mut self) {
        for child in self.child_processes.iter_mut() {
            let _ = child.wait();
        }
    }
    */
}
