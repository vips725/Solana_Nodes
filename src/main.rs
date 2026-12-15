
use reqwest::Client;
use serde_json::{json, Value};

const RPC_URL: &str = "https://api.mainnet-beta.solana.com";

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {

    println!("Solana Validator Intelligence Engine");
    println!("Starting monitoring agent...\n");

    // Create HTTP client
    let client = Client::new();

    // Construct JSON-RPC request
    let request_body = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "getSlot",
        "params": []
    });

    println!("Connecting to Solana RPC...");

    // Send HTTP POST request
    let response = client
        .post(RPC_URL)
        .json(&request_body)
        .send()
        .await?;

    // Check HTTP status
    let response = response.error_for_status()?;

    // Parse JSON response
    let data: Value = response.json().await?;

    // Extract current slot
    let slot = data["result"]
        .as_u64()
        .ok_or("Could not extract slot number")?;

    println!("RPC connection successful!");
    println!("Current Solana slot: {}", slot);

    Ok(())
}
