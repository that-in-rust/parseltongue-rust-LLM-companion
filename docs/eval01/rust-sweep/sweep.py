"""Private two-arm native Rust sweep. Use only the pinned, locally staged inputs."""
import argparse
import csv
import fcntl
import hashlib
import json
import os
from pathlib import Path
import shutil
import signal
import subprocess
import sys
import tempfile
import time

HERE = Path(__file__).resolve().parent
MANIFEST = HERE.parent / 'rust-instances.csv'
MANIFEST_SHA = 'feb45782c0aa0f79b1cac57f2441fa4fd1cee066169803922c85b7acb7daa812'
MODEL = 'gpt-6.2-astra'


def digest(p):
    return hashlib.sha256(p.read_bytes()).hexdigest()


def store(path, value):
    path.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile(mode='w', dir=path.parent, delete=False) as f:
        f.write(json.dumps(value, indent=2) + '\n'); temp=Path(f.name)
    temp.replace(path)


def run(args, cwd, env=None, log=None, timeout=900):
    with open(log or os.devnull, 'wb') as out:
        proc = subprocess.Popen(list(map(str, args)), cwd=cwd, env=env, stdin=subprocess.DEVNULL, stdout=out, stderr=subprocess.STDOUT, start_new_session=True)
        try:
            return proc.wait(timeout=timeout)
        except BaseException:
            try: os.killpg(proc.pid, signal.SIGKILL)
            except ProcessLookupError: pass
            proc.wait(); raise


def git(*args, cwd):
    subprocess.run(['git', '-c', 'core.hooksPath=/dev/null', *map(str,args)], cwd=cwd, check=True, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE, timeout=120)


def checkout(staged, row, path):
    path.mkdir(); ref = row['base_commit']; mirror = staged / 'mirrors' / row['repo'].replace('/', '_')
    git('init', '-q', cwd=path); git('fetch', '--no-tags', '-q', '--depth=1', mirror, 'refs/bench/' + ref, cwd=path); git('checkout', '-q', '--detach', ref, cwd=path)
    assert subprocess.check_output(['git','rev-parse','HEAD'],cwd=path,text=True).strip()==ref


def cases():
    if digest(MANIFEST) != MANIFEST_SHA: raise ValueError('manifest changed')
    rows = list(csv.DictReader(MANIFEST.open())); assert len(rows)==len({r['instance_id'] for r in rows})==43
    # Pilot first. Use deterministic ordering within each wave, never by grade.
    return sorted(rows,key=lambda r:(r['phase']!='pilot',hashlib.sha256(('private-rust-v1:'+r['instance_id']).encode()).digest()))


def summary(run_dir, rows):
    matrix = []
    for row in rows:
        d = run_dir / row['instance_id']; rr={'id':row['instance_id'],'phase':row['phase']}
        for arm in ['B','C']:
            s = d/arm/'result.json'; rec=json.loads(s.read_text()) if s.exists() else {}; rr[arm] = rec.get('status','unknown') if s.exists() else ('running_or_interrupted' if (d/arm/'started.json').exists() else 'source_read_complete' if (d/arm/'first-read/receipt.json').exists() else 'source_read_started' if (d/arm/'first-read/started.json').exists() else 'pending')
            rr[arm+'_reason']=rec.get('reason'); events=rec.get('tool_events',[]); rr[arm+'_graph_actions']=[{'tool':x['tool'],'ok':x['ok']} for x in events if x['tool'].startswith(('cbm_','pt_'))]
        grade = d/'grade.json'; g=json.loads(grade.read_text()) if grade.exists() else {}; rr['classification'] = g.get('classification','ungradable') if grade.exists() else 'not_graded';rr['grading_reason']=g.get('reason');matrix.append(rr)
    store(run_dir/'matrix.json',matrix)
    for key in ('B','C','classification'):
        vals=[r[key] for r in matrix];print(key,{v:vals.count(v) for v in sorted(set(vals))},flush=True)


def main():
    ap=argparse.ArgumentParser(description=__doc__);ap.add_argument('phase',choices=['stage','solve','controls','grade','status']);ap.add_argument('--staged',type=Path,required=True);ap.add_argument('--out',type=Path,required=True);ap.add_argument('--pt',type=Path);ap.add_argument('--dataset',type=Path);ap.add_argument('--endpoint',default='hermes-cli'); a=ap.parse_args(); a.out=a.out.resolve();a.staged=a.staged.resolve();a.out.mkdir(parents=True,exist_ok=True); rows=cases()
    if a.phase=='status': summary(a.out,rows);return
    lock=(a.out/(a.phase+'.lock')).open('a'); fcntl.flock(lock,fcntl.LOCK_EX|fcntl.LOCK_NB)
    os.umask(0o077); env=dict(os.environ); env.pop('CARGO_TARGET_DIR',None); env.update(CARGO_INCREMENTAL='0',CARGO_BUILD_JOBS='2',CARGO_TERM_COLOR='never',TMPDIR=str(a.staged));
    if a.phase=='solve':
        if not a.pt or not a.pt.is_file():raise ValueError('supply a verified native Parseltongue binary')
        cbm=shutil.which('codebase-memory-mcp')
        if cbm is None: raise ValueError('Codebase Memory is missing from PATH')
        pins={'model':MODEL,'endpoint':a.endpoint,'manifest':MANIFEST_SHA,'solver':digest(HERE/'solve.py'),'first_read':digest(HERE/'first_read.py'),'pt':digest(a.pt),'cbm':digest(Path(cbm)),'controller':digest(Path(__file__))}; p=a.out/'solver-pins.json';
        if p.exists() and json.loads(p.read_text())!=pins:raise ValueError('do not mix solver versions')
        store(p,pins)
    consecutive_backend_errors=0
    for r in rows:
        i=r['instance_id']; d=a.out/i; d.mkdir(exist_ok=True); print(a.phase,i,flush=True)
        free=shutil.disk_usage(a.staged).free
        if free < 8*2**30:raise RuntimeError(f'less than 8 GiB free; safely stopping before {i}')
        if a.phase=='stage':
            if (d/'stage.json').exists():continue
            with tempfile.TemporaryDirectory(dir=a.staged,prefix='dep-') as t:
                repo=Path(t)/'src';checkout(a.staged,r,repo); locked=(repo/'Cargo.lock').is_file()
                c=['cargo','+1.94.1','fetch','--target','aarch64-apple-darwin'];c+=['--locked'] if locked else []
                try: rc=run(c,repo,dict(env,CARGO_NET_OFFLINE='false'),d/'fetch.log',timeout=180)
                except subprocess.TimeoutExpired: rc=124
                if not locked and (repo/'Cargo.lock').exists():shutil.copyfile(repo/'Cargo.lock',d/'prepared.lock')
                store(d/'stage.json',{'instance_id':i,'base':r['base_commit'],'issue_sha256':digest(a.staged/'issues'/(i+'.txt')),'fetch_exit':rc,'original_lock':locked});continue
        if a.phase=='solve':
            for arm in (('B','C') if int(hashlib.sha256(i.encode()).hexdigest(),16)%2 else ('C','B')):
                slot=d/arm; started=slot/'started.json'; receipt=slot/'result.json'
                if receipt.exists():continue
                if started.exists():raise RuntimeError(f'preserving interrupted attempt {i}/{arm}; inspect before resuming')
                if not (d/'stage.json').exists():raise ValueError('stage all inputs before solving')
                first=slot/'first-read'; initial=first/'solver-input.txt'
                if not (first/'receipt.json').exists() or digest(initial)!=json.loads((first/'receipt.json').read_text())['input_sha256']:raise ValueError('first source-read receipt is missing or does not match')
                slot.mkdir(exist_ok=True)
                with tempfile.TemporaryDirectory(dir=a.staged,prefix='w') as t:
                    repo=Path(t)/'src';checkout(a.staged,r,repo)
                    if (d/'prepared.lock').exists():
                        shutil.copyfile(d/'prepared.lock',repo/'Cargo.lock');git('add','-f','Cargo.lock',cwd=repo);git('-c','user.name=Benchmark','-c','user.email=local@invalid','commit','-qm','Identical staged dependency lock',cwd=repo)
                    store(started,{'started':time.time(),'arm':arm,'instance_id':i});
                    args=[sys.executable,HERE/'solve.py','--workspace',repo,'--issue',initial,'--arm',arm,'--out',slot/'attempt','--pt',a.pt,'--endpoint',a.endpoint,'--model',MODEL]
                    try: rc=run(args,repo,dict(env,CARGO_NET_OFFLINE='true'),timeout=1200,log=slot/'controller.log')
                    except subprocess.TimeoutExpired:rc=124
                    s=slot/'attempt'/'result.json';patch=slot/'attempt'/'candidate.patch'
                    result=json.loads(s.read_text()) if s.exists() else {'status':'infra_error','reason':f'solver returned {rc} without receipt'}
                    if patch.exists():shutil.copyfile(patch,d/(arm+'.patch'));result['export_sha256']=digest(patch)
                    store(receipt,result);print(i,arm,result.get('status'),flush=True)
                    status=result.get('status');reason=result.get('reason','');infrastructure=status=='infra_error'
                    if infrastructure and ('canary' in reason or 'unsafe_wire' in reason or 'unexpected_native_tool' in reason):raise RuntimeError(f'{i}/{arm}: isolation or wire contract failed; stopped before additional calls')
                    is_backend=infrastructure and any(w in reason.lower() for w in ('oauth','adapter','transport','timeout','ratelimit','connection','servererror','authentication','quota'))
                    consecutive_backend_errors=consecutive_backend_errors+1 if is_backend else 0
                    if consecutive_backend_errors>=3:raise RuntimeError('repeated model transport failure; receipts preserved')
            summary(a.out,rows)
        if a.phase in ('controls','grade'):
            controls = a.phase=='controls'; key = 'controls' if controls else 'grade'
            if (d/(key+'.json')).exists():continue
            if not controls:
                if not all((d/arm/'result.json').is_file() for arm in ('B','C')):continue
                attempts={arm:json.loads((d/arm/'result.json').read_text()) for arm in ('B','C')}
                bad=[arm+': '+str(v.get('reason',v.get('status'))) for arm,v in attempts.items() if v.get('status') not in ('completed','model_failure')]
                if bad:
                    store(d/'grade.json',{'classification':'ungradable','instance_id':i,'reason':'; '.join(bad)});continue
                if not all((d/(arm+'.patch')).is_file() and digest(d/(arm+'.patch'))==attempts[arm].get('patch_sha256') for arm in ('B','C')):raise ValueError('missing or mismatched sealed patch')
            if a.dataset is None:raise ValueError('missing pinned dataset')
            g=d/(key+'-evidence');base=a.staged/'mirrors'/r['repo'].replace('/','_')
            tool=Path(subprocess.check_output(['rustup','which','--toolchain','1.94.1','rustc'],text=True).strip()).resolve().parent.parent
            args=['uv','run','--script',HERE/'grade.py','--dataset',a.dataset,'--repo',base,'--id',i,'--out',g,'--toolchain',tool]
            args += ['--controls-only'] if controls else ['--patch-dir',d]
            if (d/'prepared.lock').exists():args+=['--prepared-lock',d/'prepared.lock']
            try:rc=run(args,a.staged,env,d/(key+'-controller.log'),timeout=5400)
            except subprocess.TimeoutExpired:rc=124
            result=json.loads((g/'result.json').read_text()) if (g/'result.json').exists() else {'classification':'ungradable','reason':f'native grader returned {rc} without receipt'}
            store(d/(key+'.json'),result);print(i,result.get('classification'),flush=True)
            if not controls:summary(a.out,rows)
    summary(a.out,rows)

if __name__=='__main__':main()
