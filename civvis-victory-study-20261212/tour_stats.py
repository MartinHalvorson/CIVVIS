def report():
    from statistics import fmean,median

    source=cohort()
    data=table("tour")
    assert len(data)==len(source)==118 and {r["tag"]for r in data}==source.keys()
    for r in data:
        x=source[r["tag"]]
        for k,s in [("cold","cold_war"),("concert","concert"),("last","maxturn"),("shows","concerts"),("total","ctourism"),("visitors_last","tourists"),("reported_last","target")]:
            assert r[k]==x[s]
        r.update(win=x["own"]=="1",cohort=x["cohort"])
    def summary(vals):
        return (len(vals), round(fmean(vals),2),round(median(vals),2)) if vals else None
    for mark in ("150","170","last"):
        visible="visible_"+mark
        bar="bar_"+mark
        reported="reported_"+mark
        visitors="visitors_"+mark
        pairs=[r for r in data if r[reported] and r[bar]]
        print("Threshold validation",mark,len(pairs),sum(r[reported]==r[bar] for r in pairs),"agree")
        for name in ("winners",)+COHORTS:
            allrows=[r for r in data if r["win"]] if name=="winners" else [r for r in data if r["cohort"]==name]
            used=[r for r in allrows if r[visible]=="5" and r[visitors] and r[bar]]
            fraction=[100*float(r[visitors])/float(r[bar])for r in used]
            print(name,mark,len(allrows),"all 5 rival counts known",len(used),
                  {k:summary([float(r[k+"_"+mark]) for r in used if r[k+"_"+mark]])for k in ("visitors","bar","shows","sum","tourism","works")},
                  "pct",summary(fraction),"max",round(max(fraction,default=0),2))
            if mark=="last":
                print(name,"all visitors",summary([float(r[visitors])for r in allrows if r[visitors]]),
                    "shows",sum(int(r["shows"]) for r in allrows),"last reported deaths",sum(int(r["died"])for r in allrows))
    rest=[r for r in data if r["cohort"]=="T11 restored"]
    for name,group in [("first concert by 155",[r for r in rest if r["concert"] and int(r["concert"])<=155]),("first concert through 151",[r for r in rest if r["concert"] and int(r["concert"])<=151])]:
        print(name,len(group),"concerts",summary([int(r["shows"])for r in group]),"total concert tourism",summary([int(r["total"])for r in group]),
        "visitors",summary([int(r["visitors_last"])for r in group if r["visitors_last"]]),"bar",summary([int(r["bar_last"])for r in group if r["bar_last"]and r["visible_last"]=="5"]))

