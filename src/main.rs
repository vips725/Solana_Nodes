mod collectors;
mod intelligence;
mod rpc;
mod storage;
mod transport;

use anyhow::{Result, anyhow};
use std::env;

#[tokio::main]
async fn main() -> Result<()> {
    dotenvy::dotenv().ok();

    let mode = env::var("APP_MODE").unwrap_or_else(|_| "agent".to_string());

    match mode.as_str() {
        "server" => {
            transport::server::run_server().await?;
        }

        "agent" => {
            transport::agent::run_agent().await?;
        }

        _ => {
            return Err(anyhow!("Invalid APP_MODE. Use 'server' or 'agent'."));
        }
    }

    Ok(())
}
