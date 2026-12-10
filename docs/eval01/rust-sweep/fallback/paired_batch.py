"""Regrade available eligible frozen pairs. Preserve primary and fallback evidence separately."""
import argparse
import csv
import fcntl
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from native_git import RUN, SCRATCH, check, primary, sha


def candidate(d):
    """Cheap filter; native_git repeats all input, dependency and patch checks."""
    try:
        ctrl = json.loads((d/'controls.json').read_bytes())
        if (ctrl['classification'], ctrl['scope'], ctrl['stage']) != ('ungradable','grading_controls_only','base'):
            return False
        if not re.fullmatch(r'attempt-[a-zA-Z0-9_-]+', ctrl['evidence']):
            return False
        for arm in ('B','C'):
            if json.loads((d/arm/'result.json').read_bytes())['status'] not in ('completed','model_failure') or not (d/(arm+'.patch')).is_file():
                return False
        log = 'base-build.stderr' if ctrl['prebuild'] else 'base-test.stderr'
        stderr = (d/'controls-evidence'/ctrl['evidence']/log).read_bytes()
        return b"can't checkout from 'https://github.com/" in stderr and b'offline mode' in stderr
    except FileNotFoundError:
        return False


def replay(case, dest):
    # mkdir claims this issue; a crashed attempt is preserved, never rerun silently.
    dest.mkdir(mode=0o700)
    adapter = HERE/'native_git.py'
    with (dest/'adapter.log').open('xb') as log:
        proc = subprocess.run([sys.executable,'-IB',str(adapter),'--paired','--id',case.name],stdout=log,stderr=subprocess.STDOUT)
    match = re.search(rb'^private evidence: (.+)$',(dest/'adapter.log').read_bytes(),re.M)
    receipt = {'instance_id':case.name,'adapter_exit':proc.returncode,'status':'no_verified_pair'}
    if match:
        root = Path(os.fsdecode(match.group(1))).resolve(strict=True)
        check(root.parent == SCRATCH.resolve() and root.name.startswith('native-git-'),'wrong replay evidence root')
        receipt['working_evidence'] = str(root)
        if (root/'grade/result.json').is_file():
            data = (root/'grade/result.json').read_bytes(); record = json.loads(data)
            seals = {arm:sha((case/(arm+'.patch')).read_bytes()) for arm in ('B','C')}
            check(record.get('scope')=='paired_repair' and record.get('instance_id')==case.name and record.get('patch_sha256')==seals,'unbound replay grade')
            check(record['second_pass']['adapter_sha256']==sha(adapter.read_bytes()) and record['second_pass']['original_result_sha256']==sha((case/'controls-evidence/result.json').read_bytes()),'replay provenance mismatch')
            outcome = record['classification']; check((outcome=='ungradable' and proc.returncode==2) or (outcome in ('both','B_only','C_only','neither') and proc.returncode==0),'unexpected grader exit or classification')
            shutil.copytree(root/'grade',dest/'grade',symlinks=True)
            shutil.copyfile(root/'seed-receipt.json',dest/'seed-receipt.json')
            check(sha((dest/'grade/result.json').read_bytes())==sha(data),'archived result mismatch')
            receipt.update(status='recorded', classification=outcome, result_sha256=sha(data), patch_sha256=seals)
    with (dest/'replay.json').open('x') as f:
        json.dump(receipt,f,indent=2); f.write('\n')
    print(case.name,receipt.get('classification',receipt['status']),flush=True)


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument('--id',help='restrict to one pinned issue')
    ap.add_argument('--plan',action='store_true',help='print eligible issue IDs without writing or grading')
    ap.add_argument('--after-producers',action='store_true',help='wait for the active solver and controls workers to release their locks')
    args = ap.parse_args(); os.umask(0o077)
    if args.after_producers:
        for phase in ('solve','controls'):
            with (RUN/(phase+'.lock')).open('rb') as f:
                fcntl.flock(f,fcntl.LOCK_SH)
    g = primary(); check(sha(g.MANIFEST.read_bytes())==g.MANIFEST_SHA,'manifest changed')
    with g.MANIFEST.open() as f:
        rows = list(csv.DictReader(f))
    check(not args.id or args.id in {r['instance_id'] for r in rows},'unknown issue')
    out = RUN.with_name(RUN.name+'-git-replay')
    for row in rows:
        case = RUN/row['instance_id']; dest = out/case.name
        if (args.id and case.name!=args.id) or row['repo'] not in ('astral-sh/ruff','nushell/nushell') or not candidate(case):
            continue
        if args.plan:
            print(case.name); continue
        out.mkdir(mode=0o700,exist_ok=True)
        if dest.exists():
            print(case.name,'already recorded or claimed; not overwriting',flush=True); continue
        check(shutil.disk_usage(out).free>=8*2**30,'less than 8 GiB free')
        replay(case,dest)


if __name__=='__main__':
    main()
