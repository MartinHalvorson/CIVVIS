import csv,json,glob
B='/private/tmp/claude-501/s/585736061122/scratchpad/games/'; H='/Users/civvis/civvis-civ6-runs/hotseat/'
for g,run in (('races1','single-20261224T214233Z'),('races2','single-20261224T225040Z')):
    W={}; F={}
    for r in csv.reader(open(B+g+'/Game_Boosts.csv'),skipinitialspace=True):
        if r and r[0].isdigit() and r[2]=='TECH_WRITING': W.setdefault(int(r[1]),(int(r[0]),r[3]))
    for f in sorted(glob.glob(H+run+'/*-p[1-5]/events.jsonl')):
        p=int(f.split('-p')[-1][0]); cs=rv=None; wt=None
        for l in open(f,errors='ignore'):
            if '"kind":"state"' in l:
                e=json.loads(l,strict=False)
                if cs is None and e.get('minors'): cs=e['turn']
                if rv is None and e.get('rivals'): rv=e['turn']
                if wt is None and any('writing' in str(t).lower() for t in e.get('techs') or []): wt=e['turn']
                if e['turn']>70: break
        print(g,'seat',p,'Writing boost',W.get(p),'first city-state t%s'%cs,'first rival t%s'%rv,'Writing known t%s'%wt)
