// Validator profile page (#/validators/<identity>).
// Simple words: one validator's full report card — grade, reasons, proof, history.
import { useEffect, useState } from 'react'
import { Badge } from '../components/ui/badge'
import { Card, CardTitle } from '../components/ui/card'
import { fmt, pct, sol, get, loadValidators, voteLag, SourceTag, WalletRiskBadge } from '../shared'

// Tiny line chart of block production over time. No chart library needed.
function Sparkline({ points }) {
  if (points.length < 2) return null
  const w = 560, h = 110, pad = 8
  const xs = i => pad + (i / (points.length - 1)) * (w - pad * 2)
  const ys = v => h - pad - (Math.min(100, Math.max(0, v)) / 100) * (h - pad * 2)
  const line = points.map((v, i) => `${xs(i).toFixed(1)},${ys(v).toFixed(1)}`).join(' ')
  return <svg className="spark" viewBox={`0 0 ${w} ${h}`} role="img"
    aria-label={`Block production over the last ${points.length} snapshots, latest ${points[points.length - 1].toFixed(1)} percent`}>
    <line x1={pad} y1={ys(100)} x2={w - pad} y2={ys(100)} className="spark-grid" />
    <line x1={pad} y1={ys(50)} x2={w - pad} y2={ys(50)} className="spark-grid" />
    <line x1={pad} y1={ys(0)} x2={w - pad} y2={ys(0)} className="spark-grid" />
    <polyline points={line} className="spark-line" />
    <circle cx={xs(points.length - 1)} cy={ys(points[points.length - 1])} r="4" className="spark-dot" />
  </svg>
}

function Metric({ label, value, kind, note }) {
  return <div className="metric">
    <small>{label} <SourceTag kind={kind} /></small>
    <div className="mono">{value}</div>
    {note && <span>{note}</span>}
  </div>
}

export default function Profile({ identity }) {
  const [d, setD] = useState(null)
  const [history, setHistory] = useState(null)
  const [err, setErr] = useState(false)
  const [copied, setCopied] = useState('')

  useEffect(() => {
    let on = true
    setD(null); setHistory(null); setErr(false)
    loadValidators().then(x => { if (on) setD(x) }).catch(() => { if (on) setErr(true) })
    get(`/api/validators/${encodeURIComponent(identity)}/history?limit=120`)
      .then(h => { if (on) setHistory(h) })
      .catch(() => { if (on) setHistory([]) })
    return () => { on = false }
  }, [identity])

  const v = d?.vals.find(x => x.identity === identity)
  const e = d?.exp[identity]
  const currentSlot = d?.sum?.cluster?.current_slot
  const lag = v ? voteLag(v, currentSlot) : null
  const rootLag = v && currentSlot ? Math.max(0, currentSlot - v.root_slot) : null
  const copy = (text, key) => { navigator.clipboard?.writeText(text); setCopied(key) }

  // History comes newest-first; chart wants oldest-first, production as 0-100.
  const prodPoints = (history || [])
    .filter(h => h.production_rate != null)
    .map(h => Math.min(100, h.production_rate > 1 ? h.production_rate : h.production_rate * 100))
    .reverse()

  return <div className="wrap page">
    <a className="backlink" href="#/validators">← Back to Validator Explorer</a>

    {!d && !err && <p className="state">Loading validator profile…</p>}
    {err && <p className="state">Could not load this profile. The server may be waking up — refresh in a few seconds.</p>}

    {d && !v && <div className="notice">
      <h2 className="page-title">Not in the current snapshot</h2>
      <p className="lede">This identity is not among the {fmt(d.vals.length)} validators the API returned
        {d.sum?.validator_count ? ` (of ${fmt(d.sum.validator_count)} tracked)` : ''}, so there is no live
        grade for it right now. Any recorded history for it is shown below.</p>
      <p className="mut id" style={{ wordBreak: 'break-all' }}>{identity}</p>
    </div>}

    {v && <>
      <div className="profile-head">
        <div>
          <div className="eyebrow">Validator profile</div>
          <h2 className="page-title">{e?.verdict || 'Reliability detail'}</h2>
          <p className="mut id breakall">
            Identity {v.identity}
            <button className="copy" aria-label="Copy identity" onClick={() => copy(v.identity, 'id')}>
              {copied === 'id' ? '✓ copied' : '⧉ copy'}</button>
          </p>
          <p className="mut id breakall">
            Vote account {v.vote_account}
            <button className="copy" aria-label="Copy vote account" onClick={() => copy(v.vote_account, 'vote')}>
              {copied === 'vote' ? '✓ copied' : '⧉ copy'}</button>
          </p>
          <WalletRiskBadge address={v.identity} label="Operator wallet risk" />
          <WalletRiskBadge address={v.vote_account} label="Vote account risk" />
        </div>
        {e && <div className="gradebox">
          <Badge className={e.grade}>Grade {e.grade}</Badge>
          <div className="score big">{e.score.toFixed(1)}<small> /100</small></div>
          <SourceTag kind="engine" />
        </div>}
      </div>

      <div className="metrics">
        <Metric label="Reliability score" kind="calc"
          value={(e?.score ?? v.reliability_score) == null ? '—' : (e?.score ?? v.reliability_score).toFixed(1) + ' / 100'}
          note="production 60% · vote 25% · root 15%" />
        <Metric label="Activated stake" kind="rpc" value={sol(v.activated_stake)} />
        <Metric label="Stake at risk" kind="calc"
          value={e ? sol(e.stake_at_risk_lamports) : '—'}
          note="stake × reliability gap" />
        <Metric label="Commission" kind="rpc" value={v.commission + '%'} />
        <Metric label="Block production" kind="calc" value={pct(v.production_rate)}
          note={`${fmt(v.produced_blocks)} produced / ${fmt(v.assigned_slots)} assigned / ${fmt(v.missing_slots)} missed`} />
        <Metric label="Vote lag" kind="calc" value={lag == null ? '—' : fmt(lag) + ' slots'}
          note={`last vote ${fmt(v.last_vote)}`} />
        <Metric label="Root lag" kind="calc" value={rootLag == null ? '—' : fmt(rootLag) + ' slots'}
          note={`root slot ${fmt(v.root_slot)}`} />
        <Metric label="Weakest component" kind="engine" value={e?.weakest_component || '—'} />
      </div>

      <div className="grid profile-grid">
        <Card>
          <CardTitle>Why this score <SourceTag kind="engine" /></CardTitle>
          <p className="mut" style={{ marginBottom: 10 }}>Weakest reason first, in plain words.</p>
          {e?.reasons?.length
            ? e.reasons.map((r, i) => <div className="reason" key={i}>{r}</div>)
            : <div className="reason">No weaknesses detected in the current window.</div>}
          {e && <>
            <h3 style={{ fontSize: 16, marginTop: 22 }}>Snapshot proof (SHA-256) <SourceTag kind="engine" /></h3>
            <div className="hash">{e.snapshot_hash}</div>
            <p className="mut" style={{ marginTop: 8 }}>Hash of the canonical snapshot payload below.
              Anyone can recompute it in the browser on the Attestation page; the Anchor program anchors this same payload on-chain.</p>
            <div className="hash" style={{ marginTop: 8 }}>{e.snapshot_payload}</div>
          </>}
        </Card>

        <Card>
          <CardTitle>History <SourceTag kind="agent" /></CardTitle>
          {history == null && <p className="mut">Loading history…</p>}
          {history && history.length === 0 && <p className="mut">No history recorded for this validator yet.</p>}
          {history && history.length > 0 && <>
            {prodPoints.length >= 2
              ? <><p className="mut">Block production % over the last {fmt(prodPoints.length)} snapshots <SourceTag kind="calc" /></p>
                <Sparkline points={prodPoints} /></>
              : <p className="mut">Production not judged yet — too few assigned leader slots in the recorded window.</p>}
            <div className="tblwrap" style={{ marginTop: 14 }}><table className="mini">
              <thead><tr><th>Time</th><th>Assigned</th><th>Produced</th><th>Missed</th><th>Production</th></tr></thead>
              <tbody>{history.slice(0, 12).map((h, i) => <tr key={i}>
                <td className="mono">{new Date(h.timestamp).toLocaleString()}</td>
                <td className="mono">{fmt(h.assigned_slots)}</td>
                <td className="mono">{fmt(h.produced_blocks)}</td>
                <td className="mono">{fmt(h.missing_slots)}</td>
                <td className="mono">{pct(h.production_rate)}</td>
              </tr>)}</tbody>
            </table></div>
            <p className="mut" style={{ marginTop: 10 }}>Latest {fmt(Math.min(12, history.length))} of {fmt(history.length)} snapshots loaded, newest first.</p>
          </>}
        </Card>
      </div>
    </>}

    {d && !v && history && history.length > 0 && <Card style={{ marginTop: 20 }}>
      <CardTitle>History <SourceTag kind="agent" /></CardTitle>
      <div className="tblwrap"><table className="mini">
        <thead><tr><th>Time</th><th>Assigned</th><th>Produced</th><th>Missed</th><th>Production</th></tr></thead>
        <tbody>{history.slice(0, 12).map((h, i) => <tr key={i}>
          <td className="mono">{new Date(h.timestamp).toLocaleString()}</td>
          <td className="mono">{fmt(h.assigned_slots)}</td>
          <td className="mono">{fmt(h.produced_blocks)}</td>
          <td className="mono">{fmt(h.missing_slots)}</td>
          <td className="mono">{pct(h.production_rate)}</td>
        </tr>)}</tbody>
      </table></div>
    </Card>}
  </div>
}
