// Agents & RPC page (#/agents).
// Simple words: are our collector agents alive, and how fast / reliable is
// the Solana RPC they talk to? Data from /api/agents, /api/rpc/summary and
// /api/metrics/timeseries — all measured by the agent, nothing invented.
import { useEffect, useMemo, useState } from 'react'
import { Card, CardTitle } from '../components/ui/card'
import { Select } from '../components/ui/input'
import { fmt, get, SourceTag } from '../shared'

const ageText = sec => {
  if (sec == null || !isFinite(sec)) return '—'
  if (sec < 90) return Math.round(sec) + 's ago'
  if (sec < 5400) return Math.round(sec / 60) + 'm ago'
  if (sec < 172800) return (sec / 3600).toFixed(1) + 'h ago'
  return (sec / 86400).toFixed(1) + 'd ago'
}

// Plain-SVG line chart, auto-scaled to the data range. No chart library.
function LineChart({ points, color, label, format }) {
  if (points.length < 2) return <p className="mut">Not enough data points yet for a chart.</p>
  const w = 560, h = 130, pad = 10
  const vals = points.map(p => p.v)
  let min = Math.min(...vals), max = Math.max(...vals)
  if (max === min) { max += 1; min -= 1 }
  const xs = i => pad + (i / (points.length - 1)) * (w - pad * 2)
  const ys = v => h - pad - ((v - min) / (max - min)) * (h - pad * 2)
  const line = points.map((p, i) => `${xs(i).toFixed(1)},${ys(p.v).toFixed(1)}`).join(' ')
  const last = points[points.length - 1]
  return <>
    <svg className="spark" viewBox={`0 0 ${w} ${h}`} role="img"
      aria-label={`${label}: latest ${format(last.v)}, range ${format(min)} to ${format(max)}`}>
      {[0.25, 0.5, 0.75].map(f =>
        <line key={f} x1={pad} y1={h * f} x2={w - pad} y2={h * f} className="spark-grid" />)}
      <polyline points={line} className="spark-line" style={{ stroke: color }} />
      <circle cx={xs(points.length - 1)} cy={ys(last.v)} r="4" className="spark-dot" />
    </svg>
    <div className="chart-scale mut">
      <span>{new Date(points[0].t).toLocaleString()}</span>
      <span>min {format(min)} · max {format(max)} · latest <b>{format(last.v)}</b></span>
      <span>{new Date(last.t).toLocaleString()}</span>
    </div>
  </>
}

export default function Agents() {
  const [d, setD] = useState(null)
  const [err, setErr] = useState(false)
  const [hours, setHours] = useState(24)
  const [now, setNow] = useState(Date.now())

  useEffect(() => {
    let on = true
    const load = () => Promise.all([
      get('/api/agents'),
      get('/api/rpc/summary'),
      get(`/api/metrics/timeseries?hours=${hours}`),
    ]).then(([agents, rpc, series]) => {
      if (on) { setD({ agents, rpc, series, at: new Date() }); setErr(false) }
    }).catch(() => { if (on) setErr(true) })
    load()
    const t = setInterval(load, 30000)
    const tick = setInterval(() => setNow(Date.now()), 5000)
    return () => { on = false; clearInterval(t); clearInterval(tick) }
  }, [hours])

  const rpcTotals = useMemo(() => {
    if (!d?.rpc?.length) return null
    const total = d.rpc.reduce((s, r) => s + r.total_requests, 0)
    const ok = d.rpc.reduce((s, r) => s + r.successful_requests, 0)
    const weighted = d.rpc.reduce((s, r) =>
      s + (r.average_latency_ms ?? 0) * r.total_requests, 0)
    return {
      total, ok,
      successPct: total ? (ok / total) * 100 : null,
      avgLatency: total ? weighted / total : null,
    }
  }, [d])

  const online = d ? d.agents.filter(a => a.status === 'online').length : null
  const delinqPoints = (d?.series || [])
    .filter(p => p.average_delinquent_vote_accounts != null)
    .map(p => ({ t: p.bucket, v: p.average_delinquent_vote_accounts }))
  const votePoints = (d?.series || [])
    .filter(p => p.average_vote_accounts != null)
    .map(p => ({ t: p.bucket, v: p.average_vote_accounts }))
  const latestSlot = d?.series?.length ? d.series[d.series.length - 1].current_slot : null

  return <div className="wrap page">
    <div className="eyebrow">Agents &amp; RPC</div>
    <h2 className="page-title">The collectors behind the data</h2>
    <p className="lede">Agents poll Solana mainnet RPC and stream observations to the engine.
      Everything on this page is measured by those agents — heartbeat age is calculated in your
      browser from the last heartbeat the server recorded.</p>

    {err && !d && <p className="state">Could not load agent data. The server may be waking up — refresh in a few seconds.</p>}
    {!d && !err && <p className="state">Loading agent fleet…</p>}

    {d && <>
      <div className="metrics">
        <div className="metric"><small>Agents online <SourceTag kind="agent" /></small>
          <div className="mono">{fmt(online)} / {fmt(d.agents.length)}</div>
          <span>status recorded by the server</span></div>
        <div className="metric"><small>RPC success · last hour <SourceTag kind="calc" /></small>
          <div className="mono">{rpcTotals?.successPct == null ? '—' : rpcTotals.successPct.toFixed(2) + '%'}</div>
          <span>{rpcTotals ? `${fmt(rpcTotals.ok)} of ${fmt(rpcTotals.total)} requests` : 'no requests recorded'}</span></div>
        <div className="metric"><small>Avg RPC latency · last hour <SourceTag kind="calc" /></small>
          <div className="mono">{rpcTotals?.avgLatency == null ? '—' : rpcTotals.avgLatency.toFixed(0) + ' ms'}</div>
          <span>weighted by request count</span></div>
        <div className="metric"><small>Latest slot in series <SourceTag kind="rpc" /></small>
          <div className="mono">{fmt(latestSlot)}</div>
          <span>from {hours}h cluster timeseries</span></div>
      </div>

      <h2>Agent fleet <SourceTag kind="agent" /></h2>
      <p className="lede">One row per collector. “Online” is the server's stored status; heartbeat
        age is the honest freshness check.</p>
      <div className="tblwrap"><table>
        <thead><tr>
          <th>Agent</th><th>Region</th><th>Version</th><th>Status</th>
          <th>Heartbeat age <SourceTag kind="calc" /></th><th>Last heartbeat</th><th>First seen</th>
        </tr></thead>
        <tbody>
          {d.agents.length === 0 && <tr><td colSpan="7" className="state">No agents have ever reported in.</td></tr>}
          {d.agents.map(a => {
            const ageSec = (now - new Date(a.last_heartbeat_at).getTime()) / 1000
            const stale = a.status === 'online' && ageSec > 120
            return <tr key={a.agent_id}>
              <td className="mono">{a.agent_id}</td>
              <td>{a.region}</td>
              <td className="mono">{a.version}</td>
              <td><span className={`sev ${a.status === 'online' && !stale ? 'info' : 'critical'}`}>
                {stale ? 'stale' : a.status}</span>
                {stale && <div className="mut">status says online, heartbeat is old — treat as offline</div>}</td>
              <td className="mono">{ageText(ageSec)}</td>
              <td className="mono">{new Date(a.last_heartbeat_at).toLocaleString()}</td>
              <td className="mono">{new Date(a.first_seen_at).toLocaleString()}</td>
            </tr>
          })}
        </tbody>
      </table></div>

      <h2 style={{ marginTop: 40 }}>RPC endpoints <SourceTag kind="agent" /></h2>
      <p className="lede">Per endpoint + method, last hour only (that is the window the API
        aggregates). Success % is calculated from the agent's own request counts.</p>
      <div className="tblwrap"><table>
        <thead><tr>
          <th>Endpoint</th><th>Method</th><th>Requests</th><th>Success <SourceTag kind="calc" /></th>
          <th>Failed</th><th>Avg latency</th>
        </tr></thead>
        <tbody>
          {d.rpc.length === 0 && <tr><td colSpan="6" className="state">No RPC requests recorded in the last hour.</td></tr>}
          {[...d.rpc].sort((a, b) => (b.average_latency_ms ?? 0) - (a.average_latency_ms ?? 0)).map((r, i) => <tr key={i}>
            <td className="id breakall">{r.endpoint}</td>
            <td className="mono">{r.method}</td>
            <td className="mono">{fmt(r.total_requests)}</td>
            <td className="mono">{r.total_requests
              ? (r.successful_requests / r.total_requests * 100).toFixed(2) + '%'
              : '—'} <span className="mut">({fmt(r.successful_requests)} ok)</span></td>
            <td className="mono">{fmt(r.failed_requests)}</td>
            <td className="mono">{r.average_latency_ms == null ? '—' : r.average_latency_ms.toFixed(1) + ' ms'}</td>
          </tr>)}
        </tbody>
      </table></div>

      <h2 style={{ marginTop: 40 }}>Cluster timeseries <SourceTag kind="rpc" /></h2>
      <p className="lede">5-minute buckets recorded by the agent from real RPC responses.</p>
      <div className="tools">
        <Select value={hours} onChange={x => setHours(+x.target.value)} aria-label="Timeseries window">
          <option value={6}>Last 6 hours</option>
          <option value={24}>Last 24 hours</option>
          <option value={72}>Last 3 days</option>
          <option value={168}>Last 7 days</option>
        </Select>
      </div>
      <div className="grid profile-grid">
        <Card>
          <CardTitle>Delinquent vote accounts <SourceTag kind="rpc" /></CardTitle>
          <p className="mut">Average per 5-minute bucket. Lower is healthier.</p>
          <LineChart points={delinqPoints} color="var(--amb)" label="Delinquent vote accounts"
            format={v => v.toFixed(1)} />
        </Card>
        <Card>
          <CardTitle>Current vote accounts <SourceTag kind="rpc" /></CardTitle>
          <p className="mut">Average per 5-minute bucket.</p>
          <LineChart points={votePoints} color="var(--cyan)" label="Current vote accounts"
            format={v => fmt(Math.round(v))} />
        </Card>
      </div>

      <p className="mut page-note">Updated {d.at.toLocaleTimeString()} · auto-refresh 30s ·
        heartbeat age ticks every 5s. RPC summary covers the last hour; timeseries covers the
        selected window in 5-minute buckets.</p>
    </>}
  </div>
}
