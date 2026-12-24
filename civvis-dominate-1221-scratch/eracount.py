import json,glob,os,collections,statistics as st
S='/Users/civvis/civvis-dominate-1221-scratch/logs/'
warn=[]; ex=[]; dur=[]; gain=collections.Counter(); n=0; avail=collections.Counter(); short=[]
for d in sorted(glob.glob(S+'civvis-*')):
    g=os.path.basename(d)[7:]; last=None; H=[]
    for l in open(d+'/events.jsonl',errors='replace'):
        if '"favor_sources"' not in l: continue
        e=json.loads(l)
        if e.get('frame') or e['turn']==last: continue
        last=e['turn']; H.append(e)
    i0=0
    for i in range(1,len(H)):
        if H[i]['world_era']!=H[i-1]['world_era']:
            seg=H[i0:i]; w=[(x['turn'],x['era_countdown']) for x in seg if x['era_countdown']>=0]
            warn.append(len(w)); dur.append(H[i]['turn']-seg[0]['turn']); p=H[i-1]
            if i0 and len(ex)<8: ex.append((g[4:19],H[i]['turn'],w[:12]))
            if H[i]['dark_age']:
                k=next((x for x in seg if x['era_countdown']>=0),None)
                short.append((g[4:19],H[i]['turn'],'needs',p['normal_age_threshold'],'at warning',k and k['era_score'],k and k['turn'],'at end',p['era_score']))
            i0=i
print('turns of warning',collections.Counter(warn)); print('era length median',st.median(dur)); [print(x) for x in ex]
d=[x for x in short if x[5] is not None]; print(len(short),'dark;',len(d),'with a warning; median short at warning',st.median([x[3]-x[5] for x in d]) if d else None,'at end',st.median([x[3]-x[8] for x in short]),'points gained in the warning',st.median([x[8]-x[5] for x in d]) if d else None)
for x in short[:30]: print(x)
