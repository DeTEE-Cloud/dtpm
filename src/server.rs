use detee_sgx::prelude::*;
use detee_sgx::RaTlsConfigBuilder;
use hyper::server::conn::http2::Builder;
use hyper_util::rt::TokioExecutor;
use hyper_util::rt::TokioIo;
use hyper_util::service::TowerToHyperService;
use prost::Message;
use rustls::pki_types::CertificateDer;
use rustls::ServerConfig;
use std::sync::Arc;
use tokio::net::TcpListener;
use tokio_rustls::TlsAcceptor;
use tonic::body::boxed;
use tonic::service::Routes;
use tower::ServiceBuilder;
use tower::ServiceExt;

use crate::config::Config;

pub mod pb {
    tonic::include_proto!("dtpm_proto");
}

use pb::{
    config_manager_server::{
        ConfigManager as ConfigManagerPB, ConfigManagerServer as ConfigManagerServerPB,
    },
    ManagerConfigPb, SetConfigResponse as SetConfigResponsePB,
};

// my public key
// EB03E40BC2D404C7DAC1B6BB600DA424CC478D3D77A9818601E731E44D05AC9D

pub async fn server_init() -> Result<(), Box<dyn std::error::Error>> {
    // env_logger::init_from_env(env_logger::Env::default().default_filter_or("trace"));

    let allowed_pubkeys = vec![hex::decode(
        "7997DABC3688DCC5A6F49FA2C08BCF7C3FDA2F8613936943AE1DF8180F5D71A9",
    )?];

    let ratls_config = RaTlsConfig::new().allow_cert_pubkeys(allowed_pubkeys);

    let mut tls = ServerConfig::from_ratls_config(ratls_config)?;
    tls.alpn_protocols = vec![b"h2".to_vec()];

    let svc = Routes::new(ConfigManagerServerPB::new(ManagerServer::default())).prepare();

    let http = Builder::new(TokioExecutor::new());

    let listener = TcpListener::bind("0.0.0.0:8001").await?;

    let tls_acceptor = TlsAcceptor::from(Arc::new(tls));

    loop {
        let (conn, addr) = match listener.accept().await {
            Ok(incoming) => incoming,
            Err(e) => {
                eprintln!("Error accepting connection: {}", e);
                continue;
            }
        };

        let http = http.clone();
        let tls_acceptor = tls_acceptor.clone();
        let svc = svc.clone();

        tokio::spawn(async move {
            let mut certificates = vec![];

            let conn_new = tls_acceptor
                .accept_with(conn, |conn_info| {
                    if let Some(certs) = conn_info.peer_certificates() {
                        certificates.extend(certs.iter().cloned());
                    }
                })
                .await
                .unwrap();

            let ext_layer = tower_http::add_extension::AddExtensionLayer::new(Arc::new(ConnInfo {
                addr,
                certificates,
            }));

            let svc_new = ServiceBuilder::new().layer(ext_layer).service(svc);

            http.serve_connection(
                TokioIo::new(conn_new),
                TowerToHyperService::new(
                    svc_new.map_request(|req: hyper::Request<_>| req.map(boxed)),
                ),
            )
            .await
            .unwrap();
        });
    }
}

#[derive(Debug)]
#[allow(dead_code)]
struct ConnInfo {
    pub addr: std::net::SocketAddr,
    pub certificates: Vec<CertificateDer<'static>>,
}

#[derive(Default)]
struct ManagerServer {}

#[tonic::async_trait]
impl ConfigManagerPB for ManagerServer {
    async fn set_config(
        &self,
        request: tonic::Request<ManagerConfigPb>,
    ) -> Result<tonic::Response<SetConfigResponsePB>, tonic::Status> {
        log::info!("Received config");
        let req_config = request.into_inner();
        log::trace!("{:?}", req_config);
        let config = Config::decode(&req_config.encode_to_vec()[..]).unwrap();

        if let Err(er) = config.validate_config_and_save() {
            println!("{:?}", er);
            return Err(tonic::Status::internal("invalid config found"));
        };

        config.load_to_enclave()?;
        let _ = config.spawn_child_processes();

        Ok(tonic::Response::new(SetConfigResponsePB {
            status: "Ok".to_string(),
        }))
    }
}
