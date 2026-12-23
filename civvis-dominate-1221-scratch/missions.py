# Foreign missions in our capital: per met rival, by turn; and by whether the rival is friendly
import json,subprocess,gzip,collections,re,statistics as S
from concurrent.futures import ProcessPoolExecutor
R='/Users/civvis/CIVVIS'; T=(50,70,90,110,130,150); PAT=re.compile(rb'"turn": (?:50|70|90|110|130|150)\b')
def rd(tag):
    b=subprocess.run(['git','-C',R,'show',f'origin/ledger:{tag}/events.jsonl.gz'],capture_output=True).stdout
    out=[]; seen=set(); first=None
    for l in gzip.decompress(b).splitlines() if b else ():
        if b'"kind": "state"' not in l: continue
        if not PAT.search(l): continue
        e=json.loads(l); t=e.get('turn')
        if t not in T or t in seen or 'cities' not in e: continue
        seen.add(t); civ='CIVIC_DIPLOMATIC_SERVICE' in str(e.get('civics'))
        for r in e.get('rivals') or []:
            out.append((tag[12:],t,civ,bool(r.get('their_embassy')),bool(r.get('their_delegation')),bool(r.get('embassy_at')),bool(r.get('delegation_at')),str(r.get('diplomatic_state')),'DIPLOMATIC_SERVICE' in str(r.get('civic_names')),bool(r.get('at_war'))))
    return out
if __name__=='__main__':
    ls=subprocess.run(['git','-C',R,'ls-tree','--name-only','origin/ledger','runs/'],capture_output=True,text=True).stdout.split()
    tags=[x for x in ls if re.search(r'civvis-t1[12]-202612(1[2-9]|2\d)T',x)][-220:]
    with ProcessPoolExecutor(8) as ex: X=[r for a in ex.map(rd,tags) for r in a]
    print(len(tags),'games,',len(X),'rival-readings; percent of met rivals')
    for t in T:
        G=[x for x in X if x[1]==t]; n=max(1,len(G)); p=lambda k:f'{100*sum(k(x) for x in G)/n:.0f}%'
        print(t,'met a game',round(n/max(1,len({x[0] for x in G})),1),'| THEY keep an embassy with us',p(lambda x:x[3]),'only a delegation',p(lambda x:x[4] and not x[3]),'| WE keep an embassy',p(lambda x:x[5]),'only a delegation',p(lambda x:x[6] and not x[5]),'| at war',p(lambda x:x[9]))
    C=collections.defaultdict(list)
    for x in X:
        if x[1]>=90: C[x[7]].append(x[3] or x[4])
    print('t90+: share with a mission here, by the rival\'s stance',{k:(len(v),f'{100*S.mean(v):.0f}%') for k,v in sorted(C.items(),key=lambda z:-len(z[1]))})
