# builds.py BIN OUT.json: every logged build quote, host turns v ours
import sys,json,glob,subprocess,collections,os,concurrent.futures as cf
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; B,OUT=sys.argv[1:3]
runs=sorted(os.path.basename(os.path.dirname(p)) for p in glob.glob(S+'logs/*/events.jsonl'))
def one(r):
    o=subprocess.run([B,'--mirror',S+'logs/'+r,'--audit-builds'],capture_output=True,text=True)
    return r,[json.loads(l) for l in o.stdout.splitlines()],o.stderr[-300:]
off=[];tot=collections.Counter();un=collections.Counter();item=collections.defaultdict(lambda:[0,0])
with cf.ThreadPoolExecutor(6) as ex:
    for r,ls,err in ex.map(one,runs):
        if not ls: print('nothing from',r,err); continue
        for l in ls:
            if 'compared' in l:
                tot['compared']+=l['compared']; tot['same']+=l['same']; un.update(l['unnamed'])
                for k,(n,s) in l['items'].items(): item[k][0]+=n; item[k][1]+=s
            else: off.append((r,l))
json.dump([off,item],open(OUT,'w'))
print(dict(tot),f"{100*tot['same']/max(1,tot['compared']):.2f}% same"); print('unnamed',un.most_common(20))
