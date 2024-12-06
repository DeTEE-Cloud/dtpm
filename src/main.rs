use config::Config;

mod config;
mod error;
mod server;

// use config::Config;

const CONFIG_PATH: &str = "/host/manager_config.yaml";

#[tokio::main]
async fn main() {
    env_logger::init_from_env(env_logger::Env::default().default_filter_or("trace"));
    println!("Detee manager running");

    match Config::read_and_unseal_config() {
        Ok(config) => {
            println!("unsealed config: {:?}", config);
            let _ = config.load_to_enclave();
        }
        Err(e) => {
            println!("Error loading config: {:?}", e);
            println!("Waiting for config to spawn enclave");
        }
    };

    server::http_init().await.unwrap();
}
