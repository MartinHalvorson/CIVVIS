import json,glob,sys,collections,re
R='/Users/civvis/civvis-civ6-runs/hotseat/'
P=re.compile(r'\{"alliance":("[a-z_]*"|null),"friendship":(true|false)[^{}]*?"player":(\d+)')
for run in sys.argv[1:]:
    print('==',run)
    for f in sorted(glob.glob(R+run+'/*-p[1-5]/decisions.jsonl')):
        A=collections.Counter(); fr=collections.Counter(); ta={}; tf={}
        for l in open(f,errors='ignore'):
            m=re.search(r'"turn":(\d+)',l); t=int(m.group(1)) if m else -1
            for a,b,p in set(P.findall(l)):
                if a!='null': A[a.strip('"'),p]+=1; ta.setdefault((a.strip('"'),p),[]).append(t)
                if b=='true': fr[p]+=1; tf.setdefault(p,[]).append(t)
        print(f.split('-')[-1].split('/')[0],'ALLIANCE',{k:(len(v),min(v),max(v)) for k,v in ta.items()},'FRIEND',{k:(len(v),min(v),max(v)) for k,v in tf.items()})
    for f in sorted(glob.glob(R+run+'/*-p[1-5]/events.jsonl')):
        rel={}; op={}
        for l in open(f,errors='ignore'):
            if '"kind":"state"' in l:
                e=json.loads(l,strict=False)
                for r in e.get('rivals') or []:
                    y=rel.setdefault(r['player'],[])
                    if not y or y[-1][1]!=r.get('diplomatic_state'): y.append((e['turn'],r.get('diplomatic_state')))
        print(f.split('-')[-1].split('/')[0],{p:' '.join('%d:%s'%(t,str(s).replace('DIPLO_STATE_','')[:9]) for t,s in y) for p,y in rel.items()})
