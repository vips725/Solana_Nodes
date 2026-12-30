// Validator Reliability SDK — zero-dependency JavaScript client.
// Simple words: copy this file into your project, then ask our public API
// "how reliable is this validator, and why?" in one line.
//
//   import { ValidatorReliability } from './validator-reliability.js'
//   const vr = new ValidatorReliability()
//   const top = await vr.explain({ limit: 10 })
//   const one = await vr.attestation('<validator identity>')
//   const ok = await vr.verifySnapshot(one.snapshot_payload, one.snapshot_hash)
//
// The API is public and read-only (no key). Responses are cached ~20s
// server-side. Data labels: stake/commission/slot are real Solana RPC data;
// score/stake-at-risk are calculated; grade/verdict/reasons are
// engine-generated. Always verify before staking — this is not financial advice.

export const DEFAULT_BASE_URL = 'https://solana-validator.onrender.com'

export class ValidatorReliability {
  constructor(baseUrl = DEFAULT_BASE_URL, fetchImpl = globalThis.fetch) {
    this.baseUrl = baseUrl.replace(/\/$/, '')
    this.fetch = fetchImpl
  }

  async #get(path) {
    const res = await this.fetch(this.baseUrl + path)
    if (!res.ok) throw new Error(`ValidatorReliability API ${res.status} on ${path}`)
    return res.json()
  }

  /** Liveness: { status: 'ok', service } */
  health() { return this.#get('/api/health') }

  /** Cluster summary: epoch, slot, vote accounts, mean reliability. */
  summary() { return this.#get('/api/dashboard/summary') }

  /** Latest validator observations (real RPC fields + reliability_score). */
  validators({ limit = 100 } = {}) { return this.#get(`/api/validators?limit=${limit}`) }

  /**
   * The differentiator: grade, verdict, weakest-first reasons,
   * stake-at-risk and the SHA-256 snapshot proof per validator.
   */
  explain({ limit = 100 } = {}) { return this.#get(`/api/validators/explain?limit=${limit}`) }

  /** One validator's attestation snapshot (payload + hash + Anchor fields). */
  attestation(identity) {
    return this.#get(`/api/validators/${encodeURIComponent(identity)}/attestation`)
  }

  /** Production history snapshots for one validator. */
  history(identity, { limit = 100 } = {}) {
    return this.#get(`/api/validators/${encodeURIComponent(identity)}/history?limit=${limit}`)
  }

  /** Anomalies / incidents detected by the engine. */
  anomalies({ limit = 100 } = {}) { return this.#get(`/api/anomalies?limit=${limit}`) }
  incidents({ limit = 100 } = {}) { return this.#get(`/api/incidents?limit=${limit}`) }

  /** Collector agents + RPC endpoint health. */
  agents() { return this.#get('/api/agents') }
  rpcSummary() { return this.#get('/api/rpc/summary') }

  /** Cluster time series (vote accounts, delinquents) for charts. */
  timeseries({ hours = 24 } = {}) { return this.#get(`/api/metrics/timeseries?hours=${hours}`) }

  /** OpenAPI description of every public route. */
  openapi() { return this.#get('/api/openapi.json') }

  /**
   * Recompute SHA-256(payload) locally and compare with the published hash.
   * Works in browsers and Node 18+ (WebCrypto). Returns true only on match.
   */
  async verifySnapshot(payload, expectedHash) {
    const buf = await globalThis.crypto.subtle.digest(
      'SHA-256', new TextEncoder().encode(payload))
    const hex = [...new Uint8Array(buf)]
      .map(b => b.toString(16).padStart(2, '0')).join('')
    return hex === expectedHash
  }
}

export default ValidatorReliability
