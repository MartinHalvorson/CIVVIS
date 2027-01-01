"""coins.py: which test rules each Science and free seat was dealt, from the seed alone (one_game.rs, deal_one_wonder_each, seeds from 1,019,000,000). coins(rows, rules) -> {(seed,seat): set}."""
import collections
M=(1<<64)-1
rotl=lambda x,k:((x<<k)|(x>>(64-k)))&M
class Rng:
    def __init__(s,seed):
        s.s=[]; sm=seed&M
        for _ in range(4):
            sm=(sm+0x9E3779B97F4A7C15)&M; z=sm
            z=((z^(z>>30))*0xBF58476D1CE4E5B9)&M; z=((z^(z>>27))*0x94D049BB133111EB)&M; s.s.append(z^(z>>31))
    def next(s):
        a=s.s; r=(rotl((a[0]+a[3])&M,23)+a[0])&M; t=(a[1]<<17)&M
        a[2]^=a[0]; a[3]^=a[1]; a[1]^=a[2]; a[0]^=a[3]; a[2]^=t; a[3]=rotl(a[3],45); return r
def coins(rows,rules,below=lambda g,n:g.next()%n):
    seats=collections.defaultdict(list)
    for r in rows:
        if r['player_target'] in('science','civvis'): seats[r['seed']].append(r['seat'])
    out={}
    for seed,who in seats.items():
        who=sorted(who); g=Rng(((seed*0x9E3779B97F4A7C15)&M)^0x3C6EF372FE94F82B)
        for last in range(len(who)-1,0,-1):
            j=below(g,last+1); who[last],who[j]=who[j],who[last]
        for p in who: out[seed,p]={x for x in rules if below(g,2)==0}
    return out
