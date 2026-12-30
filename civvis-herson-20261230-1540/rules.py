from codemap import *
import evidence_floor as ef
folder=REPO/REPORTS
dated = [(found.group(1),path) for path in folder.glob("*.json") if (found:=ef.BATCH_START.search(path.name))]
window=ef.window_of(ef.published_reports(folder,json.loads(max(dated)[1].read_text())))
s=ef.readings(window,'win_delta_pp','win_se_pp')
d=json.loads((REPO/DEITY).read_text())["rules"]
on=set((REPO/LIVE_GENES).read_text().replace(',',' ').split()+(REPO/LANE_GENES/'science.txt').read_text().split())
for t in sorted(gene_rows(REPO),key=lambda x:s.get(x,(0,1))[0],reverse=True):
 a,b=s.get(t,(0,1));v,w,z=d.get(t,(0,1,0))
 print("+" if t in on else ".", t,round(a,2),round(a/b,1),round(v,2),round(z,1))
