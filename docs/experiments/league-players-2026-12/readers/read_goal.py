"""read_goal.py BASE ARM...: wins of the seats dealt each goal, the same seats on the same maps, error clustered by game."""
import json,sys,collections,math
def load(p):
    d={}
    for l in open(p+'.jsonl'):
        r=json.loads(l)
        if 'player_target' in r: d[r['seed'],r['seat']]=r
    return d
base=load(sys.argv[1])
for a in sys.argv[2:]:
    arm=load(a); both=base.keys()&arm.keys()
    assert all(base[k]['player_target']==arm[k]['player_target'] for k in both)
    same=sum(base[k]['turn']==arm[k]['turn'] and base[k]['winner']==arm[k]['winner'] for k in both)
    print(a,len({k[0] for k in both}),'games;',same//10,'ended the same')
    for goal in sorted({r['player_target'] for r in base.values()}):
        ks=[k for k in both if base[k]['player_target']==goal]
        per=collections.defaultdict(float)
        for k in ks: per[k[0]]+=arm[k]['win']-base[k]['win']
        n=len(ks); m=sum(per.values())/n
        # clustered by game, ratio form
        c=collections.Counter(k[0] for k in ks); G=len(c)
        se=math.sqrt(sum((per[g]-m*c[g])**2 for g in c)*G/(G-1))/n
        b=sum(base[k]['win'] for k in ks); w=sum(arm[k]['win'] for k in ks)
        how=lambda d:dict(collections.Counter(d[k]['victory'] for k in ks if d[k]['win']))
        print(f"  {goal:11} {n:4} seats {b:3} -> {w:3}  {100*b/n:5.1f}% -> {100*w/n:5.1f}%  {100*m:+5.1f} (error {100*se:.1f}, z {m/se if se else 0:+.1f}) {how(base)} -> {how(arm)}")
