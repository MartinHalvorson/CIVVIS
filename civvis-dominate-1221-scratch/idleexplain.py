import json,subprocess,sys
S='/Users/civvis/civvis-dominate-1221-scratch/'; B=S+sys.argv[1]; t=sys.argv[2]
force=[x for l in open('/Users/civvis/CIVVIS/deploy/live-force-on.txt') for x in l.split('#')[0].replace(',',' ').split()]
cmd=[B,'--mirror',S+f'idlecase-{t}','--turn',t,'--players','6','--victory','culture','--explain']
for g in force: cmd+=['--with',g]
p=subprocess.run(cmd,capture_output=True,text=True); out=(p.stdout+'\n'+p.stderr).splitlines()
print(len(out),'lines')
for l in out:
    if ('Bhavapura' in l or 'Settler' in l) and '"forced"' not in l[:40]:
        i=l.find('Bhavapura'); print('-',l[max(0,i-300):i+700] if len(l)>1200 else l)
