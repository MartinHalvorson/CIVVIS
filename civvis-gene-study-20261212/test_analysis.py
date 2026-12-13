"""Fast regression tests, including deliberately broken self-play rows."""
import gzip
import json
import math
from pathlib import Path
import tempfile
import unittest

from compare import bootstrap, compare_race, compare_screen, paired
from confirmation import test_direction as directional_check
from retest import TRIALS, HOUSING_UPDATE, HOUSING_FINAL, housing_trial, command, identity, reuse, original, replay_range, verify_replay
from timing import plan, counters
from retest import archived_file, HOUSING_REGRESSION
from study import pool, pool_cost, sensitivity, collect_contrasts, direct_comparisons
from speed import quantify
from field import interval, sample_size
from leader_gap import factors, contributions, marks, one, summarize
from precision import exact_discordant, leverage, splits, arm_intervals, seat_result
from pathways import METRICS, means, standard, timeline
from secondary import statistic
from spaceports import simulated_row, describe
from headers import counts
from seed_details import pair as seed_pair, ending
from cards import spells
from growth_check import joined,sequence
from registry_update import quick_report
from integration import check_jobs, check_main
from food_check import summarize_maps
from replay_turn import check_events


class SavedTurns(unittest.TestCase):
    def test_disabled_control_must_use_the_same_events(self):
        key=("civvis-t42-20261211T135900Z",32)
        row=dict(sha256="a"*64,orders="b"*64)
        first={key:row}
        check_events(first,[first,{key:dict(row,orders="c"*64)}])
        with self.assertRaisesRegex(ValueError,"different game events"):
            check_events(first,[first,first,{key:dict(row,sha256="d"*64)}])

    def test_reject_missing_turn_or_truncated_digest(self):
        key=("civvis-t42-20261211T135900Z",32)
        row=dict(sha256="a"*64,orders="b"*64)
        first={key:row}
        for other in ({},{key:dict(row,sha256="a")},{key:dict(row,orders="bad")}):
            with self.assertRaises(ValueError):
                check_events(first,[first,other])


class HousingRegression(unittest.TestCase):
    def test_distinguish_changed_play_from_a_transfer(self):
        row=dict(control_enabled=True,pilot_enabled=False,candidate_enabled=True,
                 control_winner="Kongo",pilot_winner="Vietnam",candidate_winner="Kongo",
                 pilot_differs_from_control=True,update_differs_from_control=False,
                 update_differs_from_pilot=True)
        other=dict(row,control_enabled=False,candidate_enabled=False,
                   candidate_winner="Rome",update_differs_from_control=True)
        stats=summarize_maps([row,other])
        self.assertEqual(stats["games"],2)
        self.assertEqual(stats["control_to_update"]["winners_changed"],1)
        self.assertEqual(stats["control_to_update"]["transfers_on"],0)
        self.assertEqual(stats["pilot_to_update"]["transfers_on"],1)
        self.assertEqual(stats["control_to_pilot"]["transfers_off"],1)


class HostedChecks(unittest.TestCase):
    def test_main_requires_the_actual_squash_checkout(self):
        included=[dict(pr=7,merge="b"*40,status="merged"),dict(pr=8,merge="",status="closed")]
        receipt=dict(self.row,source="b"*40)
        check_main([receipt],included)
        for bad in ([],[self.row],[dict(receipt,checkout="c"*40)],[dict(receipt,pr=8)]):
            with self.assertRaises(ValueError):
                check_main(bad,included)

    def test_main_cannot_reuse_a_workflow_for_another_change(self):
        included=[dict(pr=7,merge="a"*40,status="merged"),dict(pr=8,merge="b"*40,status="merged")]
        with self.assertRaisesRegex(ValueError,"repeated main"):
            check_main([dict(self.row,checkout="a"*40),dict(self.row,pr=8,source="b"*40)],included)

    def setUp(self):
        self.head=dict(status="ready",head_sha="a"*40,
                       workflows=[dict(name="cargo-test",id=42,conclusion="in_progress")])
        self.row=dict(pr=7,source="a"*40,checkout="b"*40,workflow=42,job=15,
                      log="https://civvis.ai/github/actions/runs/42/job/15",
                      tests=dict(nextest=dict(passed=11000),tools=dict(passed=170)))

    def test_only_pending_open_heads_can_lack_a_final_job(self):
        check_jobs([],{7:self.head},True)
        with self.assertRaises(ValueError):
            check_jobs([self.row],{7:self.head},True)
        for state in ("closed","merged"):
            with self.assertRaises(ValueError):
                check_jobs([],{7:dict(self.head,status=state)},True)

    def test_green_receipt_must_be_unique_and_match_the_head(self):
        self.head["workflows"][0]["conclusion"]="success"
        check_jobs([self.row],{7:self.head},True)
        for invalid in ([],[self.row]*2,[dict(self.row,source="c"*40)],[dict(self.row,workflow=41)]):
            with self.assertRaises(ValueError):
                check_jobs(invalid,{7:self.head},True)


class Partitions(unittest.TestCase):
    def test_wins_per_seat_weights_by_chairs_and_keeps_the_uniform_maps(self):
        rows=[dict(enabled=n,control_wins_on=a,candidate_wins_on=b,
                   control_wins_off=1-a,candidate_wins_off=1-b)
              for n,a,b in ((6,1,1),(1,0,1),(0,0,0),(3,1,1))]
        on=seat_result(rows,"on")
        self.assertEqual((on["seats"],on["wins_before"],on["wins_after"]),(10,2,3))
        self.assertAlmostEqual(on["delta_pp"],10)
        self.assertAlmostEqual(seat_result(rows,"off")["delta_pp"],-100/14)
        rows[2]["candidate_wins_on"]=1
        with self.assertRaises(ValueError):
            seat_result(rows,"on")

    def test_measurement_excludes_rival_chairs(self):
        sample=dict(profile=dict(screened=["x"],players=6,rival_chairs=5,all_seats=True,
                   rivals="field",build=dict(commit="a",dirty=False)),games=6,seats=6,
                   genes=[dict(tag="x",n_on=2,n_off=4)],batch=dict(seed_window=[2,7]))
        self.assertEqual(quick_report(json.dumps(sample),"x")["measured_per_map"],1)
        sample["profile"]["rival_chairs"]=0
        with self.assertRaisesRegex(ValueError,"seat counts"):
            quick_report(json.dumps(sample),"x")

    def test_repair_does_not_imply_a_positive_gap(self):
        rows=[dict(control_win_contrast=-.15,candidate_win_contrast=x) for x in (-.1,.1)*4]
        bounds=arm_intervals(rows,[1]*8,{"control":-15,"candidate":0})
        self.assertLess(bounds["after_low95"],0)
        self.assertGreater(bounds["after_high95"],0)
        self.assertAlmostEqual(bounds["before_high95"],-15)
        with self.assertRaisesRegex(ValueError,"within-build"):
            arm_intervals(rows,[1]*8,{"control":-15,"candidate":15})

    def test_recovered_weights_and_missing_group(self):
        cases=[dict(seed=i,mask=("none","diplomatic","diplomatic+religious")[i%3],
                    weight=[0,1,1,0,1.5,1.5][i],control_win_contrast=0,
                    candidate_win_contrast=[0,1,-1,0,1,0][i]) for i in range(6)]
        a,b,c,d,e=splits("x",cases[::-1])
        self.assertEqual((a["change_pp"],b["positive"],c["mixed"],c["change_pp"]),(0,1,0,None))
        self.assertEqual((d["change_pp"],e["change_pp"]),(80,-40))
        cases[0]["mask"]="diplomatic"
        with self.assertRaisesRegex(ValueError,"unbalanced"):
            list(splits("x",cases))


def screen(seed=300, switched=False, active=True, strength=0.5, gene="g"):
    h=dict(kind="header",build=dict(dirty=False,commit=("b" if switched else "a")*40,
                        binary_sha256=("d" if switched else "c")*64,genes_sha256="e"*64),
           target_mix="civvis,science,culture,religion,diplomatic,domination,score",
           player_contract="observed-player-v1",map="continents",width=74,height=46,
           city_states=9,speed="online",players=6,turns=250,difficulty="prince",
           barbarian_difficulty="deity",all_seats=True,design="independent",native_competitions=True,
           randomized=True,randomize_civs=True,rivals="",contested_field="",start_seed=seed,
           batch=dict(target_games=1,target_seats=6,seed_first=seed,seed_last=seed),
           victory_mask="cycle:none,diplomatic,diplomatic+religious",deployment_genome=not active,
           genes=[gene,"other"],screened=[gene] if active else [],prior=[strength if active else 0.0,1.0])
    mask=([],["diplomatic"],["diplomatic","religious"])[seed%3]
    gs=[dict(kind="game",seed=seed,game=0,seat=i,genome=("1" if active and i<3 else "0")+"1",
             win=(i==0),winner=0,victory="science",turn=200,cpu_secs=9 if switched else 10,secs=15,
             difficulty="prince",civ="p"+str(i),player_target="science",units_lost=1,unit_turns=4,
             unordered_unit_turns=1,techs=40,score_share=1/6,cities=6,cities_lost=0,civilians_lost=0,
             science_end=200,rank=i+1,trajectory=[]) for i in range(6)]
    if mask:
        for r in gs:
            r["victories_off"]=mask
    return [h]+gs


def race(seed=300):
    return dict(seed=seed,commit="a"*40,arm=dict(victory="science",refused=[],hash="abc"),
                shape="6p Continents 74x46 cs9 online 250",difficulty="deity",barbarians="deity",
                field=dict(name="calibrated"),seat=0,civs=["a","b","c","d","e","f"],
                victories="science,culture,domination,score",play_on=True,secs=123,
                finish=223,won=False,won_science=False,first_victory=dict(ours=False,victory="science"),
                spaceport={},eliminated=False,cities_lost=0,marks={})


class AnalysisTests(unittest.TestCase):
    def test_replay_uses_the_original_draw_index(self):
        self.assertEqual(replay_range(TRIALS["housing"],"screen",812145004),(812145000,5))
        self.assertEqual(replay_range(TRIALS["theater"],"race",812120016),(812120016,1))
        for trial in TRIALS.values():
            if trial.screen:
                start,count=trial.screen
                self.assertEqual(replay_range(trial,"screen",start+count-1),trial.screen)
                with self.assertRaises(ValueError):
                    replay_range(trial,"screen",start+count)

    def test_housing_followup_is_a_separate_prefix(self):
        initial=TRIALS["housing"]
        self.assertEqual(initial.control,HOUSING_UPDATE.control)
        self.assertNotEqual(initial.candidate,HOUSING_UPDATE.candidate)
        self.assertEqual(initial.gene,HOUSING_UPDATE.gene)
        self.assertEqual(housing_trial(812145004),HOUSING_UPDATE)
        self.assertEqual(housing_trial(812145005),HOUSING_REGRESSION)
        self.assertEqual(replay_range(housing_trial(812145023),"screen",812145023),initial.screen)
        for arm,path in (("control","housing/screen-control.jsonl.gz"),
                         ("candidate","housing-followup/regression.jsonl.gz")):
            self.assertTrue(str(archived_file(HOUSING_REGRESSION,"housing-followup","screen",arm)).endswith(path))
        self.assertEqual(housing_trial(None),HOUSING_FINAL)
        self.assertEqual(HOUSING_FINAL.control,initial.control)
        self.assertNotEqual(HOUSING_FINAL.candidate,HOUSING_UPDATE.candidate)
        self.assertEqual(replay_range(initial,"screen",812145004),HOUSING_UPDATE.screen)
        self.assertIsNone(HOUSING_UPDATE.race)
        with self.assertRaises(ValueError):
            replay_range(HOUSING_UPDATE,"screen",812145005)

    def test_replay_checks_every_earlier_seat(self):
        data=[dict(seed=s,seat=p,genome="1",secs=1,cpu_secs=1) for s in range(3) for p in range(6)]
        copy=[dict(v,secs=3,cpu_secs=4) for v in reversed(data[:12])]
        self.write(data,copy)
        self.assertEqual(verify_replay("screen",1,*self.paths),12)
        copy[-1]["genome"]="0"
        self.write(data,copy)
        with self.assertRaisesRegex(ValueError,"seed 0, seat 0"):
            verify_replay("screen",1,*self.paths)
        self.write(data,copy[:6])
        with self.assertRaisesRegex(ValueError,"wrong set"):
            verify_replay("screen",1,*self.paths)
        self.write(data,copy+[copy[0]])
        with self.assertRaisesRegex(ValueError,"duplicate"):
            verify_replay("screen",1,*self.paths)

    def test_card_runs_stop_at_a_gap_or_a_different_seat_class_or_map(self):
        turns={(1,9,2,"writer"),(1,10,2,"writer"),(1,12,2,"writer"),
               (2,11,2,"writer"),(1,11,2,"artist"),(1,11,3,"writer")}
        self.assertEqual(spells(turns),dict(periods=5,longest=2,single_turns=4,repeat_turns=1,
                                            lengths={"1":4,"2":1}))
        self.assertEqual(spells(set())["longest"],0)

    def test_interleaved_speed_plan_preserves_the_field(self):
        series=list(plan(190,4,Path("output")))
        self.assertEqual([a for a,_,_,_ in series],["control","candidate","candidate","control"]*2)
        for i,(arm,seed,dest,args) in enumerate(series):
            self.assertEqual(seed,190+i//2)
            self.assertEqual(dest.name,f"unit-{arm}-{seed}.jsonl")
            self.assertEqual(args[args.index("--p-on")+1],"0.99")
            self.assertEqual(args[args.index("--jobs")+1],"1")
        report="  154 cycles elapsed\n111 instructions retired\n  43 cycles elapsed\n"
        self.assertEqual(counters(report,190,"control"),dict(seed=190,arm="control",instructions=111))

    def test_seed_numerator_counts_switches_draws_and_opponent_changes(self):
        flags=[0,1,1,0,0,0]
        civs=list("ABCDEF")
        def seat(i):
            return ending(i,civs,flags,"science" if i is not None else None,199)
        def compare(a,b):
            return seed_pair({},"screen",seat(a),seat(b),flags,civs)
        self.assertEqual(compare(0,1)["change_numerator"],1)
        self.assertEqual(compare(2,0)["change_numerator"],-1)
        self.assertEqual(compare(0,4)["change_numerator"],0)
        self.assertEqual(compare(1,2)["changed_winner"],1)
        self.assertEqual(compare(1,2)["changed_group"],0)
        self.assertAlmostEqual(compare(None,1)["change_numerator"],2/3)
        self.assertAlmostEqual(compare(0,None)["change_numerator"],1/3)
        self.assertAlmostEqual(compare(1,2)["weight"],4/3)
        with self.assertRaises(ValueError):
            ending(7,civs,flags,"science",199)

    def test_header_is_one_vote_per_game_and_missing_is_unknown(self):
        row=dict(tag="a",revisions=1,treatments=["a","a","b"],forced=[],ledger_withheld=["c"])
        other=dict(row,tag="b",revisions=2,treatments=None,forced=["b"])
        info,total=counts([row,other],{"a","b"})
        self.assertEqual((info["games"],info["treatments"],info["multiple_revisions"]),(2,1,1))
        self.assertEqual(total["treatments"]["a"],1)
        self.assertEqual(total["forced"]["b"],1)
        self.assertEqual(counts([row,other],{"a"})[1]["forced"]["b"],0)
        with self.assertRaises(ValueError):
            counts([row,row],{"a","b"})

    def test_stage_table_stops_at_first_result(self):
        game={"first_victory":{"victory":"science","turn":180},"turn_end":238,
              "seed":36,"won":False,"finish":238,"spaceport":{"0":165},
              "our_projects":{"launch_earth_satellite":172,"launch_moon_landing":180,
                              "launch_mars_colony":195,"exoplanet_expedition":211}}
        point=simulated_row(game)
        self.assertEqual([point[k] for k in ("rival_science","port","projects","won")],[1,1,2,0])
        game["first_victory"]=None
        self.assertEqual(simulated_row(game)["projects"],4)

    def test_pause_needs_a_distinct_item_and_no_running_site(self):
        game=dict(tag="sample",civilization="sample",turns="132",rocketry="118",spaceport_turn="",
                  launches_completed="0",invasion="",cities_lost="1")
        a=dict(id=2,site="placed",head="BUILDING_CASTLE",work=110,quote=3,plots=0)
        b=dict(id=3,site="none",head="UNIT_BUILDER",quote=4,plots=2)
        c=dict(id=4,site="placed",head="DISTRICT_SPACEPORT")
        r=describe(game,[dict(turn=118,cities=[a,b]),dict(turn=119,cities=[a,c]),
                         dict(turn=121,cities=[dict(a,head=None)])])
        self.assertEqual((r["first_quote"],r["first_quote_city"]),(4,3))
        self.assertEqual((r["paused_boards"],r["empty_boards"]),(1,1))
        self.assertEqual(r["turns_after_rocketry"],14)

    def test_timing_inference_uses_log_scale(self):
        for ratio in (.7,1.001,1.9):
            self.assertAlmostEqual(statistic(100*(ratio-1),100*ratio*.023,True),
                                   math.log(ratio)/.023)
        self.assertEqual(statistic(-.25,.5,False),-.5)
        self.assertIsNone(statistic(None,None,True))
        with self.assertRaises(ValueError):
            statistic(-100,1,True)

    def test_weight_and_opponent_movement(self):
        old=(5,2)
        r=means([(1,*old,8,3),(3,*old,6,3)])
        self.assertEqual(r["change_on"],1.5)
        self.assertEqual(r["change_off"],1)
        self.assertEqual(r["paired_change"],.5)
        self.assertAlmostEqual(r["paired_se"],.75)
        self.assertIsNone(means([(1,1,2,2,1)])["paired_se"])

    def test_checkpoint_profiles_only_count_paired_mixed_maps(self):
        def actor(pos,bit,v):
            return dict(seat=pos,genome=bit,civ=str(pos),player_target="science",
                        trajectory=[dict(turn=100,**dict.fromkeys(METRICS,v))])
        a={1:[actor(0,"1",1),actor(1,"0",0)],2:[actor(0,"0",1),actor(1,"0",0)],
           3:[actor(0,"1",1),actor(1,"0",0)]}
        b=json.loads(json.dumps(list(a.values())))
        b=dict(zip(a,b))
        b[1][0]["trajectory"][0]["science"]=4
        b[1][1]["trajectory"][0]["science"]=1
        b[3][0]["trajectory"]=[]
        summary={r["metric"]:r for r in timeline(a,b,0)}
        self.assertEqual(summary["science"]["paired_change"],2)
        self.assertEqual(summary["science"]["mixed_maps"],1)
        self.assertEqual(summary["science"]["missing_mixed_maps"],1)
        b[1][0]["genome"]="0"
        with self.assertRaisesRegex(ValueError,"assignment drift"):
            timeline(a,b,0)

    def test_analyzer_check_rejects_a_different_report(self):
        g=dict(tag="probe",n_on=1,n_off=1,win_on=1.,win_off=0.,win_delta_pp=100,
               win_se_pp=None,adjusted_pp=None,adjusted_se_pp=None)
        fit=dict(kind="gene_screen_analysis",seats=2,games=1,genes=[g],
                 batch=dict(partial=False,seed_window_played=[3,3]))
        seats={3:[dict(genome="1",win=1),dict(genome="0",win=0)]}
        self.assertEqual(standard(fit,seats,0,"probe")["marginal_pp"],100)
        g["win_delta_pp"]=10
        with self.assertRaisesRegex(ValueError,"marginal"):
            standard(fit,seats,0,"probe")

    def test_one_map_precision(self):
        a=leverage([0,0,100],[1,1,1])
        self.assertAlmostEqual(a["leave_one_out_min"],0.)
        self.assertAlmostEqual(a["leave_one_out_max"],50.)
        self.assertIsNone(a["half_width_384"])
        self.assertIsNone(exact_discordant(0,0))
        self.assertEqual(exact_discordant(1,1),1)
        self.assertAlmostEqual(exact_discordant(5,0),.0625)
        r=leverage([1,2,3,4,-1,0],[1,2,3,4,1,0])
        self.assertAlmostEqual(r["delta"],9/11)
        self.assertAlmostEqual(r["half_width_96"],r["half_width_384"]*2)
        self.assertEqual(r["informative"],5)

    def test_cached_binaries_are_revision_and_tool_specific(self):
        import hashlib
        rev=TRIALS["housing"].control
        tool="gene_screen"
        self.assertIsNone(reuse(self.root,rev,tool))
        folder=self.root/rev/tool
        exe=folder/"target"/"ci"/tool
        exe.parent.mkdir(parents=True)
        exe.write_bytes(b"test-only")
        exe.chmod(0o700)
        digest=hashlib.sha256(exe.read_bytes()).hexdigest()
        meta=folder/"identity.json"
        meta.write_text(json.dumps(identity(rev,tool,digest)))
        self.assertEqual(reuse(self.root,rev,tool),(exe,digest))
        with self.assertRaisesRegex(ValueError,"verified study executable"):
            original(rev,tool,self.root)
        self.assertIsNone(reuse(self.root,rev,"science_race"))
        self.assertIsNone(reuse(self.root,TRIALS["housing"].candidate,tool))
        exe.write_bytes(b"changed")
        with self.assertRaises(ValueError):
            reuse(self.root,rev,tool)
        exe.write_bytes(b"test-only")
        meta.write_text(json.dumps(identity(rev,"science_race",digest)))
        with self.assertRaises(ValueError):
            reuse(self.root,rev,tool)

    def test_same_science_leader_and_first_available_board(self):
        game={"tag":"x","lane":"science","diplo":"0"}
        a=dict(kind="state",cities=[{},{}],science=60,turn=76,public_stats=dict(population=10),
               rivals=[dict(science=75,public_stats=dict(population=56,city_count=10)),
                       dict(science=120,public_stats=dict(population=20,city_count=4))])
        logs=[dict(a,turn=49),a,dict(a,turn=77,science=61),dict(a,turn=103)]
        found=marks(gzip.compress(("\n".join(map(json.dumps,logs))).encode()))
        self.assertEqual(list(found),[75])
        r=one(game,75,found[75])
        self.assertEqual((r["science"],r["leader_cities"],r["leader_population"]),(60,4,20))
        t=summarize([r])
        self.assertEqual(len(t),4)
        self.assertTrue(all(g["effect_cities"]==60 and g["effect_population_per_city"]==0 and
                            g["effect_science_per_person"]==0 for g in t))
        # Top rival lacks a readable city count. Do not substitute the larger empire.
        a["rivals"][1]["public_stats"]["city_count"]=-1
        self.assertIsNone(one(game,75,a))

    def test_gap_split_is_symmetric_and_adds_up(self):
        ours=factors(4,24,70)
        theirs=factors(9,45,145)
        parts=contributions(ours,theirs)
        self.assertAlmostEqual(sum(parts),75)
        self.assertLess(parts[1],0)
        for u,v in zip(parts,contributions(theirs,ours)):
            self.assertAlmostEqual(u,-v)
        with self.assertRaises(ValueError):
            factors(1,0,0)

    def setUp(self):
        t=tempfile.TemporaryDirectory()
        self.addCleanup(t.cleanup)
        self.root=Path(t.name)
        self.paths=[self.root/"old.jsonl.gz",self.root/"new.jsonl.gz"]
        self.seeds=range(300,301)

    def dump(self, rows, path):
        with gzip.open(path,"wt") as f:
            for r in rows:
                print(json.dumps(r),file=f)

    def write(self, old, new):
        self.dump(old,self.paths[0])
        self.dump(new,self.paths[1])

    def test_paired_within_chair_contrast(self):
        new=screen(switched=True)
        for s in new[1:]:
            s.update(winner=4,win=s["seat"]==4)
        self.write(screen(),new)
        x,rows=compare_screen(self.paths,self.seeds,"g")
        self.assertTrue(rows[0]["changed"])
        self.assertAlmostEqual(x["metrics"]["win_pp"]["control"],100/3)
        self.assertAlmostEqual(x["metrics"]["win_pp"]["delta"],-200/3)
        self.assertAlmostEqual(x["metrics"]["relative_cpu_turn_pct"]["delta"],-10)
        self.assertIsNone(x["metrics"]["science100"])

    def test_reject_bad_screen(self):
        def corrupt(x):
            x[0]["build"]["dirty"]=True
        for edit in [lambda x:x.pop(),lambda x:x.append(x[1]),corrupt,
                     lambda x:x[1].update(seed=202),lambda x:x[1].update(win=False),
                     lambda x:x[1].update(genome="01"),lambda x:x[1].update(genome="10"),
                     lambda x:x[0].update(width=75),lambda x:x[1].update(civ="other"),
                     lambda x:x[3].update(victories_off=["culture"]),
                     lambda x:x[1].update(player_target="culture"),lambda x:x[1].update(cpu_secs=0)]:
            new=screen(switched=True)
            edit(new)
            self.write(screen(),new)
            with self.assertRaises(ValueError):
                compare_screen(self.paths,self.seeds,"g")

    def test_culture_only_requires_actual_culture_seats(self):
        old,new=screen(),screen(switched=True)
        for batch in (old,new):
            batch[0]["target_mix"]="culture"
            for seat in batch[1:]:
                seat["player_target"]="culture"
        self.write(old,new)
        result,_=paired("screen",self.paths,self.seeds,"g",True)
        self.assertEqual(result["field"]["target_mix"],"culture")
        with self.assertRaises(ValueError):
            paired("screen",self.paths,self.seeds,"g")
        old[2]["player_target"]=new[2]["player_target"]="science"
        self.write(old,new)
        with self.assertRaisesRegex(ValueError,"unexpected strategy"):
            paired("screen",self.paths,self.seeds,"g",True)

    def test_negative_control(self):
        old,new=screen(active=False),screen(active=False,switched=True)
        self.write(old,new)
        _,rows=compare_screen(self.paths,self.seeds)
        self.assertFalse(rows[0]["changed"])
        new[1]["score_share"]=0.1
        self.write(old,new)
        with self.assertRaisesRegex(ValueError,"negative control diverged"):
            compare_screen(self.paths,self.seeds)

    def test_race_censoring_and_wins_are_distinct(self):
        old,new=race(),race()
        old.update(finish=None,eliminated=True)
        self.write([old],[new])
        r,_=compare_race(self.paths,self.seeds)
        self.assertEqual(r["metrics"]["restricted_landing"]["delta"],223-251)
        self.assertEqual(r["metrics"]["win"]["delta"],0)
        for edit in [dict(won=True),dict(play_on=False),dict(civs=["other"]),
                     dict(arm=dict(victory="science",refused=["a"],hash="dead"))]:
            self.write([old],[dict(new,**edit)])
            with self.assertRaises(ValueError):
                compare_race(self.paths,self.seeds)

    def test_timing_counts_games(self):
        for seed in (300,301):
            for arm in ("control","candidate"):
                rows=screen(seed=seed,switched=arm=="candidate",strength=0.99,gene="unit-preservation")
                self.dump(rows,self.root/f"unit-{arm}-{seed}.jsonl.gz")
                measured=dict(seed=seed,arm=arm,instructions=95 if arm=="candidate" else 100)
                (self.root/f"unit-{arm}-{seed}.counters.json").write_text(json.dumps(measured))
        _,result=quantify(self.root,300,2)
        self.assertEqual(result["matching_seats"],12)
        self.assertEqual(result["pairs"],2)
        self.assertAlmostEqual(result["median_pct"],-10)
        self.assertEqual(result["instructions_decreased"],2)
        self.assertAlmostEqual(result["instructions_geometric_pct"]["delta"],-5)
        self.assertNotIn("cycles_geometric_pct",result)
        _,solo=quantify(self.root,300,1)
        self.assertEqual(list(solo["by_order_pct"]),["control_first"])
        json.dumps(solo,allow_nan=False)
        rows[1]["science_end"]+=1
        self.dump(rows,self.root/"unit-candidate-301.jsonl.gz")
        with self.assertRaisesRegex(ValueError,"non-timing"):
            quantify(self.root,300,2)

    def test_retest_and_signed_replication(self):
        self.assertEqual(sample_size(.165,.215),966)
        self.assertAlmostEqual(interval(0,46)[0],0.)
        self.assertLess(interval(0,46)[1],8.)
        self.assertAlmostEqual(interval(4,4)[1],100.)
        trial=TRIALS["theater"]
        def launch(mode):
            return command(trial,mode,*trial.batch(mode),1,"tool","rows")
        self.assertIn("--deployment-genome",launch("off"))
        self.assertNotIn("--genes",launch("off"))
        self.assertIn(trial.gene,launch("screen"))
        self.assertIn("--strict-arm",launch("race"))
        self.assertEqual(trial.batch("race-off")[0],trial.batch("race")[0])
        def forced(mode):
            cmd=launch(mode)
            return Path(cmd[cmd.index("--with")+1]).read_text().splitlines()
        original,off=forced("race"),forced("race-off")
        self.assertEqual(set(original)-set(off),{trial.gene})
        self.assertEqual(len(original)-len(off),1)
        self.assertEqual(directional_check(4,1,"negative",53)["bonferroni_p"],1)
        self.assertLess(directional_check(-4,1,"negative",53)["bonferroni_p"],0.05)
        self.assertEqual(directional_check(0,1,"positive",53)["directional_p"],0.5)
        self.write([race()],[race()])
        self.assertEqual(paired("race-off",self.paths,self.seeds)[0]["changed"],0)
        self.write([race()],[dict(race(),finish=221)])
        with self.assertRaisesRegex(ValueError,"negative control"):
            paired("race-off",self.paths,self.seeds)

    def test_comparisons_use_reported_errors_and_require_complete_arms(self):
        contrasts = [dict(a="v1", b="v2", win_delta_pp=5,win_se_pp=1.25)]
        family = dict(base="v1",versions=["v1","v2"],contrasts=contrasts,
                      cells=[dict(label="off",seats=50,win=0.2),
                             dict(label="v1",seats=100,win=0.1),dict(label="v2",seats=50,win=0.15)])
        split = dict(lane="religious",tag="v1",open_seats=120,closed_seats=80,
                     open_win_delta_pp=1,open_win_se_pp=2,closed_win_delta_pp=-1,
                     closed_win_se_pp=1.5,open_minus_closed_pp=2,open_minus_closed_se_pp=2.5)
        sample = dict(seats=200,families=[family],victory_masks=dict(lane_genes=[
            split,dict(split,tag="other",closed_seats=0,open_seats=200)]))
        x,y = {},{}
        for _ in range(2):
            collect_contrasts(sample,x,y)
        versions,splits = direct_comparisons(x,y)
        self.assertEqual(len(versions),1)
        self.assertEqual(versions[0]["win_pp"],5)
        self.assertAlmostEqual(versions[0]["win_se_pp"],1.25/math.sqrt(2))
        self.assertEqual(versions[0]["seats_reference"],200)
        self.assertEqual(len(splits),1)
        self.assertAlmostEqual(splits[0]["gap_se_pp"],2.5/math.sqrt(2))
        contrasts[0]["win_delta_pp"]=-5
        with self.assertRaisesRegex(ValueError,"Inconsistent contrast"):
            collect_contrasts(sample,{},{})
        family["cells"][0]["seats"]=1
        with self.assertRaisesRegex(ValueError,"Invalid family"):
            collect_contrasts(sample,{},{})

    def test_pool_and_uncertainty(self):
        p=pool([(1,1),(3,2),(None,1),(12,None)])
        self.assertAlmostEqual(p[0],1.4)
        self.assertAlmostEqual(p[1],math.sqrt(0.8))
        self.assertEqual(p[3:],(2,2))
        s=sensitivity([(1,1),(1,1)])
        self.assertEqual(s["i2_pct"],0)
        self.assertEqual(s["leave_one_out_low"],1.0)
        self.assertIsNone(bootstrap([0],[0],[0]))
        cost=pool_cost([(100,20),(-50,5)])
        self.assertAlmostEqual(cost[0],0)
        self.assertAlmostEqual(cost[1],10/math.sqrt(2))
        with self.assertRaises(ValueError):
            pool_cost([(-100,2)])
        with self.assertRaises(ValueError):
            bootstrap([0],[0],[-1])


class DistrictHistory(unittest.TestCase):
    def test_only_post_completion_before_end_counts(self):
        self.assertEqual(sequence(4,5,6),"increase after completion")
        for events in [(4,4,6),(5,4,6),(4,5,5),(None,4,6),(4,None,6)]:
            self.assertNotEqual(sequence(*events),"increase after completion")

    def test_no_forward_search_or_city_duplicates(self):
        row=dict(turn="2",city_id="3",city="X",candidate_claim="False",control_reproduced="True",
                 tag="A",candidate_order="library",food_surplus="0")
        building=dict(item="DISTRICT_NEIGHBORHOOD",cid=3,name="X",t=4,built=6,grew=8)
        games=[dict(tag="A",turns=12,lane="science",panels=[building])]
        self.assertEqual(joined(games,[row])[0]["outcome"],"unmatched")
        building["t"]=3
        self.assertEqual(joined(games,[row])[0]["turns_to_increase"],6)
        with self.assertRaises(ValueError):
            joined(games,[row,row])


if __name__=="__main__":
    unittest.main()
