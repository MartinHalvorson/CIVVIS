import json,glob,sys
S='/private/tmp/claude-501/s/925671207554/scratchpad/'+sys.argv[1]+'/'; L='/private/tmp/claude-501/s/925671207554/scratchpad/logs/'
civ={}
for r in glob.glob(L+'*'):
    try: j=json.load(open(r+'/summary.json')); civ[r.split('/')[-1]]=(j.get('civ') or j.get('leader') or '?')
    except Exception: pass
for k in sys.argv[2:]:
    g=[]
    for f in glob.glob(S+'*.json'):
        x=json.load(open(f))['subsystems'][k]; run=f.split('/')[-1][:-5]
        if not x.get('n'): continue
        g.append((x['mae']*x['n'],round(x['mae'],2),x['n'],run[-20:],civ.get(run),[(w['turn'],w['key'],round(w['live'],1),round(w['sim'],1)) for w in x['worst'][:4]]))
    g.sort(reverse=True,key=lambda z:z[0]); T=sum(z[0] for z in g); print('==',k,'top 6 games hold',round(100*sum(z[0] for z in g[:6])/T),'%')
    for z in g[:6]: print(round(z[0]),*z[1:])
