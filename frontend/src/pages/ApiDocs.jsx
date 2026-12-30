// Public API + SDK docs page (#/api).
// Simple words: other apps can ask our engine "how reliable is this
// validator and why?" — here is every route, with a live try-it button
// that calls the real API from this page.
import { useState } from 'react'
import { Card, CardTitle } from '../components/ui/card'
import { SourceTag } from '../shared'

const BASE = 'https://solana-validator.onrender.com'

const ROUTES = [
  ['GET', '/api/health', 'Liveness check.', 'agent'],
  ['GET', '/api/dashboard/summary', 'Cluster epoch/slot, vote accounts, mean reliability.', 'rpc'],
  ['GET', '/api/validators?limit=100', 'Latest validator observations: stake, commission, votes, production.', 'rpc'],
  ['GET', '/api/validators/explain?limit=100', 'Grade, verdict, weakest-first reasons, stake-at-risk, SHA-256 snapshot.', 'engine'],
  ['GET', '/api/validators/{identity}/attestation', 'One validator snapshot payload + hash + Anchor attestation fields.', 'engine'],
  ['GET', '/api/validators/{identity}/history?limit=100', 'Recorded production history for one validator.', 'agent'],
  ['GET', '/api/anomalies?limit=100', 'Anomaly feed detected by the engine.', 'engine'],
  ['GET', '/api/incidents?limit=100', 'Correlated incidents across agents.', 'engine'],
  ['GET', '/api/agents', 'Collector agent heartbeats.', 'agent'],
  ['GET', '/api/rpc/summary', 'RPC endpoint success/latency summary.', 'agent'],
  ['GET', '/api/metrics/timeseries?hours=24', 'Cluster time series for charts (max 168h).', 'rpc'],
  ['GET', '/api/openapi.json', 'Machine-readable OpenAPI description of this API.', 'engine'],
]

const SDK_EXAMPLE = `import { ValidatorReliability } from './validator-reliability.js'

const vr = new ValidatorReliability() // public API, no key needed

// Top validators, explained in plain words
const explained = await vr.explain({ limit: 10 })
for (const v of explained) {
  console.log(v.grade, v.score.toFixed(1), v.verdict)
  console.log('  why:', v.reasons[0] ?? 'no weaknesses detected')
}

// Verify a score snapshot yourself — do not trust our server
const snap = await vr.attestation(explained[0].identity)
const ok = await vr.verifySnapshot(snap.snapshot_payload, snap.snapshot_hash)
console.log('snapshot verified:', ok)`

const CURL_EXAMPLE = `curl ${BASE}/api/validators/explain?limit=5

# one validator's attestation snapshot
curl ${BASE}/api/validators/<identity>/attestation

# recompute the proof locally
printf '%s' '<snapshot_payload>' | sha256sum   # == snapshot_hash`

export default function ApiDocs() {
  const [result, setResult] = useState(null)
  const [busy, setBusy] = useState('')

  const tryIt = async (path) => {
    setBusy(path); setResult(null)
    try {
      const res = await fetch(path.replace('{identity}', ''))
      const json = await res.json()
      const text = JSON.stringify(json, null, 2)
      setResult({ path, ok: res.ok, text: text.length > 4000 ? text.slice(0, 4000) + '\n… (truncated)' : text })
    } catch (e) {
      setResult({ path, ok: false, text: String(e) })
    } finally { setBusy('') }
  }

  return <div className="wrap page">
    <div className="eyebrow">Public API + SDK</div>
    <h2 className="page-title">Build on explainable reliability</h2>
    <p className="lede">Wallets, staking dashboards and bots can ask one question —
      <i> how reliable is this validator, and why?</i> — and get a grade, plain-words
      reasons, stake-at-risk and a verifiable snapshot hash. Public, read-only, no API key.
      Responses are cached about 20 seconds; please poll gently (30s+).</p>

    <div className="metrics">
      <div className="metric"><small>Base URL <SourceTag kind="agent" /></small>
        <div className="mono breakall" style={{ fontSize: 15 }}>{BASE}</div>
        <span>same service that powers this dashboard</span></div>
      <div className="metric"><small>Auth <SourceTag kind="engine" /></small>
        <div className="mono">none</div><span>public read-only GET routes</span></div>
      <div className="metric"><small>Cache <SourceTag kind="calc" /></small>
        <div className="mono">~20s</div><span>server-side; data refreshes every 60s</span></div>
      <div className="metric"><small>SDK <SourceTag kind="engine" /></small>
        <div className="mono">1 file, 0 deps</div>
        <span><a href="https://github.com/vips725/Solana_Nodes/blob/main/sdk/validator-reliability.js"
          target="_blank" rel="noopener">sdk/validator-reliability.js ↗</a></span></div>
    </div>

    <Card>
      <CardTitle>Routes <SourceTag kind="engine" /></CardTitle>
      <p className="mut" style={{ marginBottom: 10 }}>Every field is labelled by data reality:
        stake/commission/slot are <b>real RPC</b>, score and stake-at-risk are <b>calculated</b>,
        grade/verdict/reasons are <b>engine-generated</b>, heartbeats are <b>agent measurement</b>.
        No estimates are served as facts.</p>
      <div className="tblwrap"><table className="mini">
        <thead><tr><th>Route</th><th>What it returns</th><th>Source</th><th></th></tr></thead>
        <tbody>{ROUTES.map(([method, path, what, kind]) =>
          <tr key={path}>
            <td className="mono breakall">{method} {path}</td>
            <td>{what}</td>
            <td><SourceTag kind={kind} /></td>
            <td>{!path.includes('{identity}') &&
              <button className="copy" disabled={busy === path} onClick={() => tryIt(path)}>
                {busy === path ? '…' : 'try it'}</button>}</td>
          </tr>)}</tbody>
      </table></div>
      {result && <>
        <h3 style={{ fontSize: 16, marginTop: 20 }}>
          Live response — <span className="mono">{result.path}</span> {result.ok ? '✓' : '✗'}</h3>
        <div className="hash" style={{ whiteSpace: 'pre-wrap', maxHeight: 380, overflow: 'auto' }}>
          {result.text}</div>
      </>}
    </Card>

    <div className="grid profile-grid" style={{ marginTop: 20 }}>
      <Card>
        <CardTitle>JavaScript SDK <SourceTag kind="engine" /></CardTitle>
        <p className="mut" style={{ marginBottom: 10 }}>Copy one file, no dependencies,
          browser + Node 18+. Includes local snapshot verification.</p>
        <div className="hash" style={{ whiteSpace: 'pre-wrap' }}>{SDK_EXAMPLE}</div>
        <p className="mut" style={{ marginTop: 10 }}>
          <a href="https://github.com/vips725/Solana_Nodes/blob/main/sdk/validator-reliability.js"
            target="_blank" rel="noopener">Get the SDK file on GitHub ↗</a></p>
      </Card>
      <Card>
        <CardTitle>curl <SourceTag kind="agent" /></CardTitle>
        <p className="mut" style={{ marginBottom: 10 }}>Any language works — it is plain JSON over HTTPS.</p>
        <div className="hash" style={{ whiteSpace: 'pre-wrap' }}>{CURL_EXAMPLE}</div>
        <p className="mut" style={{ marginTop: 10 }}>
          Machine-readable spec: <a href="/api/openapi.json" target="_blank" rel="noopener">/api/openapi.json</a>.
          Webhooks are on the roadmap; today, poll <span className="mono">/explain</span> and
          diff the snapshot hash to detect score changes.</p>
      </Card>
    </div>
  </div>
}
