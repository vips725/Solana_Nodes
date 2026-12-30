import {useEffect,useMemo,useRef,useState} from 'react'
import * as THREE from 'three'
import {Button} from './components/ui/button'
import {Card,CardTitle} from './components/ui/card'
import {Badge} from './components/ui/badge'
import {Input,Select} from './components/ui/input'
import Sidebar from './components/Sidebar'
import Explorer from './pages/Explorer'
import Profile from './pages/Profile'
import Incidents from './pages/Incidents'
import Agents from './pages/Agents'
import Analytics from './pages/Analytics'
import Attestation from './pages/Attestation'
import ApiDocs from './pages/ApiDocs'
import Staker from './pages/Staker'
import {fmt,pct,short,get,SourceTag} from './shared'
function Galaxy(){const ref=useRef()
 useEffect(()=>{if(matchMedia('(prefers-reduced-motion: reduce)').matches)return
  const cv=ref.current,ren=new THREE.WebGLRenderer({canvas:cv,alpha:true,antialias:true}),sc=new THREE.Scene(),cam=new THREE.PerspectiveCamera(55,2,.1,100);cam.position.z=9
  const N=420,pos=new Float32Array(N*3),pts=[]
  for(let i=0;i<N;i++){const y=1-(i/(N-1))*2,r=Math.sqrt(1-y*y),t=i*2.39996,p=new THREE.Vector3(Math.cos(t)*r*3.4,y*3.4,Math.sin(t)*r*3.4);pts.push(p);pos.set([p.x,p.y,p.z],i*3)}
  const g=new THREE.BufferGeometry();g.setAttribute('position',new THREE.BufferAttribute(pos,3))
  const nodes=new THREE.Points(g,new THREE.PointsMaterial({color:0x14f195,size:.06,transparent:true,opacity:.95}))
  const cg=new THREE.BufferGeometry();cg.setAttribute('position',new THREE.BufferAttribute(pos.slice(0,360),3))
  const cnodes=new THREE.Points(cg,new THREE.PointsMaterial({color:0x22d3ee,size:.085,transparent:true,opacity:.9}))
  const lp=[],segs=[];for(let i=0;i<N;i++)for(let j=i+1;j<N;j++)if(pts[i].distanceTo(pts[j])<1.05){segs.push([pts[i],pts[j]]);lp.push(pts[i].x,pts[i].y,pts[i].z,pts[j].x,pts[j].y,pts[j].z)}
  const lg=new THREE.BufferGeometry();lg.setAttribute('position',new THREE.BufferAttribute(new Float32Array(lp),3))
  const links=new THREE.LineSegments(lg,new THREE.LineBasicMaterial({color:0x256b52,transparent:true,opacity:.55}))
  const core=new THREE.Mesh(new THREE.IcosahedronGeometry(1.15,1),new THREE.MeshBasicMaterial({color:0x0d3b26,wireframe:true,transparent:true,opacity:.8}))
  const NP=90,ppos=new Float32Array(NP*3),pulses=Array.from({length:NP},()=>({s:segs[Math.floor(Math.random()*segs.length)],t:Math.random(),v:.004+Math.random()*.01}))
  const pg=new THREE.BufferGeometry();pg.setAttribute('position',new THREE.BufferAttribute(ppos,3))
  const pulsePts=new THREE.Points(pg,new THREE.PointsMaterial({color:0x67e8f9,size:.11,transparent:true}))
  const grp=new THREE.Group();grp.add(nodes,cnodes,links,core,pulsePts);sc.add(grp)
  let mx=0,my=0;const pm=e=>{mx=e.clientX/innerWidth-.5;my=e.clientY/innerHeight-.5};addEventListener('pointermove',pm)
  const size=()=>{const w=cv.clientWidth,h=cv.clientHeight;ren.setSize(w,h,false);ren.setPixelRatio(Math.min(devicePixelRatio,2));cam.aspect=w/h;cam.updateProjectionMatrix();grp.position.x=w<820?0:2.55;grp.position.y=w<820?-1.6:0}
  size();addEventListener('resize',size);let raf
  const tick=t=>{raf=requestAnimationFrame(tick);grp.rotation.y=t*.00012+mx*.6;grp.rotation.x=my*.45;core.rotation.y=-t*.0002
   pulses.forEach((p,i)=>{p.t+=p.v;if(p.t>1){p.t=0;p.s=segs[Math.floor(Math.random()*segs.length)]}const[a,b]=p.s;ppos[i*3]=a.x+(b.x-a.x)*p.t;ppos[i*3+1]=a.y+(b.y-a.y)*p.t;ppos[i*3+2]=a.z+(b.z-a.z)*p.t})
   pg.attributes.position.needsUpdate=true;ren.render(sc,cam)};raf=requestAnimationFrame(tick)
  return()=>{cancelAnimationFrame(raf);removeEventListener('resize',size);removeEventListener('pointermove',pm);ren.dispose()}},[])
 return <canvas id="gl" ref={ref} aria-hidden="true"/>}
const Sev=({s})=><span className={`sev ${(s||'info').toLowerCase()}`}>{s||'info'}</span>
function Header({live,onMenu}){
 return <header><div className="wrap bar">
 <button className="menubtn" onClick={onMenu} aria-label="Open navigation menu">☰</button>
 <svg className="logo" viewBox="0 0 48 48"><defs><linearGradient id="lg" x1="0" y1="1" x2="1" y2="0"><stop offset="0" stopColor="#14f195"/><stop offset="1" stopColor="#22d3ee"/></linearGradient></defs><path d="M10 8h24l-5 7H5zM14 20h24l-5 7H9zM10 32h24l-5 7H5z" fill="url(#lg)"/></svg>
 <div className="brand"><b>Validator Reliability</b><span>Solana intelligence</span></div>
 <span className="live"><span className="dot"/>{live}</span>
 <nav><a href="#/validators"><i>01</i>Validators</a><a href="#/staker"><i>02</i>Staker</a><a href="#/attestation"><i>03</i>Proof</a><a href="#/api"><i>04</i>API</a><a href="https://github.com/vips725/Solana_Nodes" target="_blank" rel="noopener">GitHub</a></nav></div></header>}
const Footer=()=><footer><div className="wrap">Solana Validator Reliability Engine — React · Tailwind · shadcn/ui · Rust · Tokio · gRPC · PostgreSQL · built by <a href="https://vips-dev.vercel.app" target="_blank" rel="noopener">Vipul Raj Shah</a>. Scores explain reliability; always verify before staking.</div></footer>
function Overview({onMenu}){
 const [d,setD]=useState(null),[q,setQ]=useState(''),[grade,setGrade]=useState(''),[limit,setLimit]=useState(100),[sel,setSel]=useState(null),[sort,setSort]=useState(['stake',-1]),[copied,setCopied]=useState('')
 useEffect(()=>{let on=true;const load=async()=>{try{
   const [sum,vals,exp,anoms,incs,agents,rpc]=await Promise.all([get('/api/dashboard/summary'),get(`/api/validators?limit=${limit}`),get(`/api/validators/explain?limit=${limit}`),get('/api/anomalies?limit=8'),get('/api/incidents?limit=8'),get('/api/agents'),get('/api/rpc/summary')])
   if(on)setD({sum,vals,exp:Object.fromEntries(exp.map(e=>[e.identity,e])),anoms,incs,agents,rpc,at:new Date()})}catch{if(on)setD(x=>x||{err:true})}}
  load();const t=setInterval(load,30000);return()=>{on=false;clearInterval(t)}},[limit])
 useEffect(()=>{if(!matchMedia('(hover:hover)').matches)return
  document.querySelectorAll('.card').forEach(c=>{c.onpointermove=e=>{const r=c.getBoundingClientRect();c.style.transform=`rotateY(${(e.clientX-r.left)/r.width*7-3.5}deg) rotateX(${3.5-(e.clientY-r.top)/r.height*7}deg) translateY(-4px)`};c.onpointerleave=()=>c.style.transform=''})},[d])
 const gradeOf=v=>d?.exp[v.identity]?.grade||(v.reliability_score>=95?'A':v.reliability_score>=85?'B':v.reliability_score>=70?'C':v.reliability_score>=50?'D':'F')
 const rows=useMemo(()=>{if(!d?.vals)return[];const[k,dir]=sort
  const val=v=>({identity:v.identity,stake:v.activated_stake,commission:v.commission,prod:v.production_rate??-1,score:d.exp[v.identity]?.score??v.reliability_score??-1}[k])
  return d.vals.filter(v=>(!q||v.identity.toLowerCase().includes(q.toLowerCase())||v.vote_account.toLowerCase().includes(q.toLowerCase()))&&(!grade||gradeOf(v)===grade)).sort((a,b)=>(val(a)>val(b)?1:-1)*dir)},[d,q,grade,sort])
 const c=d?.sum?.cluster||{},e=sel&&d?.exp[sel.identity]
 const th=(k,label,kind)=><th key={k} onClick={()=>setSort(([ok,od])=>[k,ok===k?-od:-1])}>{label} <SourceTag kind={kind}/></th>
 return <>
 <Header live={d?.vals?'live · mainnet':'connecting…'} onMenu={onMenu}/>
 <div className="hero"><Galaxy/><div className="wrap hero-in">
  <div className="eyebrow">Solana mainnet · Rust engine · live data</div>
  <h1>Others show numbers.<br/>We explain <em>why.</em></h1>
  <p className="sub">Every validator gets a reliability score, a plain-words verdict, the exact reasons behind it, how much stake is at risk — and a verifiable snapshot hash. Built by Vipul.</p>
  <div className="hero-meta"><span><i className="mdot g"/>Node = validator</span><span><i className="mdot c"/>Pulse = vote travelling</span><span>Line = peer link</span></div>
  <div className="cta"><Button href="#validators">See live validators</Button><Button variant="ghost" href="https://github.com/vips725/Solana_Nodes" target="_blank" rel="noopener">View source</Button></div>
  <div className="arch"><small>How it works — architecture</small><div className="flow">
   {[['Solana RPC','mainnet · 10s'],['Rust Agent','tokio collector'],['gRPC','batch + heartbeat'],['Score Engine','grade + reasons','hot'],['Proof','sha-256 snapshot']].map(([b,s,h],i)=><span key={b} style={{display:'contents'}}>{i>0&&<span className="arr">→</span>}<div className={`node ${h||''}`}><b>{b}</b><span>{s}</span></div></span>)}
  </div></div></div></div>
 <div className="wrap"><div className="strip">
  {[['Epoch',fmt(c.epoch),'slot '+fmt(c.current_slot),'rpc'],['Vote accounts',fmt(c.current_vote_accounts),fmt(c.delinquent_vote_accounts)+' delinquent','rpc'],['Validators tracked',fmt(d?.sum?.validator_count),'last 15 minutes','agent'],['Mean reliability',d?.sum?.mean_reliability==null?'—':Number(d.sum.mean_reliability).toFixed(1),'score / 100','calc'],['Agents online',d?.sum?`${d.sum.online_agents}/${d.sum.total_agents}`:'—',fmt(d?.sum?.recent_anomalies)+' anomalies / 24h','agent']].map(([s,v,n,k])=><div className="stat" key={s}><small>{s} <SourceTag kind={k}/></small><div>{v}</div><span>{n}</span></div>)}
 </div>
 <section id="validators"><h2>Validators, explained</h2><p className="lede">Click any validator for its grade, verdict, weakest-first reasons, stake at risk and snapshot proof. Sorted by stake.</p>
  <div className="tools"><Input type="search" placeholder="Search identity or vote account…" value={q} onChange={x=>setQ(x.target.value)}/>
  <Select value={grade} onChange={x=>setGrade(x.target.value)}><option value="">All grades</option>{['A','B','C','D','F'].map(g=><option key={g}>{g}</option>)}</Select>
  <Select value={limit} onChange={x=>setLimit(+x.target.value)}>{[50,100,250,500].map(n=><option key={n}>{n}</option>)}</Select></div>
  <div className="tblwrap"><table><thead><tr>{th('identity','Validator','rpc')}{th('stake','Stake (SOL)','rpc')}{th('commission','Commission','rpc')}{th('prod','Production','calc')}{th('score','Reliability','calc')}<th>Grade <SourceTag kind="engine"/></th></tr></thead>
  <tbody>{!d?<tr><td colSpan="6" className="state">Waking the server and loading real mainnet data…</td></tr>:rows.length?rows.map(v=>{const sc=d.exp[v.identity]?.score??v.reliability_score,gr=gradeOf(v);return <tr className="row" key={v.identity} tabIndex="0" onClick={()=>setSel(v)}>
   <td><span className="id">{short(v.identity)}</span><button className="copy" onClick={x=>{x.stopPropagation();navigator.clipboard?.writeText(v.identity);setCopied(v.identity)}}>{copied===v.identity?'✓':'⧉'}</button><div className="mut id">{short(v.vote_account)}</div></td>
   <td className="mono">{fmt(Math.round(v.activated_stake/1e9))}</td><td className="mono">{v.commission}%</td><td className="mono">{pct(v.production_rate)}</td>
   <td><span className="score">{sc==null?'—':sc.toFixed(1)}<small> /100</small></span><div className="ticks">{Array.from({length:10},(_,i)=><i key={i} className={sc!=null&&i<Math.round(sc/10)?'on':''}/>)}</div></td>
   <td><Badge className={gr}>{gr}</Badge></td></tr>}):<tr><td colSpan="6" className="state">No validators match.</td></tr>}</tbody></table></div>
  {d?.at&&<p className="mut" style={{marginTop:10}}>Updated {d.at.toLocaleTimeString()} · auto-refresh 30s · showing {d.vals.length} validators</p>}</section>
 <section id="signals"><h2>Signals</h2><p className="lede">Anomalies and incidents detected by the engine, newest first.</p><div className="grid">
  <Card><CardTitle>Anomalies</CardTitle>{d?.anoms?.length?d.anoms.map((a,i)=><div className="item" key={i}><Sev s={a.severity}/>{a.message}<div className="mut">{a.code} · {new Date(a.occurred_at).toLocaleString()}</div></div>):<p className="mut">{d?'No anomalies in the current window.':'Loading…'}</p>}</Card>
  <Card><CardTitle>Incidents</CardTitle>{d?.incs?.length?d.incs.map((a,i)=><div className="item" key={i}><Sev s={a.severity}/>{a.latest_message}<div className="mut">{a.code} · {fmt(a.event_count)} events</div></div>):<p className="mut">{d?'No open incidents.':'Loading…'}</p>}</Card></div></section>
 <section id="agents"><h2>Agents &amp; RPC</h2><p className="lede">Monitoring agents collecting mainnet data every 10 seconds.</p><div className="grid">
  <Card><CardTitle>Agents</CardTitle>{d?.agents?.length?d.agents.map((a,i)=><div className="item" key={i}><b>{a.agent_id}</b> <span className="mut">{a.region} · {a.status}</span><div className="mut">last heartbeat {new Date(a.last_heartbeat_at).toLocaleString()}</div></div>):<p className="mut">Loading…</p>}</Card>
  <Card><CardTitle>RPC endpoints</CardTitle>{d?.rpc?.length?d.rpc.slice(0,8).map((r,i)=><div className="item" key={i}><span className="id">{r.endpoint}</span><div className="mut">{r.method} · {fmt(r.successful_requests)}/{fmt(r.total_requests)} ok · avg {r.average_latency_ms==null?'—':Number(r.average_latency_ms).toFixed(0)+' ms'}</div></div>):<p className="mut">Loading…</p>}</Card></div></section></div>
 <Footer/>
 {sel&&<div className="drawer open"><div className="scrim" onClick={()=>setSel(null)}/><div className="sheet">
  <button className="x" onClick={()=>setSel(null)}>✕</button><Badge className={gradeOf(sel)}>Grade {gradeOf(sel)}</Badge>
  <h3>{e?.verdict||'Reliability detail'}</h3><p className="mut id" style={{wordBreak:'break-all'}}>{sel.identity}</p>
  <div style={{marginTop:16}}>{[['Reliability score',((e?.score??sel.reliability_score)?.toFixed(1)??'—')+' / 100','calc'],['Activated stake',fmt(Math.round(sel.activated_stake/1e9))+' SOL','rpc'],['Stake at risk',e?fmt(Math.round(e.stake_at_risk_lamports/1e9))+' SOL':'—','calc'],['Commission',sel.commission+'%','rpc'],['Block production',pct(sel.production_rate),'calc'],['Assigned / produced / missed',`${fmt(sel.assigned_slots)} / ${fmt(sel.produced_blocks)} / ${fmt(sel.missing_slots)}`,'rpc'],['Weakest component',e?.weakest_component||'—','engine']].map(([k,v,t])=><div className="kv" key={k}><span>{k} <SourceTag kind={t}/></span><b className="mono">{v}</b></div>)}</div>
  <h3 style={{fontSize:16,marginTop:22}}>Why this score</h3>
  {e?.reasons?.length?e.reasons.map((r,i)=><div className="reason" key={i}>{r}</div>):<div className="reason">No weaknesses detected in the current window.</div>}
  {e&&<><h3 style={{fontSize:16,marginTop:22}}>Snapshot proof (SHA-256)</h3><div className="hash">{e.snapshot_hash}</div><p className="mut" style={{marginTop:8}}>Anyone can recompute it in the browser on the Attestation page; the Anchor program anchors this same payload on-chain.</p></>}
 </div></div>}
 </>}

// Hash routing, zero dependencies:
//   #/                      Overview (existing dashboard)
//   #/validators            Validator Explorer
//   #/validators/<identity> Validator profile
//   #/incidents             Incident Intelligence
//   #/analytics             Network Analytics
//   #/agents                Agents & RPC
//   #/attestation           Anchor attestation proof (browser hash verify)
//   #/api                   Public API + SDK docs
//   #/staker                Wallet staker view (read-only)
//   #validators/#signals/#agents  Overview sections (old anchor links keep working)
function parseRoute(){
 const h=location.hash
 if(h.startsWith('#/validators/'))return{name:'profile',identity:decodeURIComponent(h.slice('#/validators/'.length))}
 if(h==='#/validators')return{name:'validators'}
 if(h==='#/incidents')return{name:'incidents'}
 if(h==='#/analytics')return{name:'analytics'}
 if(h==='#/agents')return{name:'agents-page'}
 if(h==='#/attestation')return{name:'attestation'}
 if(h==='#/api')return{name:'api-docs'}
 if(h==='#/staker')return{name:'staker'}
 if(h==='#signals')return{name:'signals',section:'signals'}
 if(h==='#agents')return{name:'agents',section:'agents'}
 if(h==='#validators')return{name:'overview',section:'validators'}
 return{name:'overview'}
}
export default function App(){
 const [route,setRoute]=useState(parseRoute)
 const [menuOpen,setMenuOpen]=useState(false)
 useEffect(()=>{
  const onHash=()=>{setRoute(parseRoute());setMenuOpen(false)}
  addEventListener('hashchange',onHash);return()=>removeEventListener('hashchange',onHash)},[])
 useEffect(()=>{
  if(route.section){
   const t=setTimeout(()=>document.getElementById(route.section)?.scrollIntoView({behavior:'smooth'}),60)
   return()=>clearTimeout(t)}
  scrollTo(0,0)},[route])
 const openMenu=()=>setMenuOpen(true)
 return <div className="shell">
  <Sidebar route={route.name} open={menuOpen} onClose={()=>setMenuOpen(false)}/>
  <div className="main">
   {(route.name==='overview'||route.name==='signals'||route.name==='agents')&&<Overview onMenu={openMenu}/>}
   {route.name==='incidents'&&<><Header live="live · mainnet" onMenu={openMenu}/><Incidents/><Footer/></>}
   {route.name==='analytics'&&<><Header live="live · mainnet" onMenu={openMenu}/><Analytics/><Footer/></>}
   {route.name==='agents-page'&&<><Header live="live · mainnet" onMenu={openMenu}/><Agents/><Footer/></>}
   {route.name==='validators'&&<><Header live="live · mainnet" onMenu={openMenu}/><Explorer/><Footer/></>}
   {route.name==='attestation'&&<><Header live="live · mainnet" onMenu={openMenu}/><Attestation/><Footer/></>}
   {route.name==='api-docs'&&<><Header live="live · mainnet" onMenu={openMenu}/><ApiDocs/><Footer/></>}
   {route.name==='staker'&&<><Header live="live · mainnet" onMenu={openMenu}/><Staker/><Footer/></>}
   {route.name==='profile'&&<><Header live="live · mainnet" onMenu={openMenu}/><Profile identity={route.identity}/><Footer/></>}
  </div>
 </div>}
