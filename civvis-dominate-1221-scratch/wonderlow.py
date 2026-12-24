import json,glob,os,sys
exec(open('/private/tmp/claude-501/s/719078241382/scratchpad/low2.py').read().split("def rep(")[0])
def go(files):
    n=0
    for f,tag in files:
        cl={}; seen={}; done=set(); menu={}; last=0; gone={}
        for l in open(f,errors='ignore'):
            if '"kind":"tiles"' in l or '"kind": "tiles"' in l:
                for q in json.loads(l)['plots']: cl[(q['x'],q['y'])]=q.get('cl',-1)
            elif '"kind":"state"' in l or '"kind": "state"' in l:
                e=json.loads(l)
                if e.get('frame') or e['turn'] in done: continue
                done.add(e['turn']); last=e['turn']; now=set(); ids={c['id'] for c in e['cities']}
                for c in e['cities']:
                    for b in c['buildable']:
                        if b['t'].startswith('BUILDING') and b.get('s'): menu.setdefault((c['id'],b['t']),{}).update({(s['x'],s['y']):e['turn'] for s in b['s']})
                    for w in c.get('wonders') or []:
                        k=(c['id'],w['type'],w['x'],w['y']); now.add(k); seen.setdefault(k,(e['turn'],c['name']))
                for k in seen:
                    if k not in now and k[0] in ids: gone.setdefault(k,e['turn'])
        n+=len(seen)
        for k in seen:
            if cl.get(k[2:],-1)>=0:
                m=menu.get(k[:2],{}); dry=[s for s in m if cl.get(s,-1)<0]
                print(tag,seen[k][1],k[1][9:],'band',cl[k[2:]]+1,'built t%d'%seen[k][0],'gone',gone.get(k),'| sites offered',len(m),'dry',len(dry),dry[:5],'last turn',last)
    print('wonders in all',n)
go([(f,p[:4]+f.split('/')[-2][-2:]) for p in('103652','124449','140811','165033') for f in sorted(glob.glob(H+'single-20261224T%sZ/*-p[135]/events.jsonl'%p))])
go([(f,'own '+f.split('/')[-2][-9:]) for f in sorted(glob.glob(D+'*/events.jsonl'))])
