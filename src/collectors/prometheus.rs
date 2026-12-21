use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use reqwest::Client;
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct AgaveMetricSample {
    pub observed_at: DateTime<Utc>,
    pub endpoint: String,
    pub metric_name: String,
    pub labels: String,
    pub value: f64,
}

/// Scrape Prometheus exposition text from configured Agave metrics endpoints.
/// This deliberately preserves metric names and label text instead of assuming
/// one particular Agave version's metric catalogue.
pub async fn scrape_endpoints(endpoints: &[String]) -> Result<Vec<AgaveMetricSample>> {
    let client = Client::builder()
        .timeout(Duration::from_secs(5))
        .build()
        .context("Could not create Prometheus HTTP client")?;

    let mut all = Vec::new();

    for endpoint in endpoints {
        let response = match client.get(endpoint).send().await {
            Ok(response) => response,
            Err(error) => {
                eprintln!("Agave metrics scrape failed for {endpoint}: {error}");
                continue;
            }
        };

        let response = match response.error_for_status() {
            Ok(response) => response,
            Err(error) => {
                eprintln!("Agave metrics endpoint returned an HTTP error ({endpoint}): {error}");
                continue;
            }
        };

        let body = match response.text().await {
            Ok(body) => body,
            Err(error) => {
                eprintln!("Could not read Agave metrics from {endpoint}: {error}");
                continue;
            }
        };

        let observed_at = Utc::now();
        for line in body.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }

            let Some((series, raw_value)) = line.split_once(char::is_whitespace) else {
                continue;
            };

            let Ok(value) = raw_value
                .trim()
                .split_whitespace()
                .next()
                .unwrap_or_default()
                .parse::<f64>()
            else {
                continue;
            };

            if !value.is_finite() {
                continue;
            }

            let (metric_name, labels) = if let Some(open) = series.find('{') {
                let name = &series[..open];
                let label_text = series
                    .strip_prefix(name)
                    .unwrap_or_default()
                    .trim_start_matches('{')
                    .trim_end_matches('}');
                (name, label_text)
            } else {
                (series, "")
            };

            if metric_name.is_empty() {
                continue;
            }

            all.push(AgaveMetricSample {
                observed_at,
                endpoint: endpoint.clone(),
                metric_name: metric_name.to_string(),
                labels: labels.to_string(),
                value,
            });
        }
    }

    Ok(all)
}
