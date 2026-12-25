# which plots can a drought start on? board of all seats up to turn T, plots whose whole ring passes a test
import json,glob,os,collections,sys
H=os.path.expanduser('~/civvis-civ6-runs/hotseat/'); W=74
def board(run,T):
    B={}
    for f in sorted(glob.glob(H+run+'/*-p*/events.jsonl')):
        for l in open(f,errors='ignore'):
            if '"kind":"tiles"' not in l: continue
            try: e=json.loads(l,strict=False)
            except Exception: continue
            if e.get('turn',0)>T: continue
            for p in e['plots']:
                k=(p['x'],p['y']); 
                if k not in B or B[k][0]<=e['turn']: B[k]=(e['turn'],p)
    return {k:v[1] for k,v in B.items()}
def ring(x,y):
    o=y&1; r=[(x+1,y),(x-1,y)]+[(x+(0 if not o else 1),y+1),(x-(1 if not o else 0),y+1),(x+(0 if not o else 1),y-1),(x-(1 if not o else 0),y-1)]
    return [((a)%W,b) for a,b in r]
if __name__=='__main__':
    for run,T,real,cen in (('single-20261224T214233Z',25,5,[(59,38),(58,38)]),('single-20261224T214233Z',69,5,[(59,38)]),('single-20261224T225040Z',30,7,[(60,11),(59,16)]),('single-20261224T225040Z',39,9,[(58,16)])):
        B=board(run,131 if T>60 else T+0); B2=board(run,131)
        print(run,T,'plots seen',len(B),'by the end',len(B2),'sample',{k:v for k,v in B2[cen[0]].items()} if cen[0] in B2 else None)
        for c in cen: print('   centre',c,[(B2.get(q,{}).get('t','?')[8:],B2.get(q,{}).get('f'),B2.get(q,{}).get('im') or B2.get(q,{}).get('imp')) for q in [c]+ring(*c)])
        flat=('TERRAIN_GRASS','TERRAIN_PLAINS'); g2=flat+('TERRAIN_GRASS_HILLS','TERRAIN_PLAINS_HILLS')
        for nm,terr in(('flat grass/plains',flat),('grass/plains with hills',g2),('any land',None)):
            ok=lambda p: p and not p.get('f') and (p['t'] in terr if terr else not p.get('w') and 'MOUNTAIN' not in p['t'])
            print('   ',nm,'whole ring:',sum(1 for k in B2 if ok(B2[k]) and all(ok(B2.get(q)) for q in ring(*k))),' centre alone:',sum(1 for k in B2 if ok(B2[k])),'(real picks from %d)'%real)
