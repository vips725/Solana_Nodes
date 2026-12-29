// Validator Explorer page (#/validators).
// Simple words: the full searchable list of validators. Click one to open its profile.
import { useEffect, useMemo, useState } from 'react'
import { Badge } from '../components/ui/badge'
import { Input, Select } from '../components/ui/input'
import { fmt, pct, short, loadValidators, voteLag, SourceTag } from '../shared'

const PAGE = 100

export default function Explorer() {
  const [d, setD] = useState(null)
  const [err, setErr] = useState(false)
  const [q, setQ] = useState('')
  const [grade, setGrade] = useState('')
  const [status, setStatus] = useState('')
  const [sort, setSort] = useState(['stake', -1])
  const [shown, setShown] = useState(PAGE)

  useEffect(() => {
    let on = true
    const load = () => loadValidators().then(x => { if (on) { setD(x); setErr(false) } })
      .catch(() => { if (on) setErr(true) })
    load()
    const t = setInterval(load, 30000)
    return () => { on = false; clearInterval(t) }
  }, [])
  useEffect(() => { setShown(PAGE) }, [q, grade, status, sort])

  const currentSlot = d?.sum?.cluster?.current_slot
  const scoreOf = v => d?.exp[v.identity]?.score ?? v.reliability_score
  const gradeOf = v => d?.exp[v.identity]?.grade

  const rows = useMemo(() => {
    if (!d?.vals) return []
    const [k, dir] = sort
    const val = v => ({
      identity: v.identity,
      stake: v.activated_stake ?? -1,
      commission: v.commission ?? -1,
      prod: v.production_rate ?? -1,
      score: scoreOf(v) ?? -1,
      lag: voteLag(v, currentSlot) ?? -1,
    }[k])
    const needle = q.trim().toLowerCase()
    return d.vals.filter(v => {
      if (needle && !v.identity.toLowerCase().includes(needle) && !v.vote_account.toLowerCase().includes(needle)) return false
      if (grade && gradeOf(v) !== grade) return false
      if (status) {
        const lag = voteLag(v, currentSlot)
        if (status === 'sync' && !(lag != null && lag <= 32)) return false
        if (status === 'behind' && !(lag != null && lag > 256)) return false
      }
      return true
    }).sort((a, b) => {
      const va = val(a), vb = val(b)
      return (typeof va === 'string' ? va.localeCompare(vb) : va - vb) * dir
    })
  }, [d, q, grade, status, sort, currentSlot])

  const th = (k, label, kind) => (
    <th key={k} onClick={() => setSort(([ok, od]) => [k, ok === k ? -od : -1])}
      aria-sort={sort[0] === k ? (sort[1] === -1 ? 'descending' : 'ascending') : undefined}>
      {label}{sort[0] === k ? (sort[1] === -1 ? ' ↓' : ' ↑') : ''} <SourceTag kind={kind} />
    </th>
  )
  const tracked = d?.sum?.validator_count

  return <div className="wrap page">
    <div className="eyebrow">Validator Explorer</div>
    <h2 className="page-title">Every validator, explained</h2>
    <p className="lede">Search by identity or vote account, filter by grade or cluster lag, sort any column.
      Click a validator to open its full profile with reasons and snapshot proof.</p>

    <div className="tools">
      <Input type="search" placeholder="Search identity or vote account…" value={q}
        onChange={x => setQ(x.target.value)} aria-label="Search validators" />
      <Select value={grade} onChange={x => setGrade(x.target.value)} aria-label="Filter by grade">
        <option value="">All grades</option>
        {['A', 'B', 'C', 'D', 'F'].map(g => <option key={g} value={g}>Grade {g}</option>)}
      </Select>
      <Select value={status} onChange={x => setStatus(x.target.value)} aria-label="Filter by cluster lag">
        <option value="">Any status</option>
        <option value="sync">In sync (vote lag ≤ 32)</option>
        <option value="behind">Behind cluster (vote lag &gt; 256)</option>
      </Select>
      <Select value={sort[0]} onChange={x => setSort([x.target.value, x.target.value === 'commission' || x.target.value === 'lag' ? 1 : -1])}
        aria-label="Sort validators">
        <option value="stake">Sort: stake</option>
        <option value="score">Sort: reliability / grade</option>
        <option value="commission">Sort: commission</option>
        <option value="prod">Sort: production</option>
        <option value="lag">Sort: vote lag</option>
      </Select>
    </div>

    <div className="tblwrap"><table>
      <thead><tr>
        {th('identity', 'Validator', 'rpc')}
        {th('stake', 'Stake (SOL)', 'rpc')}
        {th('commission', 'Commission', 'rpc')}
        {th('prod', 'Production', 'calc')}
        {th('lag', 'Vote lag', 'calc')}
        {th('score', 'Reliability', 'calc')}
        <th>Grade <SourceTag kind="engine" /></th>
      </tr></thead>
      <tbody>
        {!d && !err && <tr><td colSpan="7" className="state">Loading real mainnet validators…</td></tr>}
        {err && !d && <tr><td colSpan="7" className="state">Could not load validators. The server may be waking up — refresh in a few seconds.</td></tr>}
        {d && rows.length === 0 && <tr><td colSpan="7" className="state">No validators match your search / filters.</td></tr>}
        {rows.slice(0, shown).map(v => {
          const sc = scoreOf(v), gr = gradeOf(v), lag = voteLag(v, currentSlot)
          return <tr className="row" key={v.identity}
            onClick={() => { location.hash = `#/validators/${v.identity}` }}>
            <td>
              <a className="id rowlink" href={`#/validators/${v.identity}`}
                onClick={x => x.stopPropagation()}>{short(v.identity)}</a>
              <div className="mut id">{short(v.vote_account)}</div>
            </td>
            <td className="mono">{fmt(Math.round(v.activated_stake / 1e9))}</td>
            <td className="mono">{v.commission}%</td>
            <td className="mono">{pct(v.production_rate)}</td>
            <td className="mono">{lag == null ? '—' : fmt(lag) + ' slots'}</td>
            <td><span className="score">{sc == null ? '—' : sc.toFixed(1)}<small> /100</small></span>
              <div className="ticks">{Array.from({ length: 10 }, (_, i) =>
                <i key={i} className={sc != null && i < Math.round(sc / 10) ? 'on' : ''} />)}</div></td>
            <td>{gr ? <Badge className={gr}>{gr}</Badge> : '—'}</td>
          </tr>
        })}
      </tbody>
    </table></div>

    {d && <p className="mut page-note">
      Showing {fmt(Math.min(shown, rows.length))} of {fmt(rows.length)} matching · {fmt(d.vals.length)} loaded
      {tracked && tracked > d.vals.length ? ` of ${fmt(tracked)} tracked (API returns max 1000 per request)` : ''}
      {' '}· updated {d.at.toLocaleTimeString()} · auto-refresh 30s.
      “Behind cluster” is calculated from vote lag — the API has no direct delinquent flag per validator.
    </p>}
    {rows.length > shown && <button className="morebtn" onClick={() => setShown(s => s + PAGE)}>
      Show {fmt(Math.min(PAGE, rows.length - shown))} more
    </button>}
  </div>
}
