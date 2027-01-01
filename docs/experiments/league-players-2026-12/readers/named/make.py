import json,random
named=["siege","moonshot","tourist","holy","swing","tally","foundry"]
r=random.Random(20261230)
agents={a:a for a in ["jack"]+named}
mix={}
for s in range(997000000,997000200):
    while True:
        t=[r.choice(["jack"]+named) for _ in range(10)]
        # one of ours at least, and one player that names its victory
        if "jack" in t and any(a not in("jack","foundry") for a in t): break
    mix[s]=t
chal={}
for s in range(997100000,997100150):
    t=["jack"]*10
    for seat in r.sample(range(10),2): t[seat]=r.choice(named)
    if not any(a not in("jack","foundry") for a in t): t[t.index("foundry")]="moonshot"
    chal[s]=t
for n,x in(("mix",mix),("chal",chal)): json.dump({"agents":agents,"tables":x},open(f"{n}.json","w"))
print(sum(t.count("jack") for t in mix.values()),sum(t.count("jack") for t in chal.values()))
