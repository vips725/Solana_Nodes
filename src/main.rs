
mod rpc;
mod collectors;
mod monitoring;

use anyhow::Result;
use std::time::Duration;

use rpc::client::RpcClient;
use monitoring::TelemetrySnapshot;

const RPC_URL: &str = "https://api.mainnet-beta.solana.com";
const POLL_INTERVAL_SECS: u64 = 30;

fn display_snapshot(snapshot: &TelemetrySnapshot) {
    println!("\n========================================");
    println!("       MONITORING SNAPSHOT");
    println!("========================================");

    println!("Timestamp: {}", snapshot.timestamp);

    // Cluster information
    println!("\n========== CLUSTER ==========");

    println!("Current slot: {}", snapshot.current_slot);
    println!("Current epoch: {}", snapshot.epoch);

    println!(
        "Epoch progress: {:.2}%",
        snapshot.epoch_progress
    );

    // Validator information
    println!("\n========== VALIDATORS ==========");

    println!(
        "Current validators: {}",
        snapshot.current_validators
    );

    println!(
        "Delinquent validators: {}",
        snapshot.delinquent_validators
    );

    println!(
        "Validators with production data: {}",
        snapshot.production_validator_count
    );

    // Production analysis
    println!("\n========== PRODUCTION ANALYSIS ==========");

    println!("Monitored slots: {}", snapshot.monitored_slots);
    println!("Produced blocks: {}", snapshot.produced_blocks);

    println!(
        "Missing opportunities: {}",
        snapshot.missing_opportunities
    );

    for validator in &snapshot.validator_observations {
        println!("\nValidator: {}", validator.identity);

        println!(
            "Assigned slots: {}",
            validator.assigned_slots
        );

        println!(
            "Produced blocks: {}",
            validator.produced_blocks
        );

        println!(
            "Missing opportunities: {}",
            validator.missing_opportunities
        );

        println!(
            "Production rate: {:.2}%",
            validator.production_rate
        );
    }

    // RPC performance
    println!("\n========== RPC PERFORMANCE ==========");

    println!(
        "Total requests: {}",
        snapshot.rpc_metrics.total_requests
    );

    println!(
        "Successful requests: {}",
        snapshot.rpc_metrics.successful_requests
    );

    println!(
        "Failed requests: {}",
        snapshot.rpc_metrics.failed_requests
    );

    println!(
        "Average latency: {:.2} ms",
        snapshot.rpc_metrics.average_latency_ms
    );

    println!(
        "Last request latency: {:.2} ms",
        snapshot.rpc_metrics.last_latency_ms
    );

    println!("\n========================================");
}

#[tokio::main]
async fn main() -> Result<()> {
    println!("========================================");
    println!(" SOLANA VALIDATOR INTELLIGENCE ENGINE");
    println!("========================================");

    println!("Connecting to Solana Mainnet RPC...");

    let rpc = RpcClient::new(RPC_URL.to_string());

    println!("RPC client initialized.");

    println!(
        "Monitoring interval: {} seconds",
        POLL_INTERVAL_SECS
    );

    println!("Press CTRL+C to stop monitoring.\n");

    let mut interval =
        tokio::time::interval(Duration::from_secs(POLL_INTERVAL_SECS));

    let mut cycle = 0u64;

    loop {
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {
                println!("\nShutdown signal received.");
                break;
            }

            _ = interval.tick() => {
                cycle += 1;

                println!("\n\n########################################");
                println!("MONITORING CYCLE: {}", cycle);
                println!("########################################");

                match monitoring::collect_snapshot(&rpc).await {
                    Ok(snapshot) => {
                        display_snapshot(&snapshot);
                    }

                    Err(error) => {
                        eprintln!(
                            "\nMonitoring cycle {} failed: {:#}",
                            cycle,
                            error
                        );

                        println!("The agent will retry in the next cycle.");
                    }
                }
            }
        }
    }

    println!("\nMonitoring agent stopped.");

    let final_metrics = rpc.metrics_snapshot();

    println!("\n========== FINAL RPC METRICS ==========");

    println!("Total requests: {}", final_metrics.total_requests);
    println!("Successful: {}", final_metrics.successful_requests);
    println!("Failed: {}", final_metrics.failed_requests);

    println!(
        "Average latency: {:.2} ms",
        final_metrics.average_latency_ms
    );

    Ok(())
}
