
use anyhow::{Context, Result};
use tokio::fs::{self, OpenOptions};
use tokio::io::AsyncWriteExt;

use crate::telemetry::TelemetrySnapshot;

pub async fn save_snapshot(
    snapshot: &TelemetrySnapshot,
) -> Result<()> {
    let directory = "data";

    fs::create_dir_all(directory)
        .await
        .context("Failed to create telemetry directory")?;

    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open("data/telemetry.jsonl")
        .await
        .context("Failed to open telemetry history file")?;

    let mut json = serde_json::to_string(snapshot)?;

    json.push('\n');

    file.write_all(json.as_bytes())
        .await
        .context("Failed to write telemetry snapshot")?;

    file.flush()
        .await
        .context("Failed to flush telemetry file")?;

    Ok(())
}
