# servereplay.py BIN RUN FROM TO [grep]: replay logged turns through one persistent decider, print its reasons
import json,subprocess,sys,os,re
S='/Users/civvis/civvis-dominate-1221-scratch/'; b,r,a,z=sys.argv[1],sys.argv[2],int(sys.argv[3]),int(sys.argv[4])
force=[t for l in open('/Users/civvis/CIVVIS/deploy/live-force-on.txt') for t in l.split('#')[0].replace(',',' ').split()]
v=str(json.load(open(S+f'logs/{r}/summary.json')).get('victory_target') or 'science').lower()
cmd=['nice','-n','10',S+b,'--mirror',S+'logs/'+r,'--serve','--fresh-board','--resumed','--explain','--players','6','--victory',v]
for g in force: cmd+=['--with',g]
p=subprocess.run(cmd,input=''.join(f'{t}\n' for t in range(a,z+1)),capture_output=True,text=True,timeout=590)
open(S+'serve.out','w').write(p.stdout); open(S+'serve.err','w').write(p.stderr); print(p.returncode,len(p.stdout.splitlines()),'replies',len(p.stderr.splitlines()),'reasons')
