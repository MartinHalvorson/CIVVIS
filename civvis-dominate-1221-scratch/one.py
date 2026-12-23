import json,subprocess,sys,glob
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; k,t,n,b=sys.argv[1:5]
d=[x for x in glob.glob(S+'logs/*') if k in x][0]
force=[t for l in open('/Users/civvis/CIVVIS/deploy/live-force-on.txt') for t in l.split('#')[0].replace(',',' ').split()]
v=str(json.load(open(d+'/summary.json')).get('victory_target') or 'science').lower()
cmd=[S+b,'--mirror',d,'--turn',t,'--players','6','--victory',v]
for g in force: cmd+=['--with',g]
p=subprocess.run(cmd,capture_output=True,text=True)
for l in p.stdout.splitlines()+p.stderr.splitlines():
    if l.startswith('{'):
        o=json.loads(l); print({a:(type(b).__name__) for a,b in o.items()}); print([x for x in o['orders'] if x.get('kind')=='produce'][:12]); 
        for a,b in o.items():
            if a!='orders' and n in json.dumps(b,ensure_ascii=False):
                for x in (b if isinstance(b,list) else [b]):
                    if n in json.dumps(x,ensure_ascii=False): print(a,json.dumps(x,ensure_ascii=False)[:500])
    elif n in l: print(l[:300])
