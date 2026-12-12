#!/usr/bin/env python3
"""Replay a pinned CIVVIS tournament from a Git checkout, or print its exact launch plan."""
from dataclasses import dataclass, replace
from pathlib import Path
import argparse
import hashlib
import json
import os
import platform
import shlex
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parent
MASK = "cycle:none,diplomatic,diplomatic+religious"
ORIGINAL = "342f7659d859f774d910b0930709efd7103586d5"
LOCAL_BUILDS = Path.home()/"Library"/"Caches"/"CIVVIS"/"gene-study-20261212"


@dataclass(frozen=True)
class Trial:
    pr: int
    control: str
    candidate: str
    gene: str
    screen: tuple[int,int] | None
    race: tuple[int,int] | None = None
    culture_only: bool = False

    def batch(self, mode):
        if mode == "off":
            return (812150000, 3) if self.screen else None
        if mode == "race-off":
            return (self.race[0],3) if self.race and self.screen else None
        return getattr(self, mode)


CHARGE = (7099, "d093009aee2e6c9ac30afc680874977ff480306e", "df4615e3f41675551a386a0deefe98c9d5e673d1")
TRIALS = {
    "theater": Trial(7075, ORIGINAL, "5614bce955222d41ac34e3266af775b1ae7e85ac",
                     "culture-defense-theater-2", (812125000,48), (812120000,64)),
    "housing": Trial(7085, "72717aa1f86b3266857e126382360d52455b2776",
                     "351a9b2f13fb5ca39224183be608828b5ab94690",
                     "neighborhood-houses-the-capped-city", (812145000,24), (812140000,32)),
    "frames": Trial(7077, "fad22aba6bc3f0e7eb338b79553d1a1b88ba1476",
                    "f6900171a18d21468196edc410a177bcafa44930",
                    "refusals-alone-reopen-the-turn", (812130000,96)),
    "charge": Trial(*CHARGE, "civilian-out-of-reach", (812180000,24)),
    "charge-risk": Trial(*CHARGE, "builder-barbarian-safety", (812185000,24)),
    "cards": Trial(7117, "d1c22dd1de902e53163d11595df93d02484d1bc2",
                   "0850ac7d81e76e2ab18ca2a4ee426172b1d46bad",
                   "culture-deck-seats-the-great-person-cards", (812190000,24), culture_only=True),
}
TRIALS["theater-holdout"] = replace(TRIALS["theater"],screen=None,race=(812121000,96))
TRIALS["charge-holdout"] = replace(TRIALS["charge"],screen=(812181000,24))
# The two additional Builder screens reuse the exact same deployment control.
SHARED_CONTROL = {"charge-risk", "charge-holdout"}
# A diagnostic chosen after the first screen. Never pool this with the original 24.
HOUSING_UPDATE = replace(TRIALS["housing"],
                         candidate="5644d89ac3a7dcb985f90f833c383909d52a5335",
                         screen=(812145000,5),race=None)
HOUSING_FINAL = replace(HOUSING_UPDATE,candidate="c2bb027a450abeca585483460c339173b8da66bb")
HOUSING_REGRESSION = replace(HOUSING_UPDATE,screen=TRIALS["housing"].screen)


def housing_trial(replay):
    """A replay uses the measured build. New games include the play-on fix."""
    if replay is None:
        return HOUSING_FINAL
    start,count=HOUSING_UPDATE.screen
    return HOUSING_REGRESSION if replay>=start+count else HOUSING_UPDATE


def archived_file(trial,folder,mode,arm):
    if trial==HOUSING_REGRESSION and mode=="screen":
        # The original control is reused in full, with only the new implementation replayed.
        path="housing/screen-control" if arm=="control" else "housing-followup/regression"
        return ROOT/"experiments"/(path+".jsonl.gz")
    return ROOT/"experiments"/folder/f"{mode}-{arm}.jsonl.gz"


UNIT = Trial(7090, "4f84e4c9d00e4fa254eee2ab8085f4fe637d540b",
             "91d42192a8045a5b96a6f0bbb14275e90ac514e6", "unit-preservation", (812160000,12))


def program(mode):
    return "science_race" if mode in ("race","race-off") else "gene_screen"


def replay_range(trial,mode,selected):
    """At these revisions draw_genome depends on the start AND the game index."""
    if mode not in ("screen","race") or not trial.batch(mode):
        raise ValueError("Replay requires a recorded screen or Science race")
    start,count=trial.batch(mode)
    if not start<=selected<start+count:
        raise ValueError("Replay seed is outside the original batch")
    return (start,selected-start+1) if mode=="screen" else (selected,1)


def verify_replay(mode,selected,recorded,replayed):
    """Reject a new draw or changed gameplay even if the winning seat matches."""
    from compare import except_fields,lines,require
    clock={"secs","cpu_secs"} if mode=="screen" else {"secs"}
    def index(file):
        results={}
        for row in lines(file):
            if row.get("kind")=="header":
                continue
            key=row["seed"],row["seat"] if mode=="screen" else 0
            require(key not in results,"duplicate archived seat")
            results[key]=except_fields(row,clock)
        return results
    before,now=index(recorded),index(replayed)
    keys={k for k in before if (k[0]<=selected if mode=="screen" else k[0]==selected)}
    require(sum(k[0]==selected for k in keys)==(6 if mode=="screen" else 1),
            "selected game missing from archive")
    require(now.keys()==keys,"wrong set of replayed seats")
    for k in sorted(keys):
        require(before[k]==now[k],f"gameplay changed on seed {k[0]}, seat {k[1]}")
    return len(keys)


def command(trial, mode, seed, games, jobs, binary, destination):
    """Specify one variable treatment, keeping all other genes on deployment settings."""
    if mode in ("race","race-off"):
        name = "science-live.txt" if mode=="race" else "science-minus-"+trial.gene+".txt"
        field = ["--strict-arm","--with",str(ROOT/"reproduce"/name)]
    else:
        field = ["--deployment-genome"] if mode == "off" else [
            "--genes",trial.gene,"--p-on","0.5","--p-default-on","0.5"]
        field += ["--victory-mask",MASK]
        if trial.culture_only:
            field += ["--target-mix","culture"]
    return [str(binary),*field,"--start-seed",str(seed),"--games",str(games),
            "--jobs",str(jobs),"--out",str(destination)]


def git(repo, *args):
    return subprocess.check_output(["git","-C",str(repo),*args],text=True).strip()


def build(repo, rev, out, tool, jobs):
    """Build from a detached copy. Keep Cargo outputs outside both source trees."""
    if git(repo, "rev-parse", "--verify", rev+"^{commit}") != rev:
        raise ValueError(f"Missing exact trial revision {rev}")
    source = out / "source"
    git(repo,"worktree","add","--detach",str(source),rev)
    try:
        if git(source,"status","--porcelain"):
            raise ValueError("Unexpected local changes")
        p = subprocess.run(["cargo","build","--locked","--profile","ci","--features","developer-tools",
                            "--bin",tool,"-j",str(jobs),"--target-dir",str(out/"target")],
                           cwd=source,check=True)
        if p.returncode or git(source,"status","--porcelain") or git(source,"rev-parse","HEAD")!=rev:
            raise ValueError("Checkout changed during the build")
        exe = out / "target" / "ci" / tool
        return exe, hashlib.sha256(exe.read_bytes()).hexdigest()
    finally:
        # Never force removal of a dirty checkout.
        git(repo,"worktree","remove",str(source))


def identity(rev,tool,digest):
    return dict(commit=rev,program=tool,sha256=digest,profile="ci",features=["developer-tools"],
                platform=platform.system(),architecture=platform.machine())


def reuse(folder,rev,tool):
    """Use only a local executable for the exact requested revision, tool and architecture."""
    where=folder/rev/tool
    metadata=where/"identity.json"
    if not metadata.exists():
        return None
    exe=where/"target"/"ci"/tool
    if not exe.resolve().is_relative_to(folder.resolve()) or not exe.is_file() or not os.access(exe,os.X_OK):
        raise ValueError("Missing or invalid cached executable")
    digest=hashlib.sha256(exe.read_bytes()).hexdigest()
    if json.loads(metadata.read_text())!=identity(rev,tool,digest):
        raise ValueError("Cached program or build information changed. Use a fresh directory.")
    return exe,digest


def original(rev,tool,folder=LOCAL_BUILDS):
    """A separate cache of locally measured executables, never included in the archive."""
    pair=reuse(folder,rev,tool)
    recorded=json.loads((ROOT/"data"/"builds.json").read_text())
    if not pair or pair[1]!=recorded[rev][tool]:
        raise ValueError(f"No verified study executable for {rev}/{tool}. Omit --original-builds to build from source.")
    return pair


def cache_flags(parser):
    group=parser.add_mutually_exclusive_group()
    group.add_argument("--build-cache",type=Path,help="trusted local directory for new or reused builds")
    group.add_argument("--original-builds",action="store_true",
                       help="use only the original study Mac's cached executables after checking their hashes")


def prerequisites(p,args,trial,tool):
    """Check both revisions before a build, or require exact local binary matches."""
    known={}
    cache=args.build_cache.resolve() if args.build_cache else None
    for rev in (trial.control,trial.candidate):
        if args.original_builds:
            try:
                known[rev]=original(rev,tool)
            except ValueError as exc:
                p.error(str(exc))
            continue
        if cache:
            pair=reuse(cache,rev,tool)
            if pair:
                known[rev]=pair
                continue
            if (cache/rev/tool).exists():
                p.error(f"Incomplete build directory for {rev}. Use a fresh cache.")
        if subprocess.run(["git","-C",str(args.repo),"cat-file","-e",rev+"^{commit}"]).returncode:
            p.error(f"Missing {rev}. Fetch the source history first with git fetch origin refs/pull/{trial.pr}/head")
    return known


def executable(args,known,rev,tool,out,name):
    if rev in known:
        exe,digest=known[rev]
    else:
        if args.original_builds:
            raise ValueError("Missing original executable")
        if args.build_cache:
            stage=args.build_cache.resolve()/rev/tool
            stage.mkdir(parents=True,exist_ok=False)
        else:
            stage=Path(tempfile.mkdtemp(dir=out,prefix=name+"-"))
        exe,digest=build(args.repo.resolve(),rev,stage,tool,args.build_jobs)
        if args.build_cache:
            (stage/"identity.json").write_text(json.dumps(identity(rev,tool,digest),indent=2)+"\n")
    if hashlib.sha256(exe.read_bytes()).hexdigest()!=digest:
        raise ValueError("Executable changed between build and run")
    return exe,digest


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("trial",choices=TRIALS)
    p.add_argument("mode",choices=["screen","off","race","race-off"])
    p.add_argument("--jobs",type=int,default=1,help="game workers per arm")
    p.add_argument("--build-jobs",type=int,default=2)
    p.add_argument("--seed",type=int,help="override both starting seeds for a fresh comparison")
    p.add_argument("--games",type=int,help="override the number of boards per arm")
    p.add_argument("--replay-seed",type=int,
                   help="check an archived game, retaining earlier draws for a screen")
    p.add_argument("--journal",action="store_true",
                   help="record the selected screen game's decisions with --replay-seed")
    p.add_argument("--housing-update",action="store_true",
                   help="use the housing follow-up (archived version for replay, final version for new games)")
    p.add_argument("--repo",type=Path,default=Path.cwd(),help="local CIVVIS checkout with both revisions")
    p.add_argument("--out",type=Path,help="new output directory, required for --run")
    cache_flags(p)
    p.add_argument("--run",action="store_true",help="build, run, check and summarize the two batches")
    args = p.parse_args()
    trial = TRIALS[args.trial]
    archive_folder = args.trial
    if args.housing_update:
        if args.trial!="housing":
            p.error("--housing-update is only available for housing")
        trial = housing_trial(args.replay_seed)
        archive_folder = "housing-followup"
        if args.replay_seed is None and args.original_builds:
            p.error("Use --repo for the final housing rule. Only the selected follow-up has cached binaries.")
        if args.mode in ("race","race-off"):
            if args.seed is None or args.games is None:
                p.error("There is no archived Science trial for the update. Set --seed and --games for a new run.")
            trial = replace(trial,race=(args.seed,args.games))
    if trial.batch(args.mode) is None:
        p.error("There is no "+args.mode+" comparison in the "+args.trial+" plan")
    start,n = trial.batch(args.mode)
    seed = start if args.seed is None else args.seed
    games = n if args.games is None else args.games
    if args.replay_seed is not None:
        if args.seed is not None or args.games is not None:
            p.error("--replay-seed selects its own range. Omit --seed and --games.")
        try:
            seed,games=replay_range(trial,args.mode,args.replay_seed)
        except ValueError as exc:
            p.error(str(exc))
        print(f"Replaying through seed {args.replay_seed}. {games} games per build, {2*games} total.")
    elif args.mode=="screen" and start<seed<start+n:
        print("A new batch start redraws the genomes. Use --replay-seed to recover an archived draw.")
    if args.journal and (args.mode!="screen" or args.replay_seed is None):
        p.error("--journal requires a screen with --replay-seed")
    if seed<0 or min(games,args.jobs,args.build_jobs)<1:
        p.error("Use nonnegative seeds and positive game and worker counts")
    if args.run and not args.out:
        p.error("--out is required to run a trial")
    out = args.out.resolve() if args.out else Path("output")
    tool = program(args.mode)
    if args.mode=="race-off":
        base = (ROOT/"reproduce"/"science-live.txt").read_text().splitlines()
        path = ROOT/"reproduce"/("science-minus-"+trial.gene+".txt")
        reduced = path.read_text().splitlines()
        if reduced!=[t for t in base if t!=trial.gene] or len(reduced)+1!=len(base):
            raise ValueError("Science negative control does not omit exactly the tested tag")
    data={}
    if args.run:
        known=prerequisites(p,args,trial,tool)
        out.mkdir(parents=True,exist_ok=False)
    for name in ("control","candidate"):
        rev = getattr(trial,name)
        dest = out / (name+".jsonl")
        cmd = command(trial,args.mode,seed,games,args.jobs,tool,dest)
        if args.journal:
            cmd.extend(["--journal",str(args.replay_seed)])
        print(f"CIVVIS_COMMIT={rev}",shlex.join(cmd),flush=True)
        if not args.run:
            continue
        exe,digest=executable(args,known,rev,tool,out,name)
        cmd[0] = str(exe)
        data[name] = dict(**identity(rev,tool,digest),arguments=cmd[1:])
        (out/"launch.json").write_text(json.dumps(data,indent=2)+"\n")
        with (out/(name+".log")).open("w") as log:
            subprocess.run(cmd,cwd=out,env={**os.environ,"CIVVIS_COMMIT":rev},
                           stdout=log,stderr=subprocess.STDOUT,check=True)
        with dest.open() as stream:
            first = json.loads(next(stream))
        if args.replay_seed is not None:
            archive=archived_file(trial,archive_folder,args.mode,name)
            checked=verify_replay(args.mode,args.replay_seed,archive,dest)
            print(f"{name} matched {checked} archived records through seed {args.replay_seed}.")
        if tool=="science_race":
            if first["commit"]!=rev:
                raise ValueError("Race did not record the specified build")
        else:
            header = first["build"]
            if header["commit"]!=rev or header["binary_sha256"]!=digest or header["dirty"]:
                raise ValueError("Screen did not record the specified build")
            if args.mode=="screen":
                subprocess.run([str(exe),"--analyze",str(dest),"--json",str(out/(name+"-fit.json"))],
                               cwd=out,check=True,stdout=subprocess.DEVNULL)
    if args.run:
        import sys
        subprocess.run([sys.executable,str(ROOT/"compare.py"),args.mode,str(out/"control.jsonl"),
            str(out/"candidate.jsonl"),"--seed",str(seed),"--games",str(games),"--out",str(out/"result"),
            *(["--culture-only"] if trial.culture_only else []),
            *(["--gene",trial.gene] if args.mode=="screen" else [])],check=True)
        if args.mode=="race-off" and json.loads((out/"result.json").read_text())["changed"]:
            raise ValueError("Withholding the target gene still changed an outcome")


if __name__=="__main__":
    main()
