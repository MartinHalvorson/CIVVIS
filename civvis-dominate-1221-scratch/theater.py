import json,glob,os,re,collections
H=os.path.expanduser('~/civvis-civ6-runs/hotseat/')
import sys
for run in sys.argv[1:]:
    print('==',run)
    for f in sorted(glob.glob(H+run+'/*-p*/events.jsonl')):
        if os.path.getsize(f)<5e6: continue
        pid=re.search(r'-p(\d+)/',f).group(1); g=None; out=[]; done=set(); civ=None
        df=f.replace('events','decisions'); tgt=collections.Counter(); keys=set()
        if os.path.exists(df):
            for i,l in enumerate(open(df,errors='ignore')):
                m=re.search(r'"(?:victory|target_victory|goal|lane|strategy|victory_target)"\s*:\s*"([^"]+)"',l)
                if m: tgt[m.group(1)]+=1
                if i>4000: break
        first=None; offered=0
        for l in open(f,errors='ignore'):
            if '"kind":"state"' not in l: continue
            e=json.loads(l,strict=False); t=e['turn']
            if e.get('frame'): continue
            n=sum(d['type'] in('DISTRICT_THEATER','DISTRICT_ACROPOLIS') and d.get('complete') for c in e['cities'] for d in c['districts'])
            started=sum(d['type'] in('DISTRICT_THEATER','DISTRICT_ACROPOLIS') for c in e['cities'] for d in c['districts'])
            if n and first is None: first=t
            if t in (40,60,80,100) and t not in done:
                done.add(t); off=sum(any('DISTRICT_THEATER' in str(b) or 'ACROPOLIS' in str(b) for b in (c.get('buildable') or [])) for c in e['cities'])
                out.append('t%d %d of %d cities (placed %d, offered in %d) culture %.0f'%(t,n,len(e['cities']),started,off,sum(c['yields']['culture'] for c in e['cities'])))
        print('  p%s'%pid,dict(tgt.most_common(3)),'first Theater t%s |'%first,' | '.join(out))
