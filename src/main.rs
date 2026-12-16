
mod rpc;
mod collectors;
mod telemetry;
mod storage;

use anyhow::Result;
use std::time::Duration;

use rpc::client::RpcClient;
use telemetry::TelemetrySnapshot;

const RPC_URL: &str = "https://api.mainnet-beta.solana.com";
const MONITOR_INTERVAL_SECONDS: u64 = 10;

async fn collect_snapshot(
    rpc: &RpcClient,
) -> Result<TelemetrySnapshot> {

    // 1. Collect cluster information
    let slot =
        collectors::cluster::get_current_slot(rpc).await?;

    let epoch =
        collectors::cluster::get_epoch_info(rpc).await?;

    // 2. Collect validator information
    let accounts =
        collectors::validators::get_vote_accounts(rpc).await?;

    // 3. Read RPC health metrics
    let metrics = rpc.get_metrics();

    // 4. Build timestamped telemetry
    let snapshot = TelemetrySnapshot::new(
        slot,
        epoch.epoch,
        epoch.slot_index,
        accounts.current.len(),
        accounts.delinquent.len(),
        metrics,
    );

    Ok(snapshot)
}

#[tokio::main]
async fn main() -> Result<()> {

    println!("==========================================");
    println!(" SOLANA VALIDATOR INTELLIGENCE ENGINE");
    println!("==========================================");

    let rpc = RpcClient::new(RPC_URL.to_string());

    let mut interval = tokio::time::interval(
        Duration::from_secs(MONITOR_INTERVAL_SECONDS)
    );

    println!("\nMonitoring started...");
    println!("Interval: {} seconds", MONITOR_INTERVAL_SECONDS);
    println!("Press Ctrl+C to stop.\n");

    loop {
        tokio::select! {

            // Run monitoring cycle
            _ = interval.tick() => {

                println!("\n========== MONITORING CYCLE ==========");

                match collect_snapshot(&rpc).await {

                    Ok(snapshot) => {

                        println!("Current slot: {}", snapshot.current_slot);
                        println!("Current epoch: {}", snapshot.current_epoch);
                        println!("Slot index: {}", snapshot.slot_index);

                        println!(
                            "Current validators: {}",
                            snapshot.current_vote_accounts
                        );

                        println!(
                            "Delinquent validators: {}",
                            snapshot.delinquent_vote_accounts
                        );

                        println!("\n========== RPC HEALTH ==========");

                        println!(
                            "Total requests: {}",
                            snapshot.rpc_total_requests
                        );

                        println!(
                            "Successful requests: {}",
                            snapshot.rpc_successful_requests
                        );

                        println!(
                            "Failed requests: {}",
                            snapshot.rpc_failed_requests
                        );

                        println!(
                            "Timeout requests: {}",
                            snapshot.rpc_timeout_requests
                        );

                        println!(
                            "Average latency: {:.2} ms",
                            snapshot.rpc_average_latency_ms
                        );

                        println!(
                            "Maximum latency: {:.2} ms",
                            snapshot.rpc_max_latency_ms
                        );

                        // Save historical telemetry
                        match storage::save_snapshot(&snapshot).await {

                            Ok(_) => {
                                println!("\nTelemetry saved successfully.");
                            }

                            Err(error) => {
                                eprintln!(
                                    "Storage error: {:#}",
                                    error
                                );
                            }
                        }

                    }

                    Err(error) => {
                        eprintln!(
                            "Monitoring cycle failed: {:#}",
                            error
                        );
                    }
                }
            }

            // Graceful shutdown
            result = tokio::signal::ctrl_c() => {

                result?;

                println!("\nShutdown signal received.");
                println!("Stopping monitoring agent.");

                break;
            }
        }
    }

    Ok(())
}
