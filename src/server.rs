use core::str;
use std::net::SocketAddr;

use actix_web::{web, App, HttpServer};
use ratls::prelude::*;

use crate::config::Config;

// my public key
// EB03E40BC2D404C7DAC1B6BB600DA424CC478D3D77A9818601E731E44D05AC9D

pub async fn http_init() -> Result<(), Box<dyn std::error::Error>> {
    // env_logger::init_from_env(env_logger::Env::default().default_filter_or("trace"));

    // let mrsigner_hex = "83E8A0C3ED045D9747ADE06C3BFC70FCA661A4A65FF79A800223621162A88B76";
    // let mut mrsigner = [0u8; 32];
    // hex::decode_to_slice(mrsigner_hex, &mut mrsigner)?;

    let allowed_pubkeys = vec![hex::decode(
        "7997DABC3688DCC5A6F49FA2C08BCF7C3FDA2F8613936943AE1DF8180F5D71A9",
    )?];

    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();

    HttpServer::new(|| {
        App::new().service(
            web::scope("*")
                .route("/", web::get().to(index))
                .route("/config", web::post().to(submit_config)),
        )
    })
    .bind_ratls(
        SocketAddr::from(([0, 0, 0, 0], 8001)),
        RaTlsConfig::new()
            // .allow_instance_measurement(InstanceMeasurement::new().with_mrsigners(vec![mrsigner]))
            // .allow_instance_measurement(InstanceMeasurement::new().with_current_mrenclave()?)
            .allow_cert_pubkeys(allowed_pubkeys),
    )?
    // .bind(SocketAddr::from(([0, 0, 0, 0], 8001)))?
    .run()
    .await?;

    Ok(())
}

// curl -X POST http://localhost:8001/config -T test_config.yaml
async fn submit_config(data: web::Bytes) -> Result<String, Box<dyn std::error::Error>> {
    if !data.is_ascii() {
        return Err("Invalid data".into());
    }

    let raw_string = str::from_utf8(&data)?;

    let config = serde_yml::from_str::<Config>(raw_string)?;

    if let Err(er) = config.validate_config_and_save() {
        println!("{:?}", er);
        return Err("invalid config found".into());
    };

    Ok("Ok".to_string())
}

async fn index() -> String {
    "Hello world!".to_string()
}
