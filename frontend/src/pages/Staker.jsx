// Staker view (#/staker).
// Simple words: "I stake SOL — is my validator actually reliable?"
// Paste a wallet address (or connect Phantom/Solflare read-only) and we
// read that wallet's real stake accounts from Solana mainnet RPC, then
// grade each validator it delegates to with our explainable score.
// Read-only: this page never asks for a signature, seed or transaction.
import { useEffect, useMemo, useState } from 'react'
import { Card, CardTitle } from '../components/ui/card'
import { Badge } from '../components/ui/badge'
import { Input, Select } from '../components/ui/input'
import { fmt, sol, short, loadValidators, SourceTag, WalletRiskBadge } from '../shared'

const RPC = 'https://api.mainnet-beta.solana.com'
const STAKE_PROGRAM = 'Stake11111111111111111111111111111111111111'
const B58 = '123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz'

function base58Encode(bytes) {
  let zeros = 0
  while (zeros < bytes.length && bytes[zeros] === 0) zeros++
  const digits = [0]
  for (const byte of bytes) {
    let carry = byte
    for (let i = 0; i < digits.length; i++) {
      carry += digits[i] << 8
      digits[i] = carry % 58
      carry = Math.floor(carry / 58)
    }
    while (carry) { digits.push(carry % 58); carry = Math.floor(carry / 58) }
  }
  return '1'.repeat(zeros) + digits.reverse().map(d => B58[d]).join('')
}
const isAddress = s => /^[1-9A-HJ-NP-Za-km-z]{32,44}$/.test((s || '').trim())

async function rpc(method, params) {
  const res = await fetch(RPC, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ jsonrpc: '2.0', id: 1, method, params }),
  })
  const json = await res.json()
  if (json.error) throw new Error(json.error.message || 'RPC error')
  return json.result
}

// Stake account layout: authorized staker at byte 12, delegation voter
// pubkey at byte 124, delegated lamports (u64 LE) at byte 156.
async function fetchStakeAccounts(wallet) {
  const accounts = await rpc('getProgramAccounts', [STAKE_PROGRAM, {
    encoding: 'base64',
    dataSlice: { offset: 124, length: 40 },
    filters: [
      { dataSize: 200 },
      { memcmp: { offset: 12, bytes: wallet } },
    ],
  }])
  return accounts.map(a => {
    const raw = Uint8Array.from(atob(a.account.data[0]), c => c.charCodeAt(0))
    const voter = base58Encode(raw.slice(0, 32))
    let lamports = 0n
    for (let i = 7; i >= 0; i--) lamports = (lamports << 8n) | BigInt(raw[32 + i])
    return {
      stakeAccount: a.pubkey,
      voter,
      delegatedLamports: Number(lamports),
      accountLamports: a.account.lamports,
    }
  }).filter(s => s.voter !== '11111111111111111111111111111111' && s.delegatedLamports > 0)
}

export default function Staker() {
  const [d, setD] = useState(null)
  const [wallet, setWallet] = useState('')
  const [stakes, setStakes] = useState(null)
  const [balance, setBalance] = useState(null)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  const [checkedWallet, setCheckedWallet] = useState('')
  // Simulator state (no wallet needed)
  const [simIdentity, setSimIdentity] = useState('')
  const [simSol, setSimSol] = useState('10')

  useEffect(() => {
    let on = true
    loadValidators().then(x => { if (on) setD(x) }).catch(() => {})
    return () => { on = false }
  }, [])

  const byVote = useMemo(() => {
    const m = {}
    if (d) for (const v of d.vals) m[v.vote_account] = { v, e: d.exp[v.identity] }
    return m
  }, [d])

  const lookUp = async (address) => {
    const addr = (address || wallet).trim()
    if (!isAddress(addr)) { setError('That does not look like a Solana wallet address.'); return }
    setBusy(true); setError(''); setStakes(null); setBalance(null)
    try {
      const [found, bal] = await Promise.all([
        fetchStakeAccounts(addr),
        rpc('getBalance', [addr]).catch(() => null),
      ])
      setStakes(found)
      setBalance(bal?.value ?? null)
      setCheckedWallet(addr)
    } catch (e) {
      setError('Could not read stake accounts from mainnet RPC: ' + e.message)
    } finally { setBusy(false) }
  }

  const connect = async () => {
    const provider = window.solana || window.solflare
    if (!provider) {
      setError('No Phantom/Solflare wallet found in this browser — paste your wallet address instead. Read-only either way.')
      return
    }
    try {
      const res = await provider.connect()
      const addr = (res?.publicKey || provider.publicKey)?.toString()
      if (addr) { setWallet(addr); lookUp(addr) }
    } catch {
      setError('Wallet connection was cancelled. You can still paste an address — read-only.')
    }
  }

  const rows = (stakes || []).map(s => ({ ...s, match: byVote[s.voter] }))
  const totalDelegated = rows.reduce((a, r) => a + r.delegatedLamports, 0)
  const totalAtRisk = rows.reduce((a, r) => {
    const score = r.match?.e?.score
    return a + (score == null ? 0 : r.delegatedLamports * (100 - score) / 100)
  }, 0)

  const topValidators = useMemo(() => d
    ? [...d.vals].sort((a, b) => b.activated_stake - a.activated_stake).slice(0, 100)
    : [], [d])
  const simV = topValidators.find(v => v.identity === simIdentity) || topValidators[0]
  const simE = simV ? d.exp[simV.identity] : null
  const simAmount = Math.max(0, Number(simSol) || 0)

  return <div className="wrap page">
    <div className="eyebrow">Wallet staker view</div>
    <h2 className="page-title">Is your validator actually reliable?</h2>
    <p className="lede">Paste your wallet address — we read its real stake accounts from
      Solana mainnet and grade every validator you delegate to, with the reasons.
      Read-only: no signature, no transaction, never your seed phrase.</p>

    <Card>
      <CardTitle>Your stake accounts <SourceTag kind="rpc" /></CardTitle>
      <div className="tools" style={{ marginTop: 6 }}>
        <Input type="text" placeholder="Wallet address (e.g. from Phantom → copy address)"
          value={wallet} onChange={x => setWallet(x.target.value)}
          onKeyDown={x => x.key === 'Enter' && lookUp()} />
        <button className="morebtn" style={{ marginTop: 0 }} disabled={busy} onClick={() => lookUp()}>
          {busy ? 'Reading mainnet…' : 'Check my stake'}</button>
        <button className="morebtn" style={{ marginTop: 0 }} disabled={busy} onClick={connect}>
          Connect wallet (read-only)</button>
      </div>
      {error && <p className="mut" style={{ marginTop: 12 }}>{error}</p>}
      {checkedWallet && <WalletRiskBadge address={checkedWallet} label="Your wallet risk" />}
      {!d && <p className="mut" style={{ marginTop: 12 }}>Loading live validator grades…</p>}

      {stakes && stakes.length === 0 && <p className="mut" style={{ marginTop: 14 }}>
        No delegated stake accounts found for this wallet on mainnet
        {balance != null && <> · wallet balance <b className="mono">{sol(balance)}</b> <SourceTag kind="rpc" /></>}.
        If you stake through a liquid staking token (mSOL, jitoSOL…), your stake sits in that
        pool instead — use the simulator below to compare validators before delegating.</p>}

      {rows.length > 0 && <>
        <div className="metrics" style={{ margin: '20px 0 6px' }}>
          <div className="metric"><small>Stake accounts <SourceTag kind="rpc" /></small>
            <div className="mono">{fmt(rows.length)}</div><span>delegated on mainnet</span></div>
          <div className="metric"><small>Total delegated <SourceTag kind="rpc" /></small>
            <div className="mono">{sol(totalDelegated)}</div><span>sum of your delegations</span></div>
          <div className="metric"><small>Your stake at risk <SourceTag kind="calc" /></small>
            <div className="mono">{sol(Math.round(totalAtRisk))}</div>
            <span>delegated × reliability gap, per validator</span></div>
          <div className="metric"><small>Wallet balance <SourceTag kind="rpc" /></small>
            <div className="mono">{balance == null ? '—' : sol(balance)}</div>
            <span>unstaked SOL in the wallet</span></div>
        </div>
        <div className="tblwrap"><table>
          <thead><tr><th>Validator</th><th>Your delegation</th><th>Grade</th>
            <th>Score</th><th>Commission</th><th>Why / verdict</th></tr></thead>
          <tbody>{rows.map(r => {
            const e = r.match?.e, v = r.match?.v
            return <tr key={r.stakeAccount}>
              <td>{v
                ? <a className="id rowlink" href={`#/validators/${v.identity}`}>{short(v.identity)}</a>
                : <span className="id">{short(r.voter)}</span>}
                <div className="mut id">vote {short(r.voter)}</div></td>
              <td className="mono">{sol(r.delegatedLamports)} <SourceTag kind="rpc" /></td>
              <td>{e ? <Badge className={e.grade}>{e.grade}</Badge> : '—'}</td>
              <td className="mono">{e ? e.score.toFixed(1) + ' /100' : 'not tracked'} <SourceTag kind="calc" /></td>
              <td className="mono">{v ? v.commission + '%' : '—'} <SourceTag kind="rpc" /></td>
              <td>{e
                ? <>{e.verdict}<div className="mut">{e.reasons[0] || 'No weaknesses detected.'}</div></>
                : <span className="mut">Validator not in the current tracked snapshot.</span>}</td>
            </tr>
          })}</tbody>
        </table></div>
        <p className="mut page-note">Grades and reasons are engine-generated from real RPC data;
          “stake at risk” is calculated, not a promised loss. This is information, not financial
          advice — always verify before moving stake.</p>
      </>}
    </Card>

    <Card style={{ marginTop: 20 }}>
      <CardTitle>Before you stake — simulator <SourceTag kind="calc" /></CardTitle>
      <p className="mut" style={{ marginBottom: 6 }}>Pick a validator and an amount. We show how
        much of it sits exposed to that validator's current reliability gap, and its commission.
        No reward/APY is promised — that depends on inflation and the validator's future behaviour.</p>
      <div className="tools">
        <Select value={simV?.identity || ''} onChange={x => setSimIdentity(x.target.value)}
          aria-label="Choose validator">
          {topValidators.map(v => {
            const e = d.exp[v.identity]
            return <option key={v.identity} value={v.identity}>
              {short(v.identity)} · grade {e?.grade ?? '—'} · {e ? e.score.toFixed(1) : '—'} · {v.commission}% commission
            </option>
          })}
        </Select>
        <Input type="number" min="0" step="any" value={simSol}
          onChange={x => setSimSol(x.target.value)} aria-label="SOL amount"
          style={{ maxWidth: 160 }} />
        <span className="mut">SOL</span>
      </div>
      {simV && simE && <div className="metrics" style={{ margin: '18px 0 6px' }}>
        <div className="metric"><small>Grade <SourceTag kind="engine" /></small>
          <div><Badge className={simE.grade}>Grade {simE.grade}</Badge></div>
          <span>{simE.verdict}</span></div>
        <div className="metric"><small>Your stake at risk <SourceTag kind="calc" /></small>
          <div className="mono">{(simAmount * (100 - simE.score) / 100).toFixed(3)} SOL</div>
          <span>{simAmount} SOL × {(100 - simE.score).toFixed(1)}% reliability gap</span></div>
        <div className="metric"><small>Commission <SourceTag kind="rpc" /></small>
          <div className="mono">{simV.commission}%</div>
          <span>validator keeps this share of rewards</span></div>
        <div className="metric"><small>Weakest component <SourceTag kind="engine" /></small>
          <div className="mono" style={{ fontSize: 17 }}>{simE.weakest_component}</div>
          <span>{simE.reasons[0] || 'No weaknesses detected.'}</span></div>
      </div>}
      {simV && <p className="mut">
        <a href={`#/validators/${simV.identity}`}>Full profile →</a>{' · '}
        <a href="#/attestation">Verify its score snapshot →</a></p>}
    </Card>
  </div>
}
