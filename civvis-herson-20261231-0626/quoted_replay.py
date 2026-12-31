"""Run recorded quotes through the Lua order path. Exercise pending/acceptance separately."""
import csv, json, math, re, sys, subprocess
from pathlib import Path
workspace=Path(sys.argv[1])/'tools/civ6_control/mod'
fixture=(workspace/'deal_session_test.lua').read_text()
idx=fixture.index('    -- China t158')
end=fixture.index('    CivvisControlConfig.StrategicCashCeilingBid = true;',idx)
def terms(r):
    spec=[]
    for group,who in [('theirs',3),('ours',7)]:
        for item in r[group].split(','):
            if not item:continue
            k,q,d=re.fullmatch(r'(GOLD|RESOURCES:41)=(\d+)x(\d+)',item).groups()
            kind='GOLD'if k=='GOLD'else'RESOURCES'
            spec.append('{kind=DealItemTypes.%s,from=%d,amount=%s,duration=%s,valueType=41}'%(kind,who,q,d))
    return '{'+','.join(spec)+'}'
def replay(group,arm):
    folder=Path('quote-'+group+'-'+arm);folder.mkdir(exist_ok=True)
    (folder/'CivvisControlAutoClose.lua').write_bytes((workspace/'CivvisControlAutoClose.lua').read_bytes())
    source=Path('old-agent.lua')if arm=='before'else workspace/'CivvisControlAgent.lua'
    (folder/'CivvisControlAgent.lua').write_bytes(source.read_bytes())
    cases=[];hits=0
    for r in csv.DictReader(open('actual-'+group+'.csv')):
        if r['reply']!='2':continue
        assert r['theirs'].startswith('RESOURCES:41')
        payment=int(r['payment'])
        expected=(0<payment<=int(r['ceiling']) and r['budget']=='True' and int(r['theirs'].split('=')[1].split('x')[0])>=int(r['amount']))
        hits+=expected
        cases.append('{ask=%s, cap=%s, terms=%s, label="%s turn %s", price=%d, expect=%s}'%(
            r['amount'],r['ceiling'],terms(r),r['tag'],r['t'],payment,str(expected and arm!='before').lower()))
    setup="""
    resourceRows.RESOURCE_COAL = { ResourceType="RESOURCE_COAL", Index=41, ResourceClassType="RESOURCECLASS_STRATEGIC" }
    GameInfo.Resource_Consumption.RESOURCE_COAL = { Accumulate=true }
    CivvisControlConfig.VictoryLane="science"
    for _,x in ipairs({
    """+',\n'.join(cases)+"""
    }) do
        resetResource()
        local state,player=fixture({incoming=x.terms,possibleResources={{ForType=41,MaxAmount=x.ask,IsValid=true}}})
        check(x.label.." asks",applyOrder(player,7,{kind="buy",subject="3",verb="RESOURCE_COAL="..x.ask,x=x.cap},TURN),true)
        open()
        answer(DealProposalAction.REJECTED)
        check(x.label.." no proposal or payment",#state.sends,1)
        check(x.label.." pending",trade.pending[3]~=nil,x.expect)
        check(x.label.." no receipt",lastEvent("deal_closed"),nil)
        if x.expect then
            check(x.label.." quoted price",eventField(lastEvent("deal_quote_wait"),"pay"),tostring(x.price))
            answer(DealProposalAction.ADJUSTED)
            check(x.label.." injected quote accepted",state.sends[2] and state.sends[2][1],"accepted")
            answer(DealProposalAction.ADJUSTED)
            check(x.label.." exactly once",#state.sends,2)
        end
    end
    resourceRows.RESOURCE_COAL,GameInfo.Resource_Consumption.RESOURCE_COAL=nil,nil
    CivvisControlConfig.VictoryLane=nil
"""
    script=folder/'deal_session_test.lua'
    script.write_text(fixture[:idx]+setup+fixture[end:])
    with (folder/'lua.log').open('w') as stream:
        result=subprocess.run(['lua5.1',str(script)],stdout=stream,stderr=subprocess.STDOUT)
    log=(folder/'lua.log').read_text()
    if result.returncode:
        print([s for s in log.splitlines() if 'FAIL'in s][:4],log[-260:])
        result.check_returncode()
    assert 'all deal session checks passed'in log
    print(group,arm,len(cases),'real replies',hits if arm!='before'else 0,'held, then accepted only in the injected follow-up test')
for label in sys.argv[2:]:
    for arm in ['before','after']:replay(label,arm)
