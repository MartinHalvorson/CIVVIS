import json,glob,subprocess,sys
S='/Users/civvis/civvis-dominate-1221-scratch/'; b=sys.argv[1]
for g,n,a,z in [('202908Z','Osaka',103,106),('123730Z','Adwa',87,90),('121758Z','Rouen',202,205),('161709Z','Edinburgh',84,87),('101856Z','Gori',121,124),('211604Z','Patna',117,119),('152134Z','Angkor Wat',143,145),('202908Z','Yokohama',225,227),('183345Z','Vimayapura',160,162),('121758Z','Rouen',206,207)]:
    f=[x for x in glob.glob(S+'logs/*/events.jsonl') if g in x.split('/')[-2]]
    f=f[0]; d=json.loads(subprocess.run([S+b,f,'--turns',f'{a-1}-{z}'],capture_output=True,text=True).stdout)
    print('##',g,n)
    for t in range(a,z+1):
        r={}
        for k in('food','production','gold','science','culture','faith','loyalty'):
            for q in d['subsystems']['city_'+k]['pairs']:
                if q['key']==n and q['turn']==t: r[k]=(round(q['live'],1),round(q['sim']-q['live'],1))
        print('  ',t,{k:f"{v[0]}{v[1]:+}" for k,v in r.items()})
