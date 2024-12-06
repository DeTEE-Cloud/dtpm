use std::{
    os::unix::fs::PermissionsExt,
    process::{Child, Command},
};

#[derive(Debug, Default)]
pub struct ProcessManager {
    child_processes: Vec<Child>,
}

impl ProcessManager {
    pub fn spawn_processes(paths: &[String]) -> Result<Self, Box<dyn std::error::Error>> {
        let mut mgr = Self::default();
        for program in paths {
            dbg!(program);
            std::fs::set_permissions(program, std::fs::Permissions::from_mode(0o755))?;

            mgr.child_processes
                .push(Command::new(program).spawn().unwrap());
        }
        Ok(mgr)
    }

    /*
    pub fn add_child(&mut self, child: Child) {
        self.child_processes.push(child);
    }

    pub fn wait_for_all_children(&mut self) {
        for child in self.child_processes.iter_mut() {
            let _ = child.wait();
        }
    }
    */
}
