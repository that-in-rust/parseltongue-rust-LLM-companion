"""Read-only verification of a completed controls_valid replay; prints a private receipt."""
import argparse
import collections
import hashlib
import importlib.util
import json
from pathlib import Path
import re
import sys

sys.dont_write_bytecode = True
HERE = Path(__file__).resolve().parent

def require(test, msg):
    if not test:
        raise ValueError(msg)

def sha(b):
    return hashlib.sha256(b).hexdigest()

def verify(root):
    spec = importlib.util.spec_from_file_location('native_git',HERE/'native_git.py')
    assert spec is not None and spec.loader is not None
    adapter = importlib.util.module_from_spec(spec); spec.loader.exec_module(adapter)
    g = adapter.primary()
    require(root.resolve()==root and root.parent==adapter.SCRATCH and root.name.startswith('native-git-'), 'not a replay root')
    digest = {}
    def get(rel,cap=g.MIB):
        b = g.small(root/rel,cap); digest[rel]=sha(b); return b
    seed = json.loads(get('seed-receipt.json'))
    result = json.loads(get('grade/result.json'))
    identity = json.loads(get('grade/identity.json'))
    require(seed==result['second_pass']==identity['second_pass'] and seed['adapter_sha256']==sha((HERE/'native_git.py').read_bytes())
            and seed['primary_sha256']==result['grader_sha256']==adapter.PRIMARY_SHA, 'adapter/primary mismatch')
    instance = result['instance_id']
    require(re.fullmatch(r'(astral-sh__ruff|nushell__nushell)-\d+',instance), 'unexpected ID')
    old_dir = adapter.RUN/instance/'controls-evidence'
    raw = g.small(old_dir/'result.json',g.MIB); old = json.loads(raw)
    require(sha(raw)==seed['original_result_sha256'] and old['classification']=='ungradable', 'original changed')
    for k in ('instance_id','scope','base_commit','dataset_sha256','test_patch_sha256','patch_sha256','toolchain',
              'prepared_lock_sha256','FAIL_TO_PASS','PASS_TO_PASS','rustflags','cargo_args','prebuild','limits'):
        require(result[k]==old[k], 'changed primary input: '+k)
    require(result['classification']=='controls_valid' and result['stage']=='complete' and result['scope']=='grading_controls_only'
            and result['native'] and not result['official'] and not result['patch_sha256'] and
            set(result['arms'])=={'base','wrong','reference'}, 'not a completed controls-only replay')
    attempt = result['evidence']; require(re.fullmatch('attempt-[a-zA-Z0-9_-]+',attempt), 'bad evidence path')
    names = result['FAIL_TO_PASS']+result['PASS_TO_PASS']; counts = {}
    for arm,row in sorted(result['arms'].items()):
        prefix = 'grade/'+attempt+'/'+arm
        require(json.loads(get(prefix+'.json'))==row and row['lock_sha256']==seed['lock_sha256'] and not row['generated_lock'], 'arm identity mismatch')
        require(get(prefix+'-isolation.stdout')==b'source readable; private file and local TCP denied\n' and not get(prefix+'-isolation.stderr'), 'failed probe')
        err = get(prefix+'-test.stderr',g.LOG_LIMIT).decode(errors='replace')
        require(re.search(r'^\s*Running .+',err,re.M),'no cargo runner line')
        stdout = get(prefix+'-test.stdout',g.LOG_LIMIT).decode(errors='replace')
        observed = g.statuses(stdout,names,row['cargo_exit'])
        expected = {n: ('FAILED' if n in result['FAIL_TO_PASS'] and arm!='reference' else 'ok') for n in names}
        require(observed==row['statuses']==expected, 'exact named test mismatch')
        counts[arm]=dict(collections.Counter(observed.values()),cargo_exit=row['cargo_exit'])
    return dict(instance=instance,classification=result['classification'],native=True,official=False,
                fail_to_pass=len(result['FAIL_TO_PASS']),pass_to_pass=len(result['PASS_TO_PASS']),counts=counts,
                source=seed,files_sha256=digest)

if __name__=='__main__':
    cli=argparse.ArgumentParser(description=__doc__); cli.add_argument('root',type=Path)
    print(json.dumps(verify(cli.parse_args().root),indent=2,sort_keys=True))
