import json,sys,subprocess,os,shutil,glob
sys.argv=['x','orders-fo1','2']+sys.argv[1:]
src=open('/private/tmp/claude-501/s/925671207554/scratchpad/replay_fallout.py').read()
k,t0=sys.argv[3],int(sys.argv[4])
g=glob.glob; 
src=src.replace("glob.glob(S+'logs/*/events.jsonl')","[x for x in glob.glob(S+'logs/*/events.jsonl') if '%s' in x]"%k).split("with ThreadPoolExecutor(3)")[0]
src=src.replace("cand.sort(key=lambda c:(-c[0],c[1]))","cand=[c for c in cand if c[1]==%d]"%t0)
src=src.replace("shutil.rmtree(q,ignore_errors=True)\n    return d[-16:]","return d[-16:]")
exec(src)
j=jobs[0]; r=one(j); print(r); f,lines,t,i,hot,plots,units,w=j; d=os.path.dirname(f); q=S+f'fo/{os.path.basename(d)}-{t}'; v=str(json.load(open(d+'/summary.json')).get('victory_target') or 'science').lower()
print('hot',sorted(hot)); e=json.loads(lines[i]); ids=[u for u in e['units'] if (u['x'],u['y']) in hot]
for u in ids: print({a:u.get(a) for a in('id','kind','x','y','hp','moves','max_moves','build_charges','embarked','formation')})
cmd=[BIN,'--mirror',q,'--turn',str(t),'--players','6','--victory',v,'--explain']
for g_ in force: cmd+=['--with',g_]
p=subprocess.run(cmd,capture_output=True,text=True); o=json.loads([l for l in p.stdout.splitlines() if l.startswith('{')][-1])
for u in ids: print(u['kind'],[ (x.get('kind'),x['verb'],x.get('x'),x.get('y')) for x in o['orders'] if x.get('subject')==u['id']])
print({k:v for k,v in o.items() if k!="orders"} if len(o)<60 else list(o)); open(S+"fo_raw.txt","w").write(p.stdout+p.stderr)
for l in []:
    if not l.startswith('{') and any(n in l.lower() for n in ('builder','fallout','hazard')): print(l[:260])
shutil.rmtree(q,ignore_errors=True)
