# routes.py: for each city with an Incoming Trade Routes line, the routes that reach it and who sent them
import json,collections,sys,re
S='/private/tmp/claude-501/s/925671207554/scratchpad/'; sys.path.insert(0,S+'all/tools'); import civ6_yield_drift as y
rank={r[0][7:]:r for r in json.load(open(S+'rank-all.json')) if isinstance(r[2],list)}
st=y.load_states(S+'logs/'+rank['GILGAMESH'][1]); t=max(st); print(sorted(st[t])[:200])
print(json.dumps((st[t].get('trade_routes') or st[t].get('routes') or [])[:2])[:900])
