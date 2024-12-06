use core::str;
use std::net::SocketAddr;

use actix_web::{web, App, HttpServer};
use detee_sgx::prelude::*;

use crate::config::Config;

// my public key
// EB03E40BC2D404C7DAC1B6BB600DA424CC478D3D77A9818601E731E44D05AC9D

pub async fn http_init() -> Result<(), Box<dyn std::error::Error>> {
    // env_logger::init_from_env(env_logger::Env::default().default_filter_or("trace"));

    let allowed_pubkeys = vec![hex::decode(
        "7997DABC3688DCC5A6F49FA2C08BCF7C3FDA2F8613936943AE1DF8180F5D71A9",
    )?];

    HttpServer::new(|| {
        App::new()
            .app_data(web::PayloadConfig::new(5 * 1024 * 1024))
            .service(
                web::scope("*")
                    .route("/", web::get().to(index))
                    .route("/config", web::post().to(submit_config)),
            )
    })
    .bind_ratls(
        SocketAddr::from(([0, 0, 0, 0], 8001)),
        RaTlsConfig::new().allow_cert_pubkeys(allowed_pubkeys),
    )?
    .run()
    .await?;

    Ok(())
}

// curl -X POST http://localhost:8001/config -T test_config.yaml
async fn submit_config(data: web::Bytes) -> Result<String, Box<dyn std::error::Error>> {
    if !data.is_ascii() {
        return Err("Invalid data".into());
    }
    log::info!("Received config");
    log::debug!("{:?}", data);
    println!("Received new config");

    let raw_string = str::from_utf8(&data)?;

    let config = serde_yml::from_str::<Config>(raw_string)?;

    if let Err(er) = config.validate_config_and_save() {
        println!("{:?}", er);
        return Err("invalid config found".into());
    };

    config.load_to_enclave()?;
    let _ = config.spawn_child_processes();

    Ok("Ok".to_string())
}

async fn index() -> String {
    "Hello world!".to_string()
}
