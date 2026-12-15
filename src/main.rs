
mod rpc;
mod collectors;

use anyhow::Result;
use rpc::client::RpcClient;

const RPC_URL: &str = "https://api.mainnet-beta.solana.com";

#[tokio::main]
async fn main() -> Result<()> {
    println!("====================================");
    println!(" Solana Validator Intelligence Engine");
    println!("====================================\n");

    let rpc = RpcClient::new(RPC_URL.to_string());

    // 1. Cluster telemetry
    println!("Fetching cluster telemetry...");

    let slot = collectors::cluster::get_current_slot(&rpc).await?;
    let epoch = collectors::cluster::get_epoch_info(&rpc).await?;

    println!("\n========== CLUSTER TELEMETRY ==========");
    println!("Current slot: {}", slot);
    println!("Current epoch: {}", epoch.epoch);
    println!("Slot index in epoch: {}", epoch.slot_index);
    println!("Slots in epoch: {}", epoch.slots_in_epoch);
    println!("Absolute slot: {}", epoch.absolute_slot);
    println!("Block height: {}", epoch.block_height);

    let progress =
        (epoch.slot_index as f64 / epoch.slots_in_epoch as f64) * 100.0;

    println!("Epoch progress: {:.2}%", progress);

    // 2. Validator telemetry
    println!("\nFetching validator vote accounts...");

    let accounts =
        collectors::validators::get_vote_accounts(&rpc).await?;

    println!("\n========== VALIDATOR SUMMARY ==========");
    println!("Current vote accounts: {}", accounts.current.len());
    println!("Delinquent vote accounts: {}", accounts.delinquent.len());

    // Display delinquent validators
    println!("\n========== DELINQUENT VALIDATORS ==========");

    for validator in accounts.delinquent.iter().take(10) {
        let stake_sol =
            validator.activated_stake as f64 / 1_000_000_000.0;

        println!("Vote Account: {}", validator.vote_pubkey);
        println!("Validator Identity: {}", validator.node_pubkey);
        println!("Last Vote Slot: {}", validator.last_vote);
        println!("Root Slot: {}", validator.root_slot);
        println!("Commission: {}%", validator.commission);
        println!("Activated Stake: {:.2} SOL", stake_sol);
        println!("----------------------------------------");
    }

    // 3. Block production statistics
    println!("\nFetching block production statistics...");

    let production =
        collectors::cluster::get_block_production(&rpc).await?;

    println!("\n========== BLOCK PRODUCTION ==========");

    println!("Evaluated at slot: {}", production.context.slot);

    println!(
        "Production range: {} - {}",
        production.value.range.first_slot,
        production.value.range.last_slot
    );

    println!(
        "Validators with production data: {}",
        production.value.by_identity.len()
    );

    for (identity, stats) in production.value.by_identity.iter().take(10) {
        let assigned = stats[0];
        let produced = stats[1];

        let skipped = assigned.saturating_sub(produced);

        let skip_rate = if assigned > 0 {
            (skipped as f64 / assigned as f64) * 100.0
        } else {
            0.0
        };

        println!("\nValidator: {}", identity);
        println!("Leader slots assigned: {}", assigned);
        println!("Blocks produced: {}", produced);
        println!("Skipped slots: {}", skipped);
        println!("Skip rate: {:.2}%", skip_rate);
    }

    println!("\nData collection completed.");

    Ok(())
}
