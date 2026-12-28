mod collectors;
mod intelligence;
mod rpc;
mod storage;
mod transport;
pub mod monitoring;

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

        "all" => {
            // Single-container deploy (Render free): server + agent together.
            tokio::spawn(async {
                tokio::time::sleep(std::time::Duration::from_secs(3)).await;
                if let Err(e) = transport::agent::run_agent().await {
                    eprintln!("agent failed: {e:#}");
                }
            });
            transport::server::run_server().await?;
        }

        "agent" => {
            transport::agent::run_agent().await?;
        }

        "geyser" => {
            #[cfg(feature = "geyser")]
            collectors::yellowstone::run_yellowstone_collector().await?;

            #[cfg(not(feature = "geyser"))]
            return Err(anyhow!(
                "Yellowstone support is optional. Rebuild with: cargo run --features geyser"
            ));
        }

        _ => {
            return Err(anyhow!(
                "Invalid APP_MODE. Use 'server', 'agent', 'all', or 'geyser'."
            ));
        }
    }

    Ok(())
}
