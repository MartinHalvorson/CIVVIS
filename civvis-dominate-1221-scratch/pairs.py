# pairs.py BIN RUNKEY SUBSYSTEM CITY [a-b]: live v forecast for one city, turn by turn
import json,glob,subprocess,sys
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; b,r,k,c=sys.argv[1:5]
f=[x for x in glob.glob(S+'logs/*/events.jsonl') if r in x][0]
p=subprocess.run(['nice','-n','10',S+b,f]+(['--turns',sys.argv[5]] if len(sys.argv)>5 else []),capture_output=True,text=True); d=json.loads(p.stdout)
for q in d['subsystems'][k]['pairs']:
    if c in q['key']: print(q['turn'],round(q['live'],1),round(q['sim'],1),round(q['sim']-q['live'],1))
