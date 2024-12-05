mod config;
mod error;
mod server;

// use config::Config;

#[tokio::main]
async fn main() {
    println!("Detee manager running");

    // let config_file_name = "test_config.yaml";
    // let config = Config::from_path(config_file_name).unwrap();
    // println!("Config: {:#?}", config);

    server::http_init().await.unwrap();
}
