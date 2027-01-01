import json,random
named=["siege","moonshot","tourist","holy","tally","foundry","swing"]
r=random.Random(20261232)
def tables(first,n,seats):
    T={}
    for s in range(first,first+n):
        while True:
            t=[r.choice(["jack"]+named) for _ in range(seats)]
            if "jack" in t and any(a not in("jack","foundry") for a in t): break
        T[s]=t
    return T
for name,first,n,seats in(("n10",997300000,150,10),("n8",997400000,250,8)):
    t=tables(first,n,seats); json.dump({"agents":{a:a for a in ["jack"]+named},"tables":t},open(name+".json","w")); print(name,sum(x.count("jack") for x in t.values()))
