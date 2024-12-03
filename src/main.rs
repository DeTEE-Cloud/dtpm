mod config;
mod error;

use config::Config;

fn main() {
    println!("Detee manager");

    let config_file_name = "test_config.yaml";

    let config = Config::from_path(config_file_name).unwrap();

    println!("Config: {:#?}", config);
}
