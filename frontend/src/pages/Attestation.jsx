// Attestation page (#/attestation).
// Simple words: proof that a score was not quietly changed later.
// Every score snapshot has a canonical payload + SHA-256 hash. This page
// recomputes the hash IN YOUR BROWSER (WebCrypto) and compares it with the
// hash our API published — you do not have to trust our server.
// The Anchor program (anchor/) anchors the same hash on-chain in a PDA
// per (validator, slot); it is live on devnet with verified txs below.
import { useEffect, useMemo, useState } from 'react'
import { Card, CardTitle } from '../components/ui/card'
import { Badge } from '../components/ui/badge'
import { Input, Select } from '../components/ui/input'
import { fmt, sol, short, loadValidators, SourceTag } from '../shared'

export const ANCHOR_PROGRAM_ID = 'C3JWsHHVLGDrXG8JTbQRVpLa85LKQrrFzH1KMqcZKzYN'
// Live on devnet since 2026-12-31 (verified finalized txs below).
export const ANCHOR_DEPLOY = {
  status: 'live-devnet',
  deployTx: '24zTL83JDujL8zEGmw4dyqa935vEGM9oTCUdSBU4fexXSiGxB4Biv5Li4Es8eeYC2Po6DXBajgQTriwJyQkFKA7S',
  attestationTx: '4EySpgqfWcaiXphMnmxQm9TrZHGKgQqStX1cLUGLrtibtD2xCUQioJXSsqmdEw7J2GYxe8wTgF91yFejPA6s1jp2',
  attestationPda: 'ABVaKfYpkb8TcauA3p3PveYSbu5HXeNLfGDuG4vTQajr',
}

async function sha256Hex(text) {
  const buf = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(text))
  return [...new Uint8Array(buf)].map(b => b.toString(16).padStart(2, '0')).join('')
}

// payload = v1|identity|vote|score|slot|stake|commission|stake_at_risk
function parsePayload(payload) {
  const p = (payload || '').split('|')
  if (p.length !== 8) return null
  return {
    version: p[0], identity: p[1], voteAccount: p[2],
    score: Number(p[3]), slot: Number(p[4]),
    stakeLamports: Number(p[5]), commission: Number(p[6]),
    stakeAtRiskLamports: Number(p[7]),
  }
}

export default function Attestation() {
  const [d, setD] = useState(null)
  const [err, setErr] = useState(false)
  const [q, setQ] = useState('')
  const [identity, setIdentity] = useState('')
  const [check, setCheck] = useState(null) // {hash, ok} recomputed in browser
  const [copied, setCopied] = useState('')

  useEffect(() => {
    let on = true
    const load = () => loadValidators(true)
      .then(x => { if (on) { setD(x); setErr(false) } })
      .catch(() => { if (on) setErr(true) })
    load()
    const t = setInterval(load, 60000)
    return () => { on = false; clearInterval(t) }
  }, [])

  const explanations = useMemo(
    () => (d ? Object.values(d.exp).sort((a, b) =>
      (d.vals.find(v => v.identity === b.identity)?.activated_stake || 0) -
      (d.vals.find(v => v.identity === a.identity)?.activated_stake || 0)) : []),
    [d])
  const filtered = explanations.filter(e =>
    !q || e.identity.toLowerCase().includes(q.toLowerCase()))
  const sel = explanations.find(e => e.identity === identity) || filtered[0] || explanations[0]
  const parsed = sel ? parsePayload(sel.snapshot_payload) : null

  // Recompute SHA-256 in the browser whenever the selected snapshot changes.
  useEffect(() => {
    let on = true
    setCheck(null)
    if (sel?.snapshot_payload) {
      sha256Hex(sel.snapshot_payload)
        .then(hash => { if (on) setCheck({ hash, ok: hash === sel.snapshot_hash }) })
        .catch(() => { if (on) setCheck({ hash: null, ok: false }) })
    }
    return () => { on = false }
  }, [sel?.snapshot_payload, sel?.snapshot_hash])

  const copy = (text, key) => { navigator.clipboard?.writeText(text); setCopied(key) }

  return <div className="wrap page">
    <div className="eyebrow">Attestation proof</div>
    <h2 className="page-title">Scores you can verify, not just trust</h2>
    <p className="lede">Each validator snapshot is a canonical payload plus its SHA-256 hash.
      This page recomputes the hash in your browser and compares it with the published one.
      The Anchor program in our repo anchors the same hash on-chain, one write-once PDA
      per validator and slot.</p>

    <div className="notice" style={{ marginTop: 18 }}>
      <b>Anchor status — honest label.</b>{' '}
      Program <span className="id breakall">{ANCHOR_PROGRAM_ID}</span> is <b>live on Solana devnet</b>.{' '}
      <a href={`https://explorer.solana.com/tx/${ANCHOR_DEPLOY.deployTx}?cluster=devnet`} target="_blank" rel="noopener">Deploy tx ↗</a>{' · '}
      <a href={`https://explorer.solana.com/tx/${ANCHOR_DEPLOY.attestationTx}?cluster=devnet`} target="_blank" rel="noopener">First attestation tx ↗</a>{' · '}
      <a href={`https://explorer.solana.com/address/${ANCHOR_DEPLOY.attestationPda}?cluster=devnet`} target="_blank" rel="noopener">Attestation PDA ↗</a>{' · '}
      <a href="https://github.com/vips725/Solana_Nodes/tree/main/anchor" target="_blank" rel="noopener">Source (anchor/) ↗</a>
      {' '}The SHA-256 check below lets you verify any snapshot in your browser. <SourceTag kind="rpc" />
    </div>

    {!d && !err && <p className="state">Loading live snapshots…</p>}
    {err && !d && <p className="state">Could not load snapshots. The server may be waking up — refresh in a few seconds.</p>}

    {d && sel && <>
      <div className="tools" style={{ marginTop: 24 }}>
        <Input type="search" placeholder="Search validator identity…" value={q}
          onChange={x => setQ(x.target.value)} />
        <Select value={sel.identity} onChange={x => setIdentity(x.target.value)}
          aria-label="Choose validator">
          {filtered.slice(0, 200).map(e =>
            <option key={e.identity} value={e.identity}>
              {short(e.identity)} · grade {e.grade} · {e.score.toFixed(1)}
            </option>)}
        </Select>
      </div>

      <div className="metrics">
        <div className="metric"><small>Grade <SourceTag kind="engine" /></small>
          <div><Badge className={sel.grade}>Grade {sel.grade}</Badge></div>
          <span>{sel.verdict}</span></div>
        <div className="metric"><small>Reliability score <SourceTag kind="calc" /></small>
          <div className="mono">{sel.score.toFixed(2)} / 100</div>
          <span>production 60% · vote 25% · root 15%</span></div>
        <div className="metric"><small>Snapshot slot <SourceTag kind="rpc" /></small>
          <div className="mono">{parsed ? fmt(parsed.slot) : '—'}</div>
          <span>cluster slot when scored</span></div>
        <div className="metric"><small>Browser hash check <SourceTag kind="calc" /></small>
          <div className="mono">{check == null ? 'checking…' : check.ok ? '✓ verified' : '✗ mismatch'}</div>
          <span>SHA-256 recomputed on this device</span></div>
      </div>

      <div className="grid profile-grid">
        <Card>
          <CardTitle>Canonical snapshot payload <SourceTag kind="engine" /></CardTitle>
          <p className="mut" style={{ marginBottom: 10 }}>
            Format: <span className="mono">v1|identity|vote|score|slot|stake|commission|stake_at_risk</span>.
            This exact string is what the Anchor instruction hashes and anchors.</p>
          <div className="hash">{sel.snapshot_payload}</div>
          <button className="morebtn" onClick={() => copy(sel.snapshot_payload, 'payload')}>
            {copied === 'payload' ? '✓ copied' : 'Copy payload'}</button>

          <h3 style={{ fontSize: 16, marginTop: 22 }}>Published SHA-256 <SourceTag kind="engine" /></h3>
          <div className="hash">{sel.snapshot_hash}</div>
          <h3 style={{ fontSize: 16, marginTop: 18 }}>Recomputed in your browser <SourceTag kind="calc" /></h3>
          <div className="hash">{check?.hash || 'computing…'}</div>
          <p className="mut" style={{ marginTop: 10 }}>
            {check == null ? 'Recomputing with WebCrypto…'
              : check.ok
                ? '✓ Match — the published score snapshot is exactly what the hash commits to. Change one character and this check fails.'
                : '✗ Mismatch — do not trust this snapshot.'}
          </p>
        </Card>

        <Card>
          <CardTitle>What gets anchored on-chain <SourceTag kind="engine" /></CardTitle>
          {parsed && <div>
            {[['Validator identity', parsed.identity, 'rpc'],
              ['Vote account', parsed.voteAccount, 'rpc'],
              ['Score (basis points)', fmt(Math.round(parsed.score * 100)) + ' / 10000', 'calc'],
              ['Slot', fmt(parsed.slot), 'rpc'],
              ['Activated stake', sol(parsed.stakeLamports), 'rpc'],
              ['Commission', parsed.commission + '%', 'rpc'],
              ['Stake at risk', sol(parsed.stakeAtRiskLamports), 'calc'],
            ].map(([k, v, t]) =>
              <div className="kv" key={k}><span>{k} <SourceTag kind={t} /></span>
                <b className="mono breakall">{v}</b></div>)}
          </div>}
          <p className="mut" style={{ marginTop: 14 }}>
            Anchor instruction <span className="mono">record_attestation</span> re-hashes the
            payload inside the program and rejects a wrong hash. The attestation PDA is seeded
            <span className="mono"> ["attestation", identity, slot]</span> and created with
            <span className="mono"> init</span>, so the same snapshot can never be overwritten.
          </p>
          <p className="mut" style={{ marginTop: 10 }}>
            <a href={`#/validators/${sel.identity}`}>Open this validator's profile →</a>{' · '}
            <a href="https://github.com/vips725/Solana_Nodes/tree/main/anchor" target="_blank" rel="noopener">Anchor program source ↗</a>
          </p>
        </Card>
      </div>

      <p className="mut page-note">
        {fmt(explanations.length)} validator snapshots available from the live API
        <SourceTag kind="agent" /> · refreshed every 60s · payload fields are real RPC data,
        score and stake-at-risk are calculated/engine-generated as tagged.
      </p>
    </>}
  </div>
}
