mod collectors;
mod intelligence;
mod rpc;
mod storage;

use anyhow::{Context, Result};
use chrono::Utc;
use std::env;
use std::time::Duration;

use collectors::cluster::{get_block_production, get_current_slot, get_epoch_info};

use collectors::validators::get_vote_accounts;
use intelligence::validator::analyse_validators;
use rpc::pool::RpcPool;
use storage::postgres::Database;

async fn collect_cycle(rpc: &RpcPool, database: &Database) -> Result<()> {
    println!("\n======================================");
    println!("Starting monitoring cycle");
    println!("======================================");

    // 1. Collect Solana cluster information
    let current_slot = get_current_slot(rpc).await?;
    let epoch_info = get_epoch_info(rpc).await?;

    // 2. Collect validator vote accounts
    let vote_accounts = get_vote_accounts(rpc).await?;

    // 3. Collect block production information
    let production = get_block_production(rpc).await?;

    // 4. Analyse validator performance
    let validator_observations = analyse_validators(&vote_accounts, &production);

    let timestamp = Utc::now();

    // 5. Save cluster information
    database
        .save_cluster_snapshot(
            timestamp,
            current_slot,
            epoch_info.epoch,
            epoch_info.slot_index,
            vote_accounts.current.len(),
            vote_accounts.delinquent.len(),
        )
        .await?;

    // 6. Save validator observations
    database
        .save_validator_observations(timestamp, &validator_observations)
        .await?;

    // 7. Display cluster information
    println!("\nCLUSTER INFORMATION");
    println!("Current slot: {}", current_slot);
    println!("Epoch: {}", epoch_info.epoch);

    println!(
        "Slot progress: {}/{}",
        epoch_info.slot_index, epoch_info.slots_in_epoch
    );

    println!("Block height: {}", epoch_info.block_height);

    println!("Current vote accounts: {}", vote_accounts.current.len());

    println!(
        "Delinquent vote accounts: {}",
        vote_accounts.delinquent.len()
    );

    println!("Validators analysed: {}", validator_observations.len());

    // 8. Rank validators by production rate
    let mut ranked = validator_observations
        .iter()
        .filter_map(|validator| validator.production_rate.map(|rate| (validator, rate)))
        .collect::<Vec<_>>();

    ranked.sort_by(|a, b| a.1.total_cmp(&b.1));

    println!("\nLOWEST FIVE PRODUCTION RATES");

    for (validator, rate) in ranked.iter().take(5) {
        println!(
            "Identity: {} | Production: {:.2}% | Missing slots: {}",
            validator.identity, rate, validator.missing_slots
        );
    }

    println!("\nMonitoring cycle completed.");

    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    dotenvy::dotenv().ok();

    println!("======================================");
    println!("Solana Validator Intelligence & Reliability Engine");
    println!("======================================");

    let database_url = env::var("DATABASE_URL").context("DATABASE_URL missing from .env")?;

    let endpoints = env::var("RPC_ENDPOINTS")
        .context("RPC_ENDPOINTS missing from .env")?
        .split(',')
        .map(|endpoint| endpoint.trim().to_string())
        .filter(|endpoint| !endpoint.is_empty())
        .collect::<Vec<_>>();

    // Initialize RPC pool
    let rpc = RpcPool::new(endpoints)?;

    println!("RPC endpoints configured: {}", rpc.endpoint_count());

    // Initialize database
    let database = Database::connect(&database_url).await?;

    // Monitoring interval
    let mut interval = tokio::time::interval(Duration::from_secs(10));

    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

    println!("Monitoring loop started.");
    println!("Collection interval: 10 seconds");
    println!("Press Ctrl+C to stop.");

    loop {
        tokio::select! {
            _ = interval.tick() => {
                let cycle_result =
                    collect_cycle(&rpc, &database).await;

                // Persist RPC request observations
                let observations = rpc.take_observations();

                if !observations.is_empty() {
                    if let Err(error) =
                        database.save_rpc_observations(&observations).await
                    {
                        eprintln!(
                            "Failed to save RPC observations: {:#}",
                            error
                        );
                    }
                }

                if let Err(error) = cycle_result {
                    eprintln!(
                        "Monitoring cycle failed: {:#}",
                        error
                    );
                }
            }

            _ = tokio::signal::ctrl_c() => {
                println!("\nShutdown signal received.");
                println!("Stopping monitoring agent.");
                break;
            }
        }
    }

    Ok(())
}
