from progress import *
def measure(r,name):
 if name=='decision':return (r['first_victory']or{}).get('turn',251)
 if name=='port':return r['spaceport'].get('0',251)
 if name=='finish':return r['finish']or 251
 if name=='gap':return measure(r,'finish')-measure(r,'decision')
 if name=='flight':return measure(r,'finish')-measure(r,'exoplanet_expedition')
 if name=='ramp':return measure(r,'exoplanet_expedition')-measure(r,'port')
 if name=='finaltech':return measure(r,'exoplanet_expedition')-measure(r,'launch_mars_colony')
 if name=='founded4':return r['city_turns'][2] if len(r['city_turns'])>2 else 251
 if name.endswith(('100','125','150')):
  f,t=name[:-3],name[-3:]
  if t in r['marks'] and measure(r,'decision')>=int(t)and r['marks'][t][0]['alive']:return r['marks'][t][0][f]
  return
 return r['our_projects'].get(name,251)
def timeline(data,names):
 key=names[0]
 assert all(data[n].keys()==data[key].keys() for n in names)
 print('stat',*names)
 for m in 'founded4 cities100 pop100 campuses100 production100 science100 techs100 techs125 cities150 pop150 science150 techs150 boosted_techs150 production150 port launch_earth_satellite launch_moon_landing launch_mars_colony exoplanet_expedition ramp finaltech flight finish decision gap'.split():
  cells=[]
  for i in sorted(data[key]):
   pair=[measure(data[t][i],m)for t in names]
   if None not in pair:cells.append(pair)
  if cells:print(m,len(cells),*[round(fmean(x),2)for x in zip(*cells)],stat([x[-1]-x[0]for x in cells]))
 for n in names:
  a=list(data[n].values())
  print(n,'finished',sum(bool(x['finish'])for x in a),'early port',sum(measure(x,'port')<=150 for x in a),'satellite',sum(measure(x,'launch_earth_satellite')<=160 for x in a),'early expedition',sum(measure(x,'exoplanet_expedition')<=180 for x in a))
if __name__=='__main__':
 timeline(table('history','science'),['pre','middle','post'])
