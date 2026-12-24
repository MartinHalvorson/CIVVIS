# What a real city's defense strength is, for our Capital and other cities, against the strongest melee we have
import json,glob,os
B=os.path.expanduser('~/civvis-dominate-1221-scratch/logs/')
f=sorted(glob.glob(B+'*/events.jsonl'))[0]
for line in open(f,errors='ignore'):
    if 'available_policies' in line:
        d=json.loads(line)
        if d.get('kind')=='state' and (d.get('turn') or 0)>=30:
            c=d['cities'][0]; print(sorted(c.keys())); print({k:c[k] for k in c if 'def' in k or 'str' in k or 'garr' in k or 'cap' in k or 'pal' in k}); break
