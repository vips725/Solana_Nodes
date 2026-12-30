// Left sidebar navigation. On mobile it becomes a slide-in drawer.
// Simple words: the menu on the left that stays on every page.
const ITEMS = [
  { route: 'overview', href: '#/', num: '01', label: 'Overview', hint: 'live dashboard' },
  { route: 'validators', href: '#/validators', num: '02', label: 'Validators', hint: 'explorer + profiles' },
  { route: 'incidents', href: '#/incidents', num: '03', label: 'Incidents', hint: 'anomalies & incidents' },
  { route: 'analytics', href: '#/analytics', num: '04', label: 'Analytics', hint: 'network charts' },
  { route: 'agents-page', href: '#/agents', num: '05', label: 'Agents & RPC', hint: 'collectors + endpoints' },
  { route: 'staker', href: '#/staker', num: '06', label: 'Staker View', hint: 'your wallet, graded' },
  { route: 'attestation', href: '#/attestation', num: '07', label: 'Attestation', hint: 'Anchor proof + hash' },
  { route: 'api-docs', href: '#/api', num: '08', label: 'API & SDK', hint: 'build on the scores' },
]

export default function Sidebar({ route, open, onClose }) {
  return <>
    {open && <div className="side-scrim" onClick={onClose} aria-hidden="true" />}
    <aside className={`side${open ? ' open' : ''}`} aria-label="Main navigation">
      <a className="side-brand" href="#/" onClick={onClose}>
        <svg className="logo" viewBox="0 0 48 48" aria-hidden="true"><defs><linearGradient id="sglg" x1="0" y1="1" x2="1" y2="0"><stop offset="0" stopColor="#14f195" /><stop offset="1" stopColor="#22d3ee" /></linearGradient></defs><path d="M10 8h24l-5 7H5zM14 20h24l-5 7H9zM10 32h24l-5 7H5z" fill="url(#sglg)" /></svg>
        <span><b>Validator Reliability</b><small>Solana intelligence</small></span>
      </a>
      <nav className="side-nav">
        {ITEMS.map(it => {
          const active = route === it.route || (it.route === 'validators' && route === 'profile')
          return <a key={it.route} href={it.href} onClick={onClose} className={active ? 'active' : ''} aria-current={active ? 'page' : undefined}>
            <i>{it.num}</i><span><b>{it.label}</b><small>{it.hint}</small></span>
          </a>
        })}
      </nav>
      <div className="side-foot">
        <a href="https://github.com/vips725/Solana_Nodes" target="_blank" rel="noopener">GitHub ↗</a>
        <a href="https://vips-dev.vercel.app" target="_blank" rel="noopener">Built by Vipul ↗</a>
        <p>Scores explain reliability.<br />Always verify before staking.</p>
      </div>
    </aside>
  </>
}
