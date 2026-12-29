// Incident Intelligence page (#/incidents).
// Simple words: every problem the engine spotted, grouped into incidents,
// with the exact evidence that triggered it. Nothing here is invented —
// it all comes from /api/incidents and /api/anomalies.
import { useEffect, useMemo, useState } from 'react'
import { Input, Select } from '../components/ui/input'
import { fmt, short, get, SourceTag } from '../shared'

const PAGE = 50

// Why each code fires — copied from the real rules in src/intelligence/anomaly.rs
// and correlation.rs, so the page never claims a threshold the engine does not use.
const RULES = {
  LOW_BLOCK_PRODUCTION: 'Fires when block production < 90% (critical < 70%), with ≥ 20 assigned slots.',
  HIGH_VOTE_LAG: 'Fires when the last vote is > 128 slots behind the cluster (critical > 512).',
  HIGH_ROOT_LAG: 'Fires when the root slot is > 256 slots behind the cluster (critical > 1,024).',
  RPC_REQUEST_FAILED: 'Fires when an RPC request from the agent fails.',
  RPC_HIGH_LATENCY: 'Fires when an RPC request takes ≥ 2,000 ms.',
  RPC_LATENCY_SPIKE: 'Fires when latency > baseline mean + 3σ, > 2× the mean, and > 250 ms.',
  MULTI_AGENT_CORROBORATION: 'Fires when ≥ 2 independent agents report the same validator code within 120 seconds.',
}

// The `value` field means something different per code (see anomaly.rs).
function evidence(code, value) {
  if (value == null) return '—'
  if (code === 'LOW_BLOCK_PRODUCTION') return value.toFixed(2) + '% production'
  if (code === 'HIGH_VOTE_LAG') return fmt(Math.round(value)) + ' slots vote lag'
  if (code === 'HIGH_ROOT_LAG') return fmt(Math.round(value)) + ' slots root lag'
  if (code && code.startsWith('RPC_')) return value.toFixed(1) + ' ms latency'
  return 'value ' + value
}

// Validator entities are base58 identities; RPC entities look like
// "https://… / getSlot". Only link the ones that are real identities.
const isIdentity = s => typeof s === 'string' && /^[1-9A-HJ-NP-Za-km-z]{32,44}$/.test(s)

function Entity({ entity }) {
  if (isIdentity(entity))
    return <a className="id rowlink" href={`#/validators/${entity}`} title={entity}>{short(entity)}</a>
  return <span className="id breakall">{entity}</span>
}

const Sev = ({ s }) => <span className={`sev ${(s || 'info').toLowerCase()}`}>{s || 'info'}</span>

const ago = iso => {
  const sec = Math.max(0, (Date.now() - new Date(iso).getTime()) / 1000)
  if (sec < 90) return Math.round(sec) + 's ago'
  if (sec < 5400) return Math.round(sec / 60) + 'm ago'
  if (sec < 172800) return (sec / 3600).toFixed(1) + 'h ago'
  return (sec / 86400).toFixed(1) + 'd ago'
}

export default function Incidents() {
  const [d, setD] = useState(null)
  const [err, setErr] = useState(false)
  const [severity, setSeverity] = useState('')
  const [code, setCode] = useState('')
  const [q, setQ] = useState('')
  const [shownInc, setShownInc] = useState(PAGE)
  const [shownAnom, setShownAnom] = useState(PAGE)

  useEffect(() => {
    let on = true
    const load = () => Promise.all([
      get('/api/incidents?limit=200'),
      get('/api/anomalies?limit=300'),
    ]).then(([incs, anoms]) => {
      if (!on) return
      // Newest first; same-timestamp batches arrive id-ascending, so tie-break on id.
      anoms.sort((a, b) =>
        new Date(b.occurred_at) - new Date(a.occurred_at) || b.id - a.id)
      incs.sort((a, b) => new Date(b.last_seen) - new Date(a.last_seen))
      setD({ incs, anoms, at: new Date() }); setErr(false)
    }).catch(() => { if (on) setErr(true) })
    load()
    const t = setInterval(load, 30000)
    return () => { on = false; clearInterval(t) }
  }, [])
  useEffect(() => { setShownInc(PAGE); setShownAnom(PAGE) }, [severity, code, q])

  const codes = useMemo(() => {
    if (!d) return []
    return [...new Set([...d.incs, ...d.anoms].map(x => x.code))].sort()
  }, [d])

  const match = x =>
    (!severity || (x.severity || '').toLowerCase() === severity) &&
    (!code || x.code === code) &&
    (!q || (x.entity + ' ' + (x.message || x.latest_message || ''))
      .toLowerCase().includes(q.trim().toLowerCase()))
  const incs = d ? d.incs.filter(match) : []
  const anoms = d ? d.anoms.filter(match) : []
  const critical = d ? d.incs.filter(i => i.severity === 'critical').length : null
  const entities = d ? new Set(d.incs.map(i => i.entity)).size : null

  return <div className="wrap page">
    <div className="eyebrow">Incident Intelligence</div>
    <h2 className="page-title">What broke, and the proof</h2>
    <p className="lede">Incidents are the engine's own grouping of repeated anomalies over the last
      24 hours (same entity + same code) — not human-confirmed outages. Every row shows the exact
      evidence value that triggered it and the rule it crossed. Click a validator identity to open
      its profile.</p>

    <div className="metrics">
      <div className="metric"><small>Incident groups · 24h <SourceTag kind="engine" /></small>
        <div className="mono">{d ? fmt(d.incs.length) : '—'}</div>
        <span>grouped by entity + code</span></div>
      <div className="metric"><small>Critical groups <SourceTag kind="engine" /></small>
        <div className="mono">{critical == null ? '—' : fmt(critical)}</div>
        <span>highest severity in group</span></div>
      <div className="metric"><small>Entities affected <SourceTag kind="calc" /></small>
        <div className="mono">{entities == null ? '—' : fmt(entities)}</div>
        <span>distinct entities in groups</span></div>
      <div className="metric"><small>Anomaly events loaded <SourceTag kind="engine" /></small>
        <div className="mono">{d ? fmt(d.anoms.length) : '—'}</div>
        <span>newest events from the API (max 300)</span></div>
    </div>

    <div className="tools">
      <Input type="search" placeholder="Search entity or message…" value={q}
        onChange={x => setQ(x.target.value)} aria-label="Search incidents and anomalies" />
      <Select value={severity} onChange={x => setSeverity(x.target.value)} aria-label="Filter by severity">
        <option value="">All severities</option>
        <option value="critical">Critical</option>
        <option value="warning">Warning</option>
        <option value="info">Info</option>
      </Select>
      <Select value={code} onChange={x => setCode(x.target.value)} aria-label="Filter by code">
        <option value="">All codes</option>
        {codes.map(c => <option key={c} value={c}>{c}</option>)}
      </Select>
    </div>

    <h2 style={{ marginTop: 28 }}>Incidents <SourceTag kind="engine" /></h2>
    <p className="lede">Grouped over the last 24 hours, most recently seen first.</p>
    <div className="tblwrap"><table>
      <thead><tr>
        <th>Severity</th><th>Code</th><th>Entity</th><th>Latest evidence</th>
        <th>Events <SourceTag kind="calc" /></th><th>Reporters <SourceTag kind="calc" /></th>
        <th>First seen</th><th>Last seen</th>
      </tr></thead>
      <tbody>
        {!d && !err && <tr><td colSpan="8" className="state">Loading incidents…</td></tr>}
        {err && !d && <tr><td colSpan="8" className="state">Could not load incidents. The server may be waking up — refresh in a few seconds.</td></tr>}
        {d && incs.length === 0 && <tr><td colSpan="8" className="state">No incident groups match. That is good news — or the filters are too narrow.</td></tr>}
        {incs.slice(0, shownInc).map((i, n) => <tr key={n}>
          <td><Sev s={i.severity} /></td>
          <td className="mono">{i.code}</td>
          <td><Entity entity={i.entity} /></td>
          <td>{i.latest_message}
            {RULES[i.code] && <div className="mut">{RULES[i.code]}</div>}</td>
          <td className="mono">{fmt(i.event_count)}</td>
          <td className="mono">{fmt(i.reporter_count)} agent{i.reporter_count === 1 ? '' : 's'}</td>
          <td className="mono">{new Date(i.first_seen).toLocaleString()}<div className="mut">{ago(i.first_seen)}</div></td>
          <td className="mono">{new Date(i.last_seen).toLocaleString()}<div className="mut">{ago(i.last_seen)}</div></td>
        </tr>)}
      </tbody>
    </table></div>
    {incs.length > shownInc && <button className="morebtn" onClick={() => setShownInc(s => s + PAGE)}>
      Show {fmt(Math.min(PAGE, incs.length - shownInc))} more incidents</button>}

    <h2 style={{ marginTop: 40 }}>Anomaly feed <SourceTag kind="engine" /></h2>
    <p className="lede">Individual detections, newest first. The evidence value is what the engine
      measured from real RPC data at that moment.</p>
    <div className="tblwrap"><table>
      <thead><tr>
        <th>Time</th><th>Severity</th><th>Code</th><th>Entity</th>
        <th>What triggered it</th><th>Evidence <SourceTag kind="rpc" /></th>
        <th>Source</th><th>Agent <SourceTag kind="agent" /></th>
      </tr></thead>
      <tbody>
        {!d && !err && <tr><td colSpan="8" className="state">Loading anomalies…</td></tr>}
        {d && anoms.length === 0 && <tr><td colSpan="8" className="state">No anomaly events match.</td></tr>}
        {anoms.slice(0, shownAnom).map(a => <tr key={a.id}>
          <td className="mono">{new Date(a.occurred_at).toLocaleString()}<div className="mut">{ago(a.occurred_at)}</div></td>
          <td><Sev s={a.severity} /></td>
          <td className="mono">{a.code}</td>
          <td><Entity entity={a.entity} /></td>
          <td>{a.message}
            {RULES[a.code] && <div className="mut">{RULES[a.code]}</div>}</td>
          <td className="mono">{evidence(a.code, a.value)}</td>
          <td className="mono">{a.source}</td>
          <td className="mono">{a.agent_id}</td>
        </tr>)}
      </tbody>
    </table></div>
    {anoms.length > shownAnom && <button className="morebtn" onClick={() => setShownAnom(s => s + PAGE)}>
      Show {fmt(Math.min(PAGE, anoms.length - shownAnom))} more anomalies</button>}

    {d && <p className="mut page-note">
      Showing {fmt(Math.min(shownInc, incs.length))} of {fmt(incs.length)} incident groups and{' '}
      {fmt(Math.min(shownAnom, anoms.length))} of {fmt(anoms.length)} anomaly events after filters ·
      updated {d.at.toLocaleTimeString()} · auto-refresh 30s. Severity and grouping are
      engine-generated; evidence values are measured from real RPC responses by the agent.
    </p>}
  </div>
}
