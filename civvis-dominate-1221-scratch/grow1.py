import json,collections,math
R=[r for r in json.load(open('grow.json')) if r['pop']>0]; C=collections.Counter
thr=lambda n:15+8*(n-1)+math.trunc((n-1)**1.5)
hm=lambda x:1 if x>=2 else .5 if x>=1 else .25 if x>=-4 else 0
am=lambda s:20 if s>=5 else 10 if s>=3 else 0 if s>=0 else -15 if s>=-2 else -30 if s>=-4 else -100
ym=lambda s:20 if s>=5 else 10 if s>=3 else 0 if s>=0 else -10 if s>=-2 else -20 if s>=-4 else -30 if s>=-6 else -40
print(len(R))
for name,f in {'threshold/2':lambda r:(r['growth_threshold'],int(thr(r['pop'])*.5)),'housing mult':lambda r:(r['housing_growth_mult'],hm(r['housing']-r['pop'])),'needed':lambda r:(r['amenities_needed'],(r['pop']+1)//2),'amenity growth':lambda r:(r['happiness_growth_mult'],am(r['amenities']-r['amenities_needed'])),'amenity yields':lambda r:(r['happiness_yield_mult'],ym(r['amenities']-r['amenities_needed']))}.items():
    c=C(); w=C()
    for r in R:
        a,b=f(r); 
        if a is None: c['none']+=1; continue
        ok=abs(a-b)<.01; c[ok]+=1
        if not ok: w[(r['pop'],r['housing']-r['pop'],r['amenities']-r['amenities_needed']) if 'needed'!=name else r['pop'],a,b]+=1
    print(name,dict(c),w.most_common(6))
