use std::{collections::HashMap, env, sync::{Arc, Mutex}, time::{Duration, Instant}};

use anyhow::{Context, Result};
use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::StatusCode,
    routing::get,
};
use serde::Deserialize;
use serde_json::json;
use tower_http::{cors::{AllowOrigin, CorsLayer}, services::{ServeDir, ServeFile}};

use crate::intelligence::explain::{ScoreExplanation, explain};
use crate::intelligence::reliability::assess_validators;
use crate::intelligence::validator::ValidatorObservation;

use crate::storage::postgres::Database;

#[derive(Clone)]
struct ApiState {
    database: Database,
    cache: Arc<Mutex<HashMap<String, (Instant, serde_json::Value)>>>,
}
impl ApiState {
    fn cached(&self, key: &str) -> Option<serde_json::Value> {
        self.cached_for(key, 20)
    }
    fn cached_for(&self, key: &str, secs: u64) -> Option<serde_json::Value> {
        let c = self.cache.lock().unwrap();
        c.get(key).filter(|(t, _)| t.elapsed() < Duration::from_secs(secs)).map(|(_, v)| v.clone())
    }
    fn store(&self, key: &str, v: serde_json::Value) {
        self.cache.lock().unwrap().insert(key.to_string(), (Instant::now(), v));
    }
}

#[derive(Deserialize)]
struct LimitQuery {
    limit: Option<i64>,
}

#[derive(Deserialize)]
struct AnomalyQuery {
    limit: Option<i64>,
    severity: Option<String>,
}

#[derive(Deserialize)]
struct MetricsQuery {
    hours: Option<i64>,
}

fn internal_error(error: anyhow::Error) -> (StatusCode, String) {
    eprintln!("HTTP API database error: {error:#}");
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        "Internal server error".to_string(),
    )
}

// Public liveness endpoint. This tells clients the HTTP process is responding.
async fn health() -> Json<serde_json::Value> {
    Json(json!({
        "status": "ok",
        "service": "solana-validator-reliability-api"
    }))
}

async fn dashboard_summary(
    State(state): State<ApiState>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    if let Some(v) = state.cached("summary") { return Ok(Json(v)); }
    let result = state.database.get_dashboard_summary().await.map_err(internal_error)?;
    state.store("summary", result.clone());
    Ok(Json(result))
}

async fn list_agents(
    State(state): State<ApiState>,
) -> Result<Json<Vec<crate::storage::postgres::AgentStatusApiRow>>, (StatusCode, String)> {
    let result = state.database.get_agents().await.map_err(internal_error)?;

    Ok(Json(result))
}

async fn list_validators(
    State(state): State<ApiState>,
    Query(query): Query<LimitQuery>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    // Cap 1000 covers the full mainnet validator set (~700) in one request.
    let limit = query.limit.unwrap_or(100).clamp(1, 1000);
    let key = format!("validators:{limit}");
    if let Some(v) = state.cached(&key) { return Ok(Json(v)); }
    let rows = state.database.get_latest_validators(limit).await.map_err(internal_error)?;
    let result = serde_json::to_value(rows).unwrap_or_default();
    state.store(&key, result.clone());
    Ok(Json(result))
}

async fn list_anomalies(
    State(state): State<ApiState>,
    Query(query): Query<AnomalyQuery>,
) -> Result<Json<Vec<crate::storage::postgres::AnomalyApiRow>>, (StatusCode, String)> {
    let limit = query.limit.unwrap_or(100).clamp(1, 500);

    let severity = query.severity.filter(|value| !value.trim().is_empty());

    let result = state
        .database
        .get_anomalies(limit, severity.as_deref())
        .await
        .map_err(internal_error)?;

    Ok(Json(result))
}

async fn list_incidents(
    State(state): State<ApiState>,
    Query(query): Query<LimitQuery>,
) -> Result<Json<Vec<crate::storage::postgres::IncidentApiRow>>, (StatusCode, String)> {
    let limit = query.limit.unwrap_or(100).clamp(1, 500);

    let result = state
        .database
        .get_incidents(limit)
        .await
        .map_err(internal_error)?;

    Ok(Json(result))
}

async fn rpc_summary(
    State(state): State<ApiState>,
) -> Result<Json<Vec<crate::storage::postgres::RpcSummaryRow>>, (StatusCode, String)> {
    let result = state
        .database
        .get_rpc_summary()
        .await
        .map_err(internal_error)?;

    Ok(Json(result))
}

async fn validator_history(
    State(state): State<ApiState>,
    Path(identity): Path<String>,
    Query(query): Query<LimitQuery>,
) -> Result<Json<Vec<crate::storage::postgres::ValidatorHistoryRow>>, (StatusCode, String)> {
    let limit = query.limit.unwrap_or(100).clamp(1, 500);

    let result = state
        .database
        .get_validator_history(&identity, limit)
        .await
        .map_err(internal_error)?;

    Ok(Json(result))
}


/// Shared explain computation: score every latest validator observation.
async fn compute_explanations(
    state: &ApiState,
    limit: i64,
) -> Result<Vec<ScoreExplanation>, (StatusCode, String)> {
    let rows = state.database.get_latest_validators(limit).await.map_err(internal_error)?;
    let summary = state.database.get_dashboard_summary().await.map_err(internal_error)?;
    let current_slot = summary["cluster"]["current_slot"].as_i64().unwrap_or(0).max(0) as u64;
    let observations: Vec<ValidatorObservation> = rows.iter().map(|r| ValidatorObservation {
        identity: r.identity.clone(),
        vote_account: r.vote_account.clone(),
        activated_stake: r.activated_stake.max(0) as u64,
        commission: r.commission.clamp(0, 100) as u8,
        last_vote: r.last_vote.max(0) as u64,
        root_slot: r.root_slot.max(0) as u64,
        assigned_slots: r.assigned_slots.max(0) as u64,
        produced_blocks: r.produced_blocks.max(0) as u64,
        missing_slots: r.missing_slots.max(0) as u64,
        production_rate: r.production_rate,
    }).collect();
    let assessments = assess_validators(current_slot, &observations);
    Ok(assessments.iter().zip(&observations).map(|(a, o)| explain(a, o, current_slot)).collect())
}

/// Differentiator: explainable score + stake-at-risk + attestation snapshot.
async fn validators_explain(
    State(state): State<ApiState>,
    Query(query): Query<LimitQuery>,
) -> Result<Json<Vec<ScoreExplanation>>, (StatusCode, String)> {
    let limit = query.limit.unwrap_or(100).clamp(1, 1000);
    Ok(Json(compute_explanations(&state, limit).await?))
}

/// Anchor attestation program (devnet). Source: anchor/ in the repo.
/// Deployed on devnet 2026-12-31. Deploy tx: 24zTL83JDujL8zEGmw4dyqa935vEGM9oTCUdSBU4fexXSiGxB4Biv5Li4Es8eeYC2Po6DXBajgQTriwJyQkFKA7S
/// First attestation tx: 4EySpgqfWcaiXphMnmxQm9TrZHGKgQqStX1cLUGLrtibtD2xCUQioJXSsqmdEw7J2GYxe8wTgF91yFejPA6s1jp2 (PDA ABVaKfYpkb8TcauA3p3PveYSbu5HXeNLfGDuG4vTQajr).
pub const ANCHOR_PROGRAM_ID: &str = "C3JWsHHVLGDrXG8JTbQRVpLa85LKQrrFzH1KMqcZKzYN";

/// One validator's attestation snapshot: canonical payload, its SHA-256,
/// and the exact fields the Anchor `record_attestation` instruction anchors.
async fn validator_attestation(
    State(state): State<ApiState>,
    Path(identity): Path<String>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let explanations = compute_explanations(&state, 1000).await?;
    let found = explanations.into_iter().find(|e| e.identity == identity);
    match found {
        Some(e) => {
            // payload = v1|identity|vote|score|slot|stake|commission|stake_at_risk
            let parts: Vec<&str> = e.snapshot_payload.split('|').collect();
            let field = |i: usize| parts.get(i).copied().unwrap_or("");
            Ok(Json(json!({
                "identity": e.identity,
                "grade": e.grade,
                "score": e.score,
                "verdict": e.verdict,
                "reasons": e.reasons,
                "weakest_component": e.weakest_component,
                "stake_at_risk_lamports": e.stake_at_risk_lamports,
                "snapshot_payload": e.snapshot_payload,
                "snapshot_hash": e.snapshot_hash,
                "hash_algorithm": "SHA-256",
                "verify": "sha256(snapshot_payload) == snapshot_hash",
                "anchor": {
                    "program_id": ANCHOR_PROGRAM_ID,
                    "cluster": "devnet",
                    "deployment_status": "live-devnet",
                    "deploy_tx": "24zTL83JDujL8zEGmw4dyqa935vEGM9oTCUdSBU4fexXSiGxB4Biv5Li4Es8eeYC2Po6DXBajgQTriwJyQkFKA7S",
                    "first_attestation_tx": "4EySpgqfWcaiXphMnmxQm9TrZHGKgQqStX1cLUGLrtibtD2xCUQioJXSsqmdEw7J2GYxe8wTgF91yFejPA6s1jp2",
                    "first_attestation_pda": "ABVaKfYpkb8TcauA3p3PveYSbu5HXeNLfGDuG4vTQajr",
                    "instruction": "record_attestation",
                    "pda_seeds": ["attestation", "validator_identity", "slot_le_bytes"],
                    "fields": {
                        "validator_identity": field(1),
                        "vote_account": field(2),
                        "score_bps": (e.score * 100.0).round() as u64,
                        "slot": field(4).parse::<u64>().unwrap_or(0),
                        "activated_stake_lamports": field(5).parse::<u64>().unwrap_or(0),
                        "commission": field(6).parse::<u64>().unwrap_or(0),
                        "stake_at_risk_lamports": e.stake_at_risk_lamports,
                    },
                    "note": "Program is live on Solana devnet; first attestation recorded and finalized. Verify on Solana Explorer with cluster=devnet."
                },
                "data_sources": {
                    "stake_commission_slot": "real RPC",
                    "score_stake_at_risk": "calculated",
                    "grade_verdict_reasons": "engine-generated"
                }
            })))
        }
        None => Err((
            StatusCode::NOT_FOUND,
            "Validator not in the current tracked snapshot".to_string(),
        )),
    }
}

/// Wallet risk from Webacy (external API, free tier).
/// Simple words: give a wallet address, Webacy says how risky it looks.
/// Honest states only: no API key -> configured:false and NO fake score;
/// Webacy still analysing (202) -> status "pending"; rate limited (429)
/// -> status "rate_limited". Successful answers are cached for 1 hour so
/// we stay well inside the free tier. The key stays server-side in the
/// WEBACY_API_KEY env var and is never sent to the browser.
async fn wallet_risk(
    State(state): State<ApiState>,
    Path(address): Path<String>,
) -> (StatusCode, Json<serde_json::Value>) {
    let address = address.trim().to_string();
    let valid = (32..=44).contains(&address.len())
        && address.chars().all(|c| "123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz".contains(c));
    if !valid {
        return (StatusCode::BAD_REQUEST, Json(json!({
            "configured": true, "source": "webacy", "status": "invalid_address",
            "address": address,
            "message": "That does not look like a Solana wallet address."
        })));
    }

    let api_key = env::var("WEBACY_API_KEY").unwrap_or_default();
    if api_key.trim().is_empty() {
        return (StatusCode::OK, Json(json!({
            "configured": false, "source": "webacy", "status": "not_configured",
            "address": address, "chain": "sol",
            "message": "Webacy wallet-risk is not configured yet (free API key pending). No risk score is shown rather than a made-up one."
        })));
    }

    let cache_key = format!("wallet-risk:{address}");
    if let Some(v) = state.cached_for(&cache_key, 3600) {
        return (StatusCode::OK, Json(v));
    }

    let client = match reqwest::Client::builder().timeout(Duration::from_secs(10)).build() {
        Ok(c) => c,
        Err(_) => return (StatusCode::OK, Json(json!({
            "configured": true, "source": "webacy", "status": "error", "address": address,
            "message": "Could not start the Webacy request. Try again shortly."
        }))),
    };
    let resp = client
        .get(format!("https://api.webacy.com/addresses/{address}?chain=sol"))
        .header("x-api-key", api_key.trim())
        .send()
        .await;

    let resp = match resp {
        Ok(r) => r,
        Err(_) => return (StatusCode::OK, Json(json!({
            "configured": true, "source": "webacy", "status": "error", "address": address,
            "message": "Webacy could not be reached. Try again shortly."
        }))),
    };

    match resp.status().as_u16() {
        202 => (StatusCode::OK, Json(json!({
            "configured": true, "source": "webacy", "status": "pending",
            "address": address, "chain": "sol",
            "message": "Webacy is still analysing this wallet. Check again in a minute."
        }))),
        429 => (StatusCode::OK, Json(json!({
            "configured": true, "source": "webacy", "status": "rate_limited",
            "address": address, "chain": "sol",
            "message": "Webacy free-tier limit hit for now. Cached results still show; new wallets can be checked later."
        }))),
        200..=299 => {
            let body: serde_json::Value = resp.json().await.unwrap_or_default();
            // Webacy field names have shifted between versions; read both
            // spellings and only pass through values that are really there.
            let pick = |keys: &[&str]| keys.iter().find_map(|k| body.get(*k)).cloned();
            let count_obj = body.get("count").cloned().unwrap_or_default();
            let count_num = |keys: &[&str]| keys.iter()
                .find_map(|k| count_obj.get(*k).or_else(|| body.get(*k)))
                .and_then(|v| v.as_i64());
            let issues: Vec<serde_json::Value> = body.get("issues")
                .and_then(|v| v.as_array())
                .map(|arr| arr.iter().take(10).map(|i| json!({
                    "name": i.get("name").or_else(|| i.get("title")).or_else(|| i.get("description")),
                    "severity": i.get("severity").or_else(|| i.get("risk")),
                })).collect())
                .unwrap_or_default();
            let result = json!({
                "configured": true, "source": "webacy", "status": "ok",
                "address": address, "chain": "sol",
                "overall_risk": pick(&["overallRisk", "overall_risk", "riskScore", "risk_score"]),
                "count": count_obj.get("total").cloned()
                    .or_else(|| if count_obj.is_number() { Some(count_obj.clone()) } else { None }),
                "medium": count_num(&["medium", "mediumCount"]),
                "high": count_num(&["high", "highCount"]),
                "issues": issues,
                "is_contract": pick(&["isContract", "is_contract"]),
                "analyzed_at": pick(&["analyzed_at", "analyzedAt", "updatedAt", "updated_at"]),
                "data_source": "Webacy risk-intelligence API (external)"
            });
            state.store(&cache_key, result.clone());
            (StatusCode::OK, Json(result))
        }
        code => (StatusCode::OK, Json(json!({
            "configured": true, "source": "webacy", "status": "error",
            "address": address, "chain": "sol",
            "message": format!("Webacy returned HTTP {code}. No risk score is shown rather than a made-up one.")
        }))),
    }
}

/// Machine-readable description of the public read-only API.
async fn openapi() -> Json<serde_json::Value> {
    let route = |summary: &str| json!({ "get": { "summary": summary, "responses": { "200": { "description": "OK" } } } });
    Json(json!({
        "openapi": "3.0.3",
        "info": {
            "title": "Solana Validator Reliability API",
            "version": "1.0.0",
            "description": "Public read-only API: explainable validator reliability scores, reasons, stake-at-risk and SHA-256 attestation snapshots. Stake/commission/slot are real Solana RPC data; score/stake-at-risk are calculated; grade/verdict/reasons are engine-generated. No API key. Responses cached ~20s; poll gently."
        },
        "servers": [{ "url": "https://solana-validator.onrender.com" }],
        "paths": {
            "/api/health": route("Liveness"),
            "/api/dashboard/summary": route("Cluster summary + mean reliability"),
            "/api/validators": route("Latest validator observations (?limit=1..1000)"),
            "/api/validators/explain": route("Grade, verdict, reasons, stake-at-risk, snapshot hash (?limit=1..1000)"),
            "/api/validators/{identity}/attestation": route("One validator attestation snapshot + Anchor fields"),
            "/api/validators/{identity}/history": route("Validator production history (?limit=1..500)"),
            "/api/anomalies": route("Anomaly feed (?limit=1..500)"),
            "/api/incidents": route("Correlated incidents (?limit=1..500)"),
            "/api/agents": route("Collector agent heartbeats"),
            "/api/rpc/summary": route("RPC endpoint health summary"),
            "/api/metrics/timeseries": route("Cluster time series (?hours=1..168)"),
            "/api/wallet-risk/{address}": route("Wallet risk via Webacy API (external source; configured:false until free WEBACY_API_KEY is set, never fake data)"),
            "/api/openapi.json": route("This OpenAPI description")
        }
    }))
}

async fn metrics_timeseries(
    State(state): State<ApiState>,
    Query(query): Query<MetricsQuery>,
) -> Result<Json<Vec<crate::storage::postgres::MetricTimeseriesRow>>, (StatusCode, String)> {
    let hours = query.hours.unwrap_or(24).clamp(1, 168);

    let result = state
        .database
        .get_metrics_timeseries(hours)
        .await
        .map_err(internal_error)?;

    Ok(Json(result))
}

fn cors_layer() -> CorsLayer {
    // Public read-only API: any origin may GET. All data served is public
    // mainnet data + derived scores; there are no write routes and no
    // credentials/cookies involved, so permissive CORS is safe here and
    // lets wallets/dashboards use the SDK straight from the browser.
    CorsLayer::new()
        .allow_origin(AllowOrigin::any())
        .allow_methods([axum::http::Method::GET])
}

pub async fn run_api(database: Database) -> Result<()> {
    let bind_address = env::var("HTTP_BIND_ADDR").unwrap_or_else(|_| format!("0.0.0.0:{}", env::var("PORT").unwrap_or_else(|_| "8080".to_string())));

    
    let state = ApiState { database, cache: Arc::new(Mutex::new(HashMap::new())) };

    // Public read-only API (see #/api docs page + sdk/). No write routes.
    let public_routes = Router::new()
        .route("/dashboard/summary", get(dashboard_summary))
        .route("/agents", get(list_agents))
        .route("/validators", get(list_validators))
        .route("/validators/explain", get(validators_explain))
        .route("/validators/{identity}/attestation", get(validator_attestation))
        .route("/validators/{identity}/history", get(validator_history))
        .route("/anomalies", get(list_anomalies))
        .route("/incidents", get(list_incidents))
        .route("/rpc/summary", get(rpc_summary))
        .route("/metrics/timeseries", get(metrics_timeseries))
        .route("/wallet-risk/{address}", get(wallet_risk))
        .with_state(state.clone());

    let app = Router::new()
        .fallback_service(ServeDir::new("frontend/dist").fallback(ServeFile::new("frontend/dist/index.html")))
        .route("/api/health", get(health))
        .route("/api/openapi.json", get(openapi))
        .nest("/api", public_routes)
        .layer(cors_layer());

    // Warm cache so first visitor does not pay the heavy query.
    { let st = state.clone(); tokio::spawn(async move {
        if let Ok(v) = st.database.get_dashboard_summary().await { st.store("summary", v); }
        if let Ok(rows) = st.database.get_latest_validators(100).await {
            st.store("validators:100", serde_json::to_value(rows).unwrap_or_default()); }
    }); }
    // Keep-alive: Render free sleeps after ~15min idle; ping own public URL every 10min.
    if let Ok(base) = env::var("RENDER_EXTERNAL_URL") {
        tokio::spawn(async move {
            let client = reqwest::Client::new();
            loop {
                tokio::time::sleep(Duration::from_secs(600)).await;
                let _ = client.get(format!("{base}/api/health")).send().await;
            }
        });
    }
    let listener = tokio::net::TcpListener::bind(&bind_address)
        .await
        .with_context(|| format!("Could not bind HTTP API to {bind_address}"))?;

    println!("Axum REST API listening on http://{bind_address}");

    axum::serve(listener, app)
        .await
        .context("Axum HTTP server failed")?;

    Ok(())
}
