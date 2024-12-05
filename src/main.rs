mod config;
mod error;
mod server;

// use config::Config;

#[tokio::main]
async fn main() {
    println!("Detee manager running");

    server::http_init().await.unwrap();
}
