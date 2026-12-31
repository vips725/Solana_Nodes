import os
import json, hashlib, struct, urllib.request, time
from solders.keypair import Keypair
from solders.pubkey import Pubkey
from solders.instruction import Instruction, AccountMeta
from solders.message import Message
from solders.transaction import Transaction
from solders.hash import Hash

RPC="https://api.devnet.solana.com"
PROGRAM=Pubkey.from_string("C3JWsHHVLGDrXG8JTbQRVpLa85LKQrrFzH1KMqcZKzYN")

def rpc(method, params):
    req=urllib.request.Request(RPC, data=json.dumps({"jsonrpc":"2.0","id":1,"method":method,"params":params}).encode(), headers={"Content-Type":"application/json"})
    with urllib.request.urlopen(req, timeout=30) as r:
        out=json.load(r)
    if "error" in out: raise RuntimeError(out["error"])
    return out["result"]

# pick best-score validator from live API
with urllib.request.urlopen("https://solana-validator.onrender.com/api/validators", timeout=60) as r:
    data=json.load(r)
vals=data if isinstance(data,list) else data.get("validators") or []
if isinstance(data,dict):
    for k,v in data.items():
        if isinstance(v,list) and v and isinstance(v[0],dict) and "identity" in v[0]:
            vals=v; break
best=max(vals, key=lambda x: x.get("reliability_score") or 0)
identity=best["identity"]
print("validator", identity, "score", best.get("reliability_score"))
with urllib.request.urlopen(f"https://solana-validator.onrender.com/api/validators/{identity}/attestation", timeout=60) as r:
    att=json.load(r)
f=att["anchor"]["fields"]; payload=att["snapshot_payload"]; h=bytes.fromhex(att["snapshot_hash"])
assert hashlib.sha256(payload.encode()).digest()==h
print("payload", payload)

with open("__import__("os").environ.get("ATTESTATION_AUTHORITY_KEYPAIR", os.path.expanduser("~/.config/solana/validator-attestation-authority.json"))") as fh:
    authority=Keypair.from_bytes(bytes(json.load(fh)))
print("authority", authority.pubkey())

vid=Pubkey.from_string(f["validator_identity"]); vote=Pubkey.from_string(f["vote_account"]); slot=int(f["slot"])
pda,bump=Pubkey.find_program_address([b"attestation", bytes(vid), slot.to_bytes(8,"little")], PROGRAM)
print("pda", pda, "bump", bump)
existing=rpc("getAccountInfo",[str(pda),{"encoding":"base64"}])
if existing["value"]:
    print("PDA already exists, not re-recording"); raise SystemExit(0)

disc=hashlib.sha256(b"global:record_attestation").digest()[:8]
args=disc+bytes(vid)+bytes(vote)+struct.pack("<H",int(f["score_bps"]))+struct.pack("<Q",slot)+struct.pack("<Q",int(f["activated_stake_lamports"]))+struct.pack("<B",int(f["commission"]))+struct.pack("<Q",int(f["stake_at_risk_lamports"]))+struct.pack("<I",len(payload.encode()))+payload.encode()+h
ix=Instruction(PROGRAM, args, [
    AccountMeta(authority.pubkey(), True, True),
    AccountMeta(pda, False, True),
    AccountMeta(Pubkey.from_string("11111111111111111111111111111111"), False, False),
])
bh=rpc("getLatestBlockhash",[{"commitment":"confirmed"}])["value"]["blockhash"]
msg=Message.new_with_blockhash([ix], authority.pubkey(), Hash.from_string(bh))
tx=Transaction.new_unsigned(msg); tx.sign([authority], Hash.from_string(bh))
sig=rpc("sendTransaction",[__import__("base64").b64encode(bytes(tx)).decode(),{"encoding":"base64","skipPreflight":False,"preflightCommitment":"confirmed"}])
print("tx", sig)
for _ in range(30):
    st=rpc("getSignatureStatuses",[[sig],{"searchTransactionHistory":True}])["value"][0]
    print("status", st)
    if st and st.get("confirmationStatus") in ("confirmed","finalized"):
        if st.get("err"): raise RuntimeError(st["err"])
        break
    time.sleep(2)
info=rpc("getAccountInfo",[str(pda),{"encoding":"base64","commitment":"confirmed"}])
print("pda_owner", info["value"]["owner"], "lamports", info["value"]["lamports"])
print(json.dumps({"validator":identity,"payload":payload,"hash":att["snapshot_hash"],"pda":str(pda),"tx":sig}))
