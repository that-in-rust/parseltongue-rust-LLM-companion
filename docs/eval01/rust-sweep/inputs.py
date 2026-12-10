# /// script
# requires-python = ">=3.10"
# dependencies = ["duckdb==2.0.1"]
# ///
"""Prepare the 43 pinned source trees and issue statements; do not export grading fields."""
import argparse
import csv
import hashlib
import subprocess
from collections import defaultdict
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import duckdb

DATA_SHA = '92abca7cb527b41a9f66d03a26ce441ff7319e3a49f985998fd56be4bb9b08b2'
MANIFEST_SHA = 'feb45782c0aa0f79b1cac57f2441fa4fd1cee066169803922c85b7acb7daa812'
MANIFEST = Path(__file__).resolve().parents[1] / 'rust-instances.csv'


def prepare(data, root):
    for path, expected in [(data, DATA_SHA), (MANIFEST, MANIFEST_SHA)]:
        if hashlib.sha256(path.read_bytes()).hexdigest() != expected:raise ValueError(f'wrong digest: {path}')
    with MANIFEST.open() as f: rows = list(csv.DictReader(f))
    if len(set(r['instance_id'] for r in rows)) != len(rows) or len(rows) != 43:raise ValueError('wrong manifest')
    meta = {r[0]:r[1:] for r in duckdb.connect().execute('select instance_id, repo, base_commit, problem_statement from read_parquet(?)',[str(data)]).fetchall()}
    issues=root/'issues';mirrors=root/'mirrors'; issues.mkdir(exist_ok=True,mode=0o700,parents=True);mirrors.mkdir(exist_ok=True)
    repos=defaultdict(set)
    for r in rows:
        i=r['instance_id']; repo,base,text=meta[i]
        if (repo,base)!=(r['repo'],r['base_commit']):raise ValueError(i)
        p=issues/(i+'.txt')
        if p.exists() and p.read_text()!=text.replace('\r\n','\n'):raise ValueError('existing statement mismatch: '+i)
        if not p.exists():p.write_bytes(text.encode());
        repos[repo].add(base)
    def fetch(entry):
        repo,refs=entry; mirror=mirrors/repo.replace('/','_');cmd=['git','-C',str(mirror)];
        if not mirror.exists():subprocess.run(['git','init','--bare','-q',str(mirror)],check=True)
        missing=[sha for sha in sorted(refs) if subprocess.run(cmd+['rev-parse','--verify','-q','refs/bench/'+sha],capture_output=True).stdout.decode().strip()!=sha]
        if missing:subprocess.run(cmd+['fetch','-q','--depth=1','https://github.com/'+repo+'.git',*[f'{s}:refs/bench/{s}' for s in missing]],check=True,timeout=300)
        for sha in refs:
            if subprocess.check_output(cmd+['rev-parse','refs/bench/'+sha],text=True).strip()!=sha:raise ValueError(sha)
        return repo,len(refs)
    with ThreadPoolExecutor(3) as pool:
        for repo,n in pool.map(fetch,sorted(repos.items())):print(repo,n,flush=True)
    print(f'Verified {len(rows)} public issue statements and base commits; no grading fields exported.')


if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--dataset',type=Path,required=True);p.add_argument('--staged',type=Path,required=True);args=p.parse_args();prepare(args.dataset,args.staged)
