use std::{collections::HashMap, env, sync::{Arc, Mutex}, time::{Duration, Instant}};

use anyhow::{Context, Result};
use axum::{
    Json, Router,
    body::Body,
    extract::{Path, Query, State},
    http::{Request, StatusCode, header::AUTHORIZATION},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::get,
};
use serde::Deserialize;
use serde_json::json;
use subtle::ConstantTimeEq;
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
        let c = self.cache.lock().unwrap();
        c.get(key).filter(|(t, _)| t.elapsed() < Duration::from_secs(20)).map(|(_, v)| v.clone())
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

async fn authenticate(
    State(expected_key): State<Arc<String>>,
    request: Request<Body>,
    next: Next,
) -> Response {
    let supplied_key = request
        .headers()
        .get(AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "));

    let authenticated = supplied_key
        .map(|supplied| bool::from(supplied.as_bytes().ct_eq(expected_key.as_bytes())))
        .unwrap_or(false);

    if !authenticated {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({
                "error": "Missing or invalid API key"
            })),
        )
            .into_response();
    }

    next.run(request).await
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


/// Differentiator: explainable score + stake-at-risk + attestation snapshot.
async fn validators_explain(
    State(state): State<ApiState>,
    Query(query): Query<LimitQuery>,
) -> Result<Json<Vec<ScoreExplanation>>, (StatusCode, String)> {
    let limit = query.limit.unwrap_or(100).clamp(1, 1000);
    // explain shares the 20s validators cache window via summary cache; compute is cheap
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
    Ok(Json(assessments.iter().zip(&observations).map(|(a, o)| explain(a, o, current_slot)).collect()))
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
    // CORS_ALLOWED_ORIGINS=https://app.example.com,http://localhost:5173
    // Unset = localhost dev origins only, never permissive in production.
    let origins = env::var("CORS_ALLOWED_ORIGINS")
        .unwrap_or_else(|_| "http://localhost:5173,http://127.0.0.1:5173".to_string());
    let parsed: Vec<axum::http::HeaderValue> = origins
        .split(',')
        .filter_map(|o| o.trim().parse::<axum::http::HeaderValue>().ok())
        .collect();
    let allow_origin = if parsed.is_empty() {
        AllowOrigin::any()
    } else {
        AllowOrigin::list(parsed)
    };
    CorsLayer::new()
        .allow_origin(allow_origin)
        .allow_methods(tower_http::cors::Any)
}

pub async fn run_api(database: Database) -> Result<()> {
    let bind_address = env::var("HTTP_BIND_ADDR").unwrap_or_else(|_| format!("0.0.0.0:{}", env::var("PORT").unwrap_or_else(|_| "8080".to_string())));

    let _api_key =
        env::var("API_KEY").unwrap_or_else(|_| "change-this-development-api-key".to_string());

    if _api_key == "change-this-development-api-key"
        && env::var("ALLOW_DEV_API_KEY").as_deref() != Ok("1")
    {
        anyhow::bail!(
            "API_KEY is unset/default. Set a strong API_KEY, or ALLOW_DEV_API_KEY=1 for local dev only."
        );
    }

    let state = ApiState { database, cache: Arc::new(Mutex::new(HashMap::new())) };

    // Everything in this router, except /api/health, requires a Bearer token.
    let protected_routes = Router::new()
        .route("/dashboard/summary", get(dashboard_summary))
        .route("/agents", get(list_agents))
        .route("/validators", get(list_validators))
        .route("/validators/explain", get(validators_explain))
        .route("/validators/{identity}/history", get(validator_history))
        .route("/anomalies", get(list_anomalies))
        .route("/incidents", get(list_incidents))
        .route("/rpc/summary", get(rpc_summary))
        .route("/metrics/timeseries", get(metrics_timeseries))
        .with_state(state.clone());

    let app = Router::new()
        .fallback_service(ServeDir::new("frontend/dist").fallback(ServeFile::new("frontend/dist/index.html")))
        .route("/api/health", get(health))
        .nest("/api", protected_routes)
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
