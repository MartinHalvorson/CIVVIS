const byId=id=>document.getElementById(id);
const data=JSON.parse(byId('report').textContent);
const node=(tag,text='',cls='')=>{
 const d=document.createElement(tag);d.textContent=text;d.className=cls;return d;
};
const link=(title,url)=>{const a=node('a',title);a.href=url;return a};
const pr=n=>link('#'+n,'https://civvis.ai/github/pull/'+n);
const geneUrl=g=>'data/genes.html#'+encodeURIComponent(g);
const fmt=(n,d=2)=>n==null?'—':n.toLocaleString('en-US',{minimumFractionDigits:d,maximumFractionDigits:d});
const plus=(n,d=2)=>n==null?'—':(n>0?'+':'')+fmt(n,d);
const percentage=n=>fmt(n*100,1)+'%';
const cell=(w,cls)=>node('td',w,cls);
const turnLead=data.additions.seat_changes?.['frames-on'];
if(turnLead){
 const t=turnLead, lead=byId('turnLead');
 lead.hidden=false;
 lead.append(node('strong','The turn repair raised wins from '+t.wins_before+' to '+t.wins_after+
   ' in the same '+t.seats+' enabled seats. '),'Across '+t.maps+' paired maps that is '+plus(+t.delta_pp)+
   ' percentage points (95% interval '+plus(+t.low95)+' to '+plus(+t.high95)+
   '). The gene stays opt-in. The live game uses a separate turn loop. ',link('Seat results','data/seat-changes.csv'));
}
if(data.additions.integration?.length){
 const revisions=data.additions.integration;
 const merged=revisions.filter(r=>r.status==='merged').length;
 const closed=revisions.filter(r=>r.status==='closed').length;
 byId('changes').hidden=false;
 byId('changesHeadline').textContent='Review '+revisions.length+' proposals · '+merged+' merged'+
   (closed?' · '+closed+' withheld':'')+(merged+closed<revisions.length?' · '+(revisions.length-merged-closed)+' open':'');
 for(const r of revisions){
  const tr=node('tr'), ref=cell(''), what=cell(''), status=cell(''), tests=cell('');
  ref.append(pr(r.pr));
  const area=node('small',r.area+' · ');area.append(link('Patch','review/'+r.pr+'.patch'));
  what.append(r.change,area);
  status.append(({ready:'Open',closed:'Withheld',draft:'Draft',merged:'Merged'})[r.status]);
  if(r.merge)status.append(node('br'),node('code',r.merge.slice(0,10)));
  if(r.checked_at)status.append(node('small',r.checked_at.slice(11,16)+' UTC'));
  tests.append(r.local_suite,node('small',r.successful_workflows+' / '+r.workflows+' workflows green'));
  if(r.cargo_test)tests.append(node('small','cargo-test '+r.cargo_test.replaceAll('_',' ')));
  tr.append(ref,what,status,tests,cell(r.disposition));byId('changesRows').append(tr);
 }
}
const labels=[
 ['wins','CIVVIS wins','#086c5a'],['science','Rival Science','#b7522d'],
 ['eliminations','Eliminations','#7d898e'],['culture','Rival Culture','#856994'],
 ['other','Other rival wins','#cba85c']
];
function field(){
 const strategy=byId('lane').value,sel=byId('diplo'),metric=byId('resource');
 for(const opt of sel.options)opt.disabled=!data.field[strategy+'-'+opt.value];
 if(sel.selectedOptions[0].disabled)sel.value='all';
 const g=data.field[strategy+'-'+sel.value], [l,r]=g.interval;
 const parts=(data.additions.gap||[]).filter(r=>r.lane===strategy&&r.diplomatic===sel.value);
 byId('gapPanel').hidden=!parts.length;
 byId('gapRows').replaceChildren();
 for(const point of parts){
  const tr=node('tr');
  tr.append(cell('Turn '+point.mark),cell(point.games));
  for(const key of ['effect_cities','effect_population_per_city','effect_science_per_person','mean_gap']){
   tr.append(cell(plus(point[key],1),point[key]<0?'good':''));
  }
  byId('gapRows').append(tr);
 }
 byId('rate').replaceChildren(percentage(g.wins/g.games),node('small',g.wins+' of '+g.games+' games · '+fmt(l,1)+'–'+fmt(r,1)+'%'));
 const stack=byId('stack'),list=byId('outcomes');
 stack.replaceChildren();list.replaceChildren();
 for(const [key,label,color] of labels){
  const count=g.endings[key]||0,rate=percentage(count/g.games);
  if(count){
   const band=node('span');band.title=label+' · '+rate;band.style.background=color;band.style.flex=String(count);
   stack.append(band);
  }
  const item=node('div','','outcome'),swatch=node('i','','swatch');swatch.style.background=color;
  item.append(swatch,node('span',label),node('b',count),node('small',rate));list.append(item);
 }
 byId('chartTitle').textContent='Median '+metric.selectedOptions[0].text;
 const graph=byId('graph'),rows=g.milestones[metric.value];
 const peak=Math.max(1,...rows.flatMap(row=>[row.ours,row.rival]));
 graph.replaceChildren();
 for(const row of rows){
  const col=node('div','','pace'),tick=node('div','T'+row.turn,'tick');
  tick.append(node('small','n = '+row.games));col.append(tick);
  for(const [name,value,color] of [['CIVVIS',row.ours,'#087263'],['Best observed rival',row.rival,'#9cb8b3']]){
   const bar=node('div','','pair'),i=node('i');i.style.width=(Math.max(value||0,0)/peak*80)+'%';i.style.background=color;
   bar.append(i,fmt(value,Number.isInteger(value)?0:1));bar.title=name+' at turn '+row.turn+' · '+fmt(value,1);
   bar.setAttribute('aria-label',bar.title);col.append(bar);
  }
  graph.append(col);
 }
}
for(const k of ['lane','diplo','resource'])byId(k).onchange=field;
field();
function models(){
 const labels={Firaxis:'Live Firaxis',Simulation:'Calibrated · full control',calibrated:'Calibrated · shared maps',faithful:'Faithful · shared maps'};
 const dest=byId('fieldRows');dest.replaceChildren();
 for(const g of data.additions.fields.filter(r=>r.turn===Number(byId('modelTurn').value))){
  const tr=node('tr');
  tr.append(cell(labels[g.field]),cell(g.measured+' / '+g.maps),cell(fmt(g.our_cities,1)),cell(fmt(g.leader_cities,1)),
    cell(fmt(g.science,1)),cell(fmt(g.rival_science,1)),cell(plus(g.median_gap,1)),cell(g.wins+' / '+g.maps));
  dest.append(tr);
 }
}
byId('modelTurn').onchange=models;
models();
function progress(){
 const names={live:'Live Firaxis','calibrated-subset':'Calibrated · shared maps','faithful-subset':'Faithful · shared maps',
   'theater-control':'Theater · control','theater-candidate':'Theater · revised',
   'theater-holdout-control':'Fresh Theater · control','theater-holdout-candidate':'Fresh Theater · revised',
   'housing-control':'Neighborhood · control','housing-candidate':'Neighborhood · first version'};
 const dest=byId('progressRows');dest.replaceChildren();
 for(const row of data.additions['race-progress']||[]){
  if(row.subset!==byId('raceSubset').value)continue;
  const tr=node('tr');tr.append(cell(names[row.group]||row.group),cell(row.games),cell(fmt(row.median_turn,1)));
  for(const k of ['ports','stage1','stage2','stage3','stage4','wins'])tr.append(cell(row[k]));
  dest.append(tr);
 }
}
byId('raceSubset').onchange=progress;
progress();
if(data.additions.queue){
 const {rival_science:n,no_recorded_rocket:missing,completed:a,missed:b,median_build_window:duration}=data.additions.queue;
 byId('queueSummary').textContent='In '+n+' live losses to rival Science, '+missing+
 ' games had no recorded Rocketry and '+b.games+' more reached it without completing a Spaceport. Those '+
 b.games+' games had a median of '+b.median_remaining+' turns left. The '+a.games+
 ' that completed a Spaceport took a median of '+duration+' turns from Rocketry. Of the '+b.games+
 ' misses, '+b.active+' showed active construction and '+b.recorded_pause+' showed a pause.';
}
if(data.preview)byId('preview').textContent='Results are still being collected. Only completed comparisons are shown.';
for(const g of data.confirmation.live_flags.sort((a,b)=>+a.original_pp-b.original_pp)){
 const tr=node('tr');
 const label=cell('');label.append(link(g.gene,geneUrl(g.gene)));
 tr.append(label,cell(plus(+g.original_pp),'bad'),cell(fmt(g.se)),cell(plus(g.lo)+' to '+plus(g.hi)),
           cell(plus(g.next_pp),g.next_pp<0?'bad':''),cell(fmt(g.next_se_pp)),
           cell(plus(g.second),g.second<0?'bad':''),cell(fmt(g.second_se)),
           cell(plus(g.third),g.third<0?'bad':''),cell(fmt(g.third_se)));
 byId('flags').append(tr);
}
for(const g of data.additions.startup||[]){
 const tr=node('tr'),name=cell('');
 name.append(link(g.gene,geneUrl(g.gene)));
 tr.append(name,cell(g.live?'Yes':'No'),cell(g.all),cell(g.science),cell(g.matched),cell(g.culture));
 byId('startupRows').append(tr);
}
function secondary(){
 const metric=byId('secondaryMetric').value, scope=byId('secondaryScope').value;
 const set=data.additions.secondary.filter(r=>r.metric===metric);
 const matches=set.filter(r=>scope==='all'||r[scope]);
 const note=metric==='cpu'?'Percent change in CPU per turn per enabled seat. Negative values are faster.':
  'Difference in technologies between enabled and disabled seats. Positive values mean more technologies.';
 byId('secondaryNote').textContent=matches.length+' of '+set.length+' initial signals. '+note;
 const body=byId('secondaryRows');body.replaceChildren();
 for(const r of matches){
  const tr=node('tr'),label=cell('');
  label.append(link(r.gene,geneUrl(r.gene)));tr.append(label);
  for(const k of ['original','first','second']){
   const value=cell(plus(r[k],3));
   value.title='SE '+fmt(k==='original'?r.se:r[k+'_se'],3);tr.append(value);
  }
  tr.append(cell(plus(r.adjusted_win_pp),r.win_flag==='positive'?'good':r.win_flag==='negative'?'bad':''),
            cell(r.deployment?'On':'Off'),cell(r.live?'Yes':'No'));body.append(tr);
 }
}
if(data.additions.secondary?.length){
 byId('secondaryBox').hidden=false;
 byId('secondaryMetric').onchange=byId('secondaryScope').onchange=secondary;
 secondary();
}
function results(race){
 const mode=race?'race':'screen',metric=byId(race?'raceMeasure':'measure').value;
 const dest=byId(race?'race':'tournament');
 const trials=data.trials.filter(t=>t[mode]&&t[mode].metrics[metric]);
 const multiplier=race&&['win','landed'].includes(metric)?100:1;
 const digits=metric==='cpu_turn'?4:2;
 const lower=['civilians_lost','cities_lost','unordered_share_pp','cpu_turn','restricted_landing','spaceport',
  'launch_earth_satellite','launch_moon_landing','launch_mars_colony','exoplanet_expedition'].includes(metric);
 const abs=trials.flatMap(t=>{const v=t[mode].metrics[metric];return [Math.abs(v.low95),Math.abs(v.high95)]});
 const extent=Math.max(0.0001,...abs)*1.05;
 const marker=fmt(extent*multiplier,digits);
 const table=node('table'),head=node('thead'),tr=node('tr'),body=node('tbody');
 dest.replaceChildren();
 if(!race)byId('measureNote').textContent=metric==='cpu_turn'?
  'One CPU reading per game divided by its completed turns. These strategy trials can change the game itself. Lower is faster.':
  'Before and after show the within-map difference for seats with the gene enabled. Δ shows how that difference changed. The interval covers the paired change. '+(lower?'Lower':'Higher')+' is better.';
 if(!trials.length){dest.append(node('p','No complete pairs for this selection.','explain'));return}
 for(const name of ['Change','Pairs¹','Before','After','Δ','95% interval','−'+marker+' to +'+marker]){
  const th=node('th',name);th.scope='col';tr.append(th);
 }
 head.append(tr);table.append(head,body);
 for(const t of trials){
  const result=t[mode], v=result.metrics[metric], row=node('tr');
  const sign=v.low95>0?1:v.high95<0?-1:0;
  const tone=sign?(sign===(lower?-1:1)?'good':'bad'):'';
  const name=cell('');
  const note=node('small',result.changed+' of '+result.games+' results changed · ');
  note.append(link('Gene',geneUrl(t.gene)));
  name.append(link(t.title,'experiments/'+t.key+'/'+mode+'.csv'),note);
  if(!race&&metric==='win_pp'){
   const bounds=data.additions.precision[t.key+'-screen'];
   name.append(node('small','95% interval for the revised gap alone '+plus(bounds.after_low95)+' to '+plus(bounds.after_high95)));
  }
  const display=x=>(race||metric==='cpu_turn'?fmt:plus)(multiplier*x,digits);
  const whisker=cell(''),rail=node('span','','range '+tone),line=node('i'),dot=node('b');
  line.style.left=(50+50*v.low95/extent)+'%';line.style.width=(50*(v.high95-v.low95)/extent)+'%';
  dot.style.left=(50+50*v.delta/extent)+'%';rail.append(line,dot);whisker.append(rail);
  const diff=plus(multiplier*v.delta,digits),band=plus(multiplier*v.low95,digits)+' to '+plus(multiplier*v.high95,digits);
  rail.setAttribute('role','img');rail.setAttribute('aria-label',diff+' with 95% interval '+band);
  row.append(name,cell(v.informative),cell(display(v.control)),cell(display(v.candidate)),cell(diff,tone),cell(band),whisker);
  body.append(row);
 }
 const viewport=node('div','','panel');viewport.tabIndex=0;viewport.append(table);
 const foot=race?'¹ Each pair has readings in both builds for this measure.':
  '¹ The contrast needs both enabled and disabled seats with readings on the same map. Game-level times include all maps.';
 dest.append(viewport,node('p',metric==='cpu_turn'?'¹ All completed game pairs.':foot,'note'));
}
byId('measure').onchange=()=>results(false);
byId('raceMeasure').onchange=()=>results(true);
results(false);results(true);
const seeds=data.additions.seeds||[];
if(seeds.length){
 const scope=byId('seedScope'),choice=byId('seedSelect'),trial=byId('seedTrial');
 const key=r=>r.trial+'-'+r.mode;
 const inSet=r=>key(r)===trial.value;
 const filter=r=>({moved:+r.change_numerator!==0,positive:+r.change_numerator>0,negative:+r.change_numerator<0,
                   winner:+r.changed_winner===1,changed:+r.changed===1,all:true})[scope.value];
 const freshPlan=()=>{
  const r=seeds.find(inSet),n=Number(byId('futurePairs').value);
  const summary=data.additions.precision[key(r)];
  const index=data.trials.findIndex(t=>t.key===r.trial);
  byId('housingPlan').hidden=r.trial!=='housing';
  const updated=r.trial==='housing'&&byId('housingVersion').value==='update';
  const first=(updated?812430000:812300000+index*10000)+(r.mode==='race'?5000:0);
  const width=summary['half_width_'+n];
  const cost=data.trials[index][r.mode].metrics.cpu_seconds;
  const time=cost?' About '+fmt(n*(cost.control+cost.candidate)/3600,1)+' CPU hours for both builds.':'';
  byId('planInfo').textContent=fmt(2*n,0)+' games across both builds.'+time+(updated?
    (cost?' Cost uses the first timing rule.':'')+' We have no estimate of precision for the revised rule.':width==null?
    ' Too few changes for a reliable precision projection.':
    ' A 95% interval for the change in win probability might span about ±'+fmt(width)+' percentage points.');
  const sign=summary.sign_p==null?'':' Paired sign test for first wins gives p = '+fmt(summary.sign_p,3)+'.';
  byId('leverage').textContent=(updated?'For the first timing rule only, leaving':'Leaving')+' out one map at a time, the measured change ranges from '+
    plus(summary.leave_one_out_min)+' to '+plus(summary.leave_one_out_max)+' percentage points.'+sign;
  const parts=(data.additions.splits||[]).filter(p=>p.trial===r.trial);
  if(r.mode==='screen'&&parts.length===5){
   const [first,last,all,noDip,noBoth]=parts.map(p=>p.change_pp?plus(+p.change_pp):'unavailable');
   byId('leverage').append(' The two halves of this sample gave '+first+' and '+last+
     ' points. With all victories open, Diplomatic off, and both Diplomatic and Religious off the estimates were '+
     all+', '+noDip+' and '+noBoth+' points. These splits reuse the same maps.');
  }
  byId('planCommand').textContent='python3 retest.py '+r.trial+' '+r.mode+
    (updated?' --housing-update':'')+' --seed '+first+' --games '+n;
 };
 byId('futurePairs').onchange=byId('housingVersion').onchange=freshPlan;
 const showSeed=()=>{
  const row=seeds.find(r=>r.seed===choice.value&&inSet(r));
  byId('seedPair').hidden=!row;
  if(!row)return;
  const mask={none:'All victories open',diplomatic:'Diplomatic off','diplomatic+religious':'Diplomatic and Religious off'};
  const context=byId('seedContext');
  context.replaceChildren(pr(row.pr),' · '+mask[row.blocked]+' · ');
  context.append(row.mode==='race'?'Our Science seat was '+row.enabled_civs+'.':
      +row.enabled===0?'No seats drew the gene.':'Enabled for '+row.enabled_civs+'.');
  const cards=byId('winnerCards');cards.replaceChildren();
  for(const arm of ['control','candidate']){
   const item=node('article'),victor=row[arm+'_civilization'],result=row[arm+'_victory'],side=row[arm+'_group'];
   const tag=row.mode==='race'?(side==='enabled'?'CIVVIS':'Rival'):(side==='enabled'?'Gene on':'Gene off');
   const title=victor?victor+' · '+tag:'No winner';
   item.append(node('small',arm==='control'?'Before':'After'),node('h3',title),
               node('p',(result?result[0].toUpperCase()+result.slice(1)+' · ':'')+'Turn '+row[arm+'_turn']));
   cards.append(item);
  }
  const source=byId('buildSource').value==='local'?'--original-builds':'--repo "$CIVVIS_REPO"';
  const count=row.mode==='race'?1:1+(+row.seed)-Math.min(...seeds.filter(inSet).map(r=>+r.seed));
  byId('replayCount').textContent=(2*count)+' games in total. '+
    (row.mode==='race'?'One Science race on each build.':
      'The gene draw depends on the first seed and game index. Each build runs '+
      count+' map'+(count===1?'':'s')+' from the start of the batch through this seed and records the selected game’s journal.');
  byId('rerun').textContent='python3 retest.py '+row.trial+' '+row.mode+
     ' --replay-seed '+row.seed+(row.mode==='screen'?' --journal':'')+' --run '+source+' --out ../replay-'+row.seed;
 };
 function selectMaps(){
  const group=seeds.filter(inSet),options=group.filter(filter);
  freshPlan();
  const count=test=>group.filter(r=>test(+r.change_numerator)).length;
  byId('seedStats').textContent=group.length+' map pairs. '+count(n=>n>0)+' moved the estimate toward enabled seats and '+
   count(n=>n<0)+' moved it away. '+(options.length?'Showing '+options.length+'.':'No maps match this filter.');
  choice.replaceChildren();
  for(const r of options)choice.append(new Option(r.seed,r.seed));
  choice.disabled=!options.length;
  showSeed();
 }
 for(const entry of data.trials){
  for(const mode of ['screen','race']){
   const value=entry.key+'-'+mode;
   if(seeds.some(s=>key(s)===value))trial.append(new Option((mode==='screen'?'Self-play':'Science')+' · '+entry.title,value));
  }
 }
 byId('seedPanel').hidden=false;
 trial.onchange=scope.onchange=selectMaps;
 choice.onchange=byId('buildSource').onchange=showSeed;
 selectMaps();
}
function trace(){
 const trial=byId('whichTrial').value, metric=byId('whichMetric').value;
 const entries=data.additions.trajectories.filter(r=>r.trial===trial&&r.metric===metric);
 const peak=Math.max(0,...entries.flatMap(r=>[Math.abs(r.change_on),Math.abs(r.change_off)]));
 const extent=peak>0?peak*1.05:1;
 const digits=extent<1?3:2;
 byId('profileScale').textContent='−'+fmt(extent,digits)+' to +'+fmt(extent,digits);
 const body=byId('profileRows');body.replaceChildren();
 for(const point of entries){
  const row=node('tr'), plot=cell(''), shape=node('span','','track');
  for(const [tag,v] of [['i',point.change_on],['b',point.change_off]]){
   const band=node(tag), size=Math.abs(v)*50/extent;
   band.style.width=size+'%';band.style.left=(v<0?50-size:50)+'%';shape.append(band);
  }
  shape.setAttribute('aria-hidden','true');plot.append(shape);
  row.append(cell('T'+point.turn),cell(point.mixed_maps),plot,cell(plus(point.change_on,digits)),
             cell(plus(point.change_off,digits)),cell(plus(point.paired_change,digits)),cell(fmt(point.paired_se,digits)));
  body.append(row);
 }
 const stock=byId('stockRows');stock.replaceChildren();
 for(const r of data.additions.standard.filter(r=>r.trial===trial)){
  const row=node('tr'),name=cell('');
  name.append(link(r.arm==='control'?'Before':'After','experiments/'+trial+'/screen-'+r.arm+'-fit.json.gz'));
  row.append(name,cell(r.on_wins+' / '+r.on_seats),cell(r.off_wins+' / '+r.off_seats),
             cell(plus(r.marginal_pp)),cell(fmt(r.marginal_se_pp)),cell(plus(r.within_map_pp)));
  stock.append(row);
 }
}
if(data.additions.trajectories?.length&&data.additions.standard?.length){
 byId('profiles').hidden=false;
 for(const t of data.trials.filter(t=>t.screen)){
  byId('whichTrial').append(new Option(t.title,t.key));
 }
 byId('whichTrial').onchange=byId('whichMetric').onchange=trace;
 trace();
}
const removals=data.additions.removals;
if(removals){
 byId('removals').hidden=false;
 for(const [key,removal] of Object.entries(removals)){
  const v=removal.metrics.restricted_landing, tr=node('tr'), label=cell('');
  label.append(link(removal.removed.join(' + '),'experiments/removals/'+key+'.csv'));
  tr.append(label,cell(removal.changed+' / '+removal.games),cell(removal.original_wins),cell(removal.wins_after_removal),
            cell(plus(v.delta)),cell(plus(v.low95)+' to '+plus(v.high95)));
  byId('removed').append(tr);
 }
}
function card(target,header,title,text,refs=[]){
 const el=node('article'),bar=node('div','','actions');
 el.append(node('small',header),node('h3',title),node('p',text));
 if(refs.length){bar.append(...refs);el.append(bar)}
 byId(target).append(el);
}
const {frames,theater,housing,charge,timing,team,cards}=data.additions;
if(data.additions.food){
 const f=data.additions.food,r=f.selected_map;
 const el=byId('foodResult');el.hidden=false;
 el.append('On map '+r.seed+' the first logged change was in Kongo’s Mbanza Soyo on turn 77. '+
   'The first rule let the Oracle replace a Neighborhood. The control winner was '+r.control_winner+
   ', the first rule’s winner was '+r.pilot_winner+' and the narrower rule’s winner was '+r.candidate_winner+
   '. Relative to the first rule, the narrower one changed '+f.orders_changed_since_pilot+' of 54 saved turns. ',
   link('Five replayed maps','experiments/housing-followup/maps.csv'),' · ',
   link('City decisions','experiments/housing-followup/cities/summary.json'),' · ',
   link('All orders','experiments/housing-followup/orders.csv'));
 const repeat=data.additions.regression;
 if(repeat){
  const rest=repeat.rest, change=rest.pilot_to_update;
  el.append(' On the other '+rest.games+' original maps, the narrower rule changed gameplay in '+
    change.changed+' and changed the winner in '+change.winners_changed+' compared with the first rule. '+
    'These are reused maps. The tested revision '+repeat.revisions.candidate.slice(0,10)+
    ' predates the change for games continuing after victory. ',
    link('All 24 maps','experiments/housing-followup/regression.csv'));
 }
}
if(cards){
 const label=a=>a.funded_without_slots+' of '+fmt(a.held,0);
 const count=a=>a.creators.writer+a.creators.artist;
 const a=cards['control-on'],b=cards['candidate-on'];
 card('decisions','Four Culture maps','Give back a wildcard',
  'Cards stayed in use while their creator was funded and blocked on '+label(a)+' observed card turns before the change and '+
  label(b)+' after. The longest stretch fell from '+a.blocked_periods.longest+' turns to '+b.blocked_periods.longest+
  '. Seats recruited '+count(a)+' Writers and Artists before and '+count(b)+' after.',
  [pr(7117),link('Card audit','experiments/cards/diagnostic.json')]);
}
if(frames)card('decisions','Simulated turn audit','Finish ordinary orders',
 'Of '+frames.control.volleys+' opening sequences with more orders planned, '+frames.control.only+
 ' previously ended without the rest. The revision missed '+frames.candidate.only+' of '+frames.candidate.volleys+
 '. The '+frames['control-off'].volleys+' sequences with the gene disabled matched.',
 [pr(7077),link('Decision totals','experiments/frames/diagnostic.json')]);
for(const [key,name,n,info] of [['theater','Defensive Theater reservations',7075,theater],['housing','Neighborhood timing, first version',7085,housing]]){
 if(!info)continue;
 const text='The old build reproduced '+info.control_reproduced+' of '+info.target_city_observations+
 ' logged city choices. Of those, '+info.changed_target_orders+' production orders changed. All '+
 info.identical_off+' frames matched with the gene disabled.';
 card('decisions','Saved Firaxis observations',name,text,[pr(n),link('Replayed orders','experiments/'+key+'/native.csv')]);
}
if(charge){
 const check=data.additions.builders;
 const evidence=check?'The stricter self-play rule had dropped '+check.control['11'].lost_immediate_last_work+
  ' last jobs that the ordinary player ordered on the same positions. The revision restored '+check.changes['11'].recovered+
  ' on four maps. ':'';
 const issued=charge.new_immediate_improvements===1?' issued one extra Mine order':' issued '+charge.new_immediate_improvements+' extra improvement orders';
 card('decisions','Builder safety','Builder’s last charge',
 evidence+'Strict safety lost two net wins in 24 pairs and gained one on 24 fresh maps. Its civilian loss estimate fell slightly in both, with wide intervals. Strict safety stays off. Under Barbarian safety the win gap held steady. The estimated advantage in civilian losses fell from 0.28 to 0.11 per seat (change in the loss contrast +0.18, 95% interval −0.51 to +0.85). On '+charge.frames+' saved Firaxis turns the revised player'+issued+
 '. All '+charge.identical_off+' disabled frames matched. The host could still refuse a job after the Builder gives up its retreat.',
 [pr(7099),link('Replayed orders','experiments/charge/native.csv'),link('Same-board simulations','experiments/charge/diagnostic.json'),link('Follow-up plan','reproduce/charge-followup-plan.txt')]);
}
if(timing){
 const m=timing.cpu_turn_geometric_pct,i=timing.instructions_geometric_pct;
 card('costs','Enabled-seat comparison','Unit preservation',
  'All '+timing.matching_seats+' seat rows agreed on gameplay. Geometric mean CPU per turn changed by '+plus(m.delta)+
  '% (95% interval '+plus(m.low95)+'% to '+plus(m.high95)+'%).'+(i?' Retired instructions changed by '+plus(i.delta)+'%.':'')+
  ' This comparison enabled the gene on '+timing.enabled_seats+' of '+timing.matching_seats+' seats. The gene is off by default.',
  [pr(7090),link('Per-map timing','experiments/unit/speed.csv')]);
}
for(const info of team||[])card(info.target,info.header,info.title,info.text,[pr(info.pr),link('Evidence',info.file)]);
