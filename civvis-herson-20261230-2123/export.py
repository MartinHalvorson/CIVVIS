import csv, json, hashlib
from pathlib import Path
import capture
from read import xs, hs
late=json.load(open("followup.json"))
obs={(r['tag'],r['t'],r['f'],r['uid']):r for r in hs}
assert len(obs)==len(hs)
for row in capture.offers:
    r=obs[row['game'],row['turn'],row['frame'],row['trader']]
    if row['turn']>=98:
        assert row['absent_after_5'] is None
        row['absent_after_5']=int(r['uid'] not in late[r['tag']][str(r['t']+5)])
    row.update(origin=r['name'],origin_x=r['origin'][0],origin_y=r['origin'][1],dest_x=r['m']['dest_x'],dest_y=r['m']['dest_y'],dest_player=r['m']['dest_player'],absent_next_turn=r['gone1'])
    row.update(r['m']['yields'])
capture.table('offers.csv',capture.offers)
all_cases=[]
def log(name):
    return {str(s[1]):(int(s[2]),int(s[3])) for line in Path(name).read_text().splitlines() if (s:=line.split()) and s[0].isdigit()}
gold=log('gold.log')
food=log('food.log')
for folder,label in [('.','first'),('holdout','additional'),('fresh','independent')]:
    p=Path(folder)
    before,after=log(p/'plain.log'),log(p/'safe.log')
    rec={x['tag']:x['c']['new'] if 'new' in x['c'] else 0 for x in xs}
    for q in json.load(open(p/'cases.json')):
        tag=q['tag']
        assert before[tag][0]==after[tag][0]
        row=dict(cohort=label,game=tag,lane=q["lane"],frames=before[tag][0],starts=rec.get(tag),routes_before=before[tag][1],routes_after=after[tag][1],routes_production_removed=None,routes_food_removed=None)
        if tag in gold:
            assert gold[tag][0]==before[tag][0]==food[tag][0]
            row.update(routes_production_removed=gold[tag][1],routes_food_removed=food[tag][1])
        all_cases.append(row)
capture.table('recordings.csv',all_cases)
