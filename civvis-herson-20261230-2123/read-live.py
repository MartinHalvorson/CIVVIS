import csv,gzip,json,subprocess,sys
from pathlib import Path
from replay import run,routes,load
git=['git','-C',sys.argv[1]]
patch='4b823eb8a57c9b68d6612708df7873561c3c40f8'
out=[]
for r in map(json.loads,open("ledger-finish.jsonl")):
    if r['utc']<'2026-12-30T22:44:04Z' or not r.get('target') or '-cont'in r['tag']:continue
    tag=r['game']
    f=Path(tag+"-summary.json")
    if not f.is_file(): f.write_bytes(subprocess.check_output(git+['show','origin/ledger:runs/'+tag+'/summary.json']))
    d=json.loads(f.read_text())
    v=d.get('decider_revisions',[])
    if not v or not all(subprocess.run(git+['merge-base','--is-ancestor',patch,z]).returncode==0 for z in v):continue
    if "trader-fills-the-idle-route" not in d["genome_treatments"]["treatments"]: continue
    assert d['victory_target']==r['target']
    log=Path(tag+'.gz')
    if not log.exists():log.write_bytes(subprocess.check_output(git+['show','origin/ledger:runs/'+tag+'/events.jsonl.gz']))
    case=dict(file=str(log),tag=tag,lane=r['target'])
    got=[]
    for b in ['before','chosen']:
        label='post-'+b
        if (Path(label)/(tag+'.jsonl.gz')).is_file(): res=load(label,case)
        else: res=run(b,label,case,99)
        got.append(res)
    a,b=got
    assert len(a)==len(b)
    changes=[(x[:3],routes(x),routes(y))for x,y in zip(a,b) if x!=y]
    orders=[q for q in (json.loads(l)for l in gzip.open(log) if b'TRADE_ROUTE'in l and b'order_' in l and len(l)<2200)if q.get('verb')=='TRADE_ROUTE' and q.get('turn',100)<=99]
    receipts=sum(q['kind']=='order_verified'for q in orders)
    row=dict(tag=tag,revision=v[0],target=r['target'],level=r['difficulty'],outcome=r['outcome'],frames=len(a),verified=receipts,proposed=sum(len(routes(z))for z in a),diff=len(changes))
    print(tag,r['target'],v[0][:10],len(a),receipts,len(changes),str(changes)[:217])
    out.append(row)
    if len(out)==8: break
if out:
    with open('postmerge.csv','w')as f:
        w=csv.DictWriter(f,fieldnames=out[0]);w.writeheader();w.writerows(out)
    print(len(out),[sum(r[k]for r in out)for k in ['frames','verified','proposed','diff']])
