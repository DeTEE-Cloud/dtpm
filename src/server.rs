use detee_sgx::prelude::*;
use detee_sgx::RaTlsConfigBuilder;
use detee_shared::types::shared::Config;
use hyper::server::conn::http2::Builder;
use hyper_util::rt::TokioExecutor;
use hyper_util::rt::TokioIo;
use hyper_util::service::TowerToHyperService;
use rustls::pki_types::CertificateDer;
use rustls::ServerConfig;
use std::sync::Arc;
use tokio::net::TcpListener;
use tokio::sync::{mpsc, RwLock};
use tokio_rustls::TlsAcceptor;
use tonic::body::boxed;
use tonic::service::Routes;
use tower::ServiceBuilder;
use tower::ServiceExt;

use crate::config::DtpmExt;
use crate::manager::ChildProcesses;
use crate::manager::ProcessManager;

pub mod pb {
    pub use detee_shared::pb::*;
}

use pb::shared::{
    config_manager_server::{
        ConfigManager as ConfigManagerPB, ConfigManagerServer as ConfigManagerServerPB,
    },
    ManagerConfigPb, SetConfigResponse as SetConfigResponsePB,
};

use detee_shared::pb::dtpm::DtpmGetConfigReq;
use detee_shared::pb::dtpm::DtpmGetConfigRes;
use detee_shared::pb::dtpm::DtpmSetConfigReq;
use detee_shared::pb::dtpm::DtpmSetConfigRes;

use detee_shared::pb::dtpm::dtpm_config_manager_server::DtpmConfigManager;
use detee_shared::types::dtpm::DtpmConfig;

// my public key
// EB03E40BC2D404C7DAC1B6BB600DA424CC478D3D77A9818601E731E44D05AC9D

#[derive(Debug)]
#[allow(dead_code)]
struct ConnInfo {
    pub addr: std::net::SocketAddr,
    pub certificates: Vec<CertificateDer<'static>>,
}

#[derive(Default)]
pub struct ManagerServer {
    pub dtpm_state: Arc<RwLock<ProcessManager>>,
}

impl ManagerServer {
    pub fn init(manager: Arc<RwLock<ProcessManager>>) -> Self {
        Self {
            dtpm_state: manager,
        }
    }

    pub async fn start(self) -> Result<(), Box<dyn std::error::Error>> {
        // configure env in Occlum.json
        let pubkey_hex = std::env::var("PUB_KEY").expect("PUB_KEY must be set in env");

        let allowed_pubkeys = vec![hex::decode(pubkey_hex)?];

        let ratls_config = RaTlsConfig::new().allow_cert_pubkeys(allowed_pubkeys);

        let mut tls = ServerConfig::from_ratls_config(ratls_config)?;
        tls.alpn_protocols = vec![b"h2".to_vec()];

        let svc = Routes::new(ConfigManagerServerPB::new(self).max_decoding_message_size(10240000))
            .prepare();

        let http = Builder::new(TokioExecutor::new());

        let listener = TcpListener::bind("0.0.0.0:34500").await?;

        let tls_acceptor = TlsAcceptor::from(Arc::new(tls));

        loop {
            let (conn, addr) = match listener.accept().await {
                Ok(incoming) => {
                    log::info!("Accepted connection from: {:?}", &incoming.1);
                    incoming
                }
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

                match tls_acceptor
                    .accept_with(conn, |conn_info| {
                        if let Some(certs) = conn_info.peer_certificates() {
                            certificates.extend(certs.iter().cloned());
                        }
                    })
                    .await
                {
                    Ok(conn_new) => {
                        let ext_layer =
                            tower_http::add_extension::AddExtensionLayer::new(Arc::new(ConnInfo {
                                addr,
                                certificates,
                            }));

                        let svc_new = ServiceBuilder::new().layer(ext_layer).service(svc);

                        let _ = http
                            .serve_connection(
                                TokioIo::new(conn_new),
                                TowerToHyperService::new(
                                    svc_new.map_request(|req: hyper::Request<_>| req.map(boxed)),
                                ),
                            )
                            .await;
                    }
                    Err(e) => {
                        eprintln!("Error accepting TLS connection: {}", e);
                    }
                }
            });
        }
    }
}

#[tonic::async_trait]
impl DtpmConfigManager for ManagerServer {
    async fn set_config(
        &self,
        req: tonic::Request<DtpmSetConfigReq>,
    ) -> Result<tonic::Response<DtpmSetConfigRes>, tonic::Status> {
        log::info!("Received config");
        let req_data = req.into_inner();
        log::trace!("{:?}", &req_data);
        let config = req_data.config_data.unwrap_or_default();
        let config = DtpmConfig::from(config);

        if let Err(er) = config.validate_config_and_save() {
            log::error!("{:?}", er);
            return Err(tonic::Status::internal(format!(
                "invalid config found: {er}"
            )));
        };
        config.load_to_enclave()?;

        let mut mgr = self.dtpm_state.write().await;
        // mgr.set_config(config);

        // if the child process is already running, abort restart monitoring and killing all of its child
        if let Some(abort_channel) = mgr.kill_channel.clone() {
            let _ = abort_channel.send(()).await;
            log::info!("Killed all child processes");
            mgr.kill_all_child().await;
        }

        let _ = mgr.spawn_processes().await;

        // creating new tokio task for restart monitoring child processes
        let env = mgr.env_vars.clone();
        let child_process = Arc::clone(&mgr.child_processes);
        let (tx, rx) = mpsc::channel(9);
        mgr.kill_channel = Some(tx);

        let _tokio_monitor_handle = tokio::spawn(async move {
            log::info!("spawing restart process monitor");
            ChildProcesses::monitor_processes(child_process, &env, rx).await;
        });

        // let foo = Ok(tonic::Response::new(SetConfigResponsePB {
        //     status: "Ok".to_string(),
        // }));

        todo!()
    }
    async fn get_config(
        &self,
        _req: tonic::Request<DtpmGetConfigReq>,
    ) -> Result<tonic::Response<DtpmGetConfigRes>, tonic::Status> {
        todo!()
    }
}

#[tonic::async_trait]
impl ConfigManagerPB for ManagerServer {
    async fn set_config(
        &self,
        request: tonic::Request<ManagerConfigPb>,
    ) -> Result<tonic::Response<SetConfigResponsePB>, tonic::Status> {
        log::info!("Received config");
        let req_config = request.into_inner();
        log::trace!("{:?}", req_config);
        let config = Config::from(req_config);

        if let Err(er) = config.validate_config_and_save() {
            log::error!("{:?}", er);
            return Err(tonic::Status::internal(format!(
                "invalid config found: {er}"
            )));
        };
        config.load_to_enclave()?;

        let mut mgr = self.dtpm_state.write().await;
        mgr.set_config(config);

        // if the child process is already running, abort restart monitoring and killing all of its child
        if let Some(abort_channel) = mgr.kill_channel.clone() {
            let _ = abort_channel.send(()).await;
            log::info!("Killed all child processes");
            mgr.kill_all_child().await;
        }

        let _ = mgr.spawn_processes().await;

        // creating new tokio task for restart monitoring child processes
        let env = mgr.env_vars.clone();
        let child_process = Arc::clone(&mgr.child_processes);
        let (tx, rx) = mpsc::channel(9);
        mgr.kill_channel = Some(tx);

        let _tokio_monitor_handle = tokio::spawn(async move {
            log::info!("spawing restart process monitor");
            ChildProcesses::monitor_processes(child_process, &env, rx).await;
        });

        Ok(tonic::Response::new(SetConfigResponsePB {
            status: "Ok".to_string(),
        }))
    }

    async fn get_config(
        &self,
        _: tonic::Request<pb::shared::Empty>,
    ) -> Result<tonic::Response<ManagerConfigPb>, tonic::Status> {
        let manager = self.dtpm_state.read().await;
        dbg!(&manager.total_consumed_resources,);
        if let Some(current_config) = manager.manager_config.clone() {
            let current_config = ManagerConfigPb::from(current_config);
            Ok(tonic::Response::new(current_config))
        } else {
            Err(tonic::Status::internal("No config found"))
        }
    }
}
