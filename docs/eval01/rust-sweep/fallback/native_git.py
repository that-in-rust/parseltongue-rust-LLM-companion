# /// script
# requires-python = ">=3.11"
# dependencies = ["duckdb==2.0.1"]
# ///
"""Optional native replay for original offline Git checkout failures. No network or solver."""
import argparse
import csv
import hashlib
import importlib.util
import io
import json
import os
from pathlib import Path
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import tomllib

sys.dont_write_bytecode = True
HERE = Path(__file__).resolve().parent
PRIMARY = HERE.parent/'grade.py'
PRIMARY_SHA = 'ea275dbc920ef6a98112095517b2acd3e0829156268d0551de177c30f47530a1'
HOME = Path.home()
SCRATCH = HOME/'.hermes/cache/scratch'
RUN = HOME/'Documents/ChatGPT/parseltongue-eval-runs/20261210-rust-01'
MIRRORS = SCRATCH/'sb.5d9Sgy/mirrors'
DATA = SCRATCH/'eval-plan.O8Z8ve/data.parquet'
TOOL = HOME/'.rustup/toolchains/1.94.1-aarch64-apple-darwin'
# Authenticated anonymously against each public GitHub git/commits/<sha> endpoint
# during adapter preparation, not fetched at grading time. Exact lock strings only.
SALSA = 'git+https://github.com/salsa-rs/salsa.git?rev=88a1d7774d78f048fbd77d40abca9ebd729fd1f0#88a1d7774d78f048fbd77d40abca9ebd729fd1f0'
LSP = 'git+https://github.com/astral-sh/lsp-types.git?rev=3512a9f#3512a9f33eadc5402cfab1b8f7340824c8ca1439'
REED = 'git+https://github.com/nushell/reedline?branch=main#'
SOURCES = {
    SALSA: ('salsa-e6f3bb7c2a062968','33852656c9afb2244a9f95e692b7059073c854c5'),
    LSP: ('lsp-types-00f0b207d7d3b3d9','ee717e01608bb1e9d61fbeaeba9586249167b92a'),
    REED+'a580ea56d4e5a889468b2969d2a1534379504ab6': ('reedline-68c4267336505bba','b2ea48aa8768e4b0562b98d775e8a18ca98b4e48'),
    REED+'919292e40fd417e3da882692021961b444150c59': ('reedline-68c4267336505bba','4c4652b6d0679372dd5a0e785eed26c3adf42032'),
    REED+'7af89595377fa59d2a6a2333718d60adf61c86b1': ('reedline-68c4267336505bba','1b918e2a7c6b9bec0b452838c30aa9b38ddb0e4e'),
}
GIT_ENV = dict(HOME='/var/empty', PATH='/usr/bin:/bin', LC_ALL='C', GIT_CONFIG_NOSYSTEM='1',
               GIT_CONFIG_GLOBAL='/dev/null', GIT_ALLOW_PROTOCOL='', GIT_TERMINAL_PROMPT='0',
               GIT_NO_REPLACE_OBJECTS='1', GIT_ATTR_NOSYSTEM='1', GIT_CEILING_DIRECTORIES=str(SCRATCH))


def check(cond, message):
    if not cond:
        raise ValueError(message)


def sha(data):
    return hashlib.sha256(data).hexdigest()


def git(cwd, *args, data=b'', objects=None):
    env = GIT_ENV.copy()
    if objects is not None:
        env['GIT_ALTERNATE_OBJECT_DIRECTORIES'] = str(objects)
    return subprocess.run(['/usr/bin/git','-c','core.hooksPath=/dev/null','-c','gc.auto=0',
        '-c','protocol.allow=never','-c','pack.threads=1',*args], cwd=cwd, env=env,
        input=data, stdout=subprocess.PIPE, check=True, timeout=120).stdout


def make_db(source, dest):
    """Create one shallow DB solely from a verified commit and its exact tree closure."""
    check(source in SOURCES, 'not an approved public lock source/revision')
    name, tree = SOURCES[source]
    rev = source.split('#')[1]
    objects = HOME/'.cargo/git/db'/name/'objects'
    check(objects.resolve(strict=True) == objects and not any(p.is_symlink() for p in objects.rglob('*'))
          and not (objects/'info/alternates').exists() and not (objects/'info/http-alternates').exists(),
          'indirect object store refused')
    dest.mkdir()
    git(dest,'init','-q','--bare','--initial-branch=main','--template=','.')
    # The host DB is never the Git workdir/git-dir: no source config, hooks, refs,
    # history traversal or checkout; only this object store is consulted.
    check(git(dest,'rev-parse',rev+'^{tree}',objects=objects).decode().strip() == tree, 'wrong public root tree')
    listing = git(dest,'ls-tree','-r','-t','-z',tree,objects=objects)
    ids = {rev.encode(),tree.encode()}
    for entry in listing.rstrip(b'\0').split(b'\0'):
        header, path = entry.split(b'\t',1)
        mode, kind, oid = header.split()
        check(kind in (b'blob',b'tree') and mode in (b'040000',b'100644',b'100755',b'120000')
              and re.fullmatch(b'[a-f0-9]{40}',oid), 'non-self-contained tree')
        ids.add(oid)
    pack = git(dest,'pack-objects','--stdout','--window=0','--no-reuse-object','--no-reuse-delta',
               data=b'\n'.join(sorted(ids))+b'\n',objects=objects)
    git(dest,'index-pack','--stdin',data=pack)
    (dest/'shallow').write_text(rev+'\n')
    git(dest,'update-ref','refs/heads/main',rev)
    git(dest,'fsck','--full','--strict','--no-reflogs')
    check(set(git(dest,'cat-file','--batch-all-objects','--batch-check=%(objectname)').splitlines()) == ids,
          'unexpected objects in filtered DB')
    return dict(source=source, db=name, commit=rev, tree=tree, objects=len(ids), pack_sha256=sha(pack))


def primary():
    check(sha(PRIMARY.read_bytes()) == PRIMARY_SHA, 'primary grader changed; review before reuse')
    spec = importlib.util.spec_from_file_location('frozen_native', PRIMARY)
    assert spec is not None and spec.loader is not None
    g = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(g)
    return g


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument('--id',required=True)
    ap.add_argument('--paired',action='store_true',help='recheck controls then grade only original sealed patches')
    args = ap.parse_args()
    os.umask(0o077)
    check(sys.platform == 'darwin' and os.geteuid() != 0, 'requires non-root macOS')
    g = primary()
    manifest = g.MANIFEST.read_bytes()
    check(sha(manifest) == g.MANIFEST_SHA, 'wrong manifest')
    [row] = [r for r in csv.DictReader(io.StringIO(manifest.decode())) if r['instance_id']==args.id]
    check(row['repo'] in ('astral-sh/ruff','nushell/nushell'), 'unsupported repository')
    case = RUN/args.id
    original = case/'controls-evidence'
    oldraw = g.small(original/'result.json',g.MIB)
    old = json.loads(oldraw)
    base = row['base_commit']
    check((old['classification'],old['stage'],old['scope'],old['base_commit'],old['instance_id'],old['grader_sha256'],
           old['dataset_sha256'],old['requested_toolchain'],old['prepared_lock_sha256']) ==
          ('ungradable','base','grading_controls_only',base,args.id,PRIMARY_SHA,g.DATA_SHA,str(TOOL),None),
          'not an eligible original setup failure')
    check(re.fullmatch('attempt-[a-zA-Z0-9_-]+',old['evidence']), 'invalid evidence directory')
    stderr = g.small(original/old['evidence']/('base-build.stderr' if old['prebuild'] else 'base-test.stderr'),g.LOG_LIMIT)
    check(b"can't checkout from 'https://github.com/" in stderr and b'offline mode' in stderr, 'not an offline Git checkout failure')
    mirror = MIRRORS/row['repo'].replace('/','_')
    lock = git(mirror,'cat-file','blob',base+':Cargo.lock')
    sources = sorted({p['source'] for p in tomllib.loads(lock.decode())['package'] if p.get('source','').startswith('git+')})
    check(sources and all(s in SOURCES for s in sources), 'lock contains an unapproved Git source')
    case_ids = [s.split('?',1)[0].removeprefix('git+').encode() for s in sources]
    check(any(b"can't checkout from '"+s+b"'" in stderr for s in case_ids), 'failure not tied to approved URL')
    check(old['base_repo']==str(mirror) and old['cargo_seed']==str(HOME/'.cargo'), 'original input mismatch')
    # A fresh, private, disjoint output each time. Never resume or write into the sweep.
    root = Path(tempfile.mkdtemp(prefix='native-git-',dir=SCRATCH))
    print('private evidence:',root,flush=True)
    seed = root/'seed'; seed.mkdir(); receipt = []
    for src in sources:
        receipt.append(make_db(src,seed/SOURCES[src][0]))
    frozen = dict(adapter_sha256=sha(Path(__file__).read_bytes()), original_result_sha256=sha(oldraw),
                  original_failure_stderr_sha256=sha(stderr), lock_sha256=sha(lock), sources=receipt,
                  primary_sha256=PRIMARY_SHA, instance_id=args.id, official=False)
    g.atomic(root/'seed-receipt.json',frozen)
    mode = ['--controls-only']
    if args.paired:
        seals = root/'sealed'; seals.mkdir()
        for arm in ('B','C'):
            r = json.loads(g.small(case/arm/'result.json',g.MIB*16))
            diff = g.small(case/(arm+'.patch'),16*g.MIB)
            check(r.get('status') in ('completed','model_failure') and sha(diff)==r.get('patch_sha256')==r.get('export_sha256'),
                  'no eligible sealed '+arm+' patch')
            (seals/(arm+'.patch')).write_bytes(diff)
        mode = ['--patch-dir',str(seals)]
    original_seed = g.seed_cache
    def seed_cache(registry, cache):
        # After checkout/patching, before ANY build. Frozen lock or no native grade.
        g.require(g.sha(g.small(cache.parent/'src/Cargo.lock',4*g.MIB))==frozen['lock_sha256'], 'dependency lock differs')
        allow = original_seed(registry,cache)
        shutil.copytree(seed,cache/'git/db',copy_function=shutil.copyfile)
        return allow  # Unchanged sandbox grants. No seed or host git paths added.
    g.seed_cache = seed_cache
    original_atomic = g.atomic
    def annotate(path, obj):
        if path.name in ('identity.json','result.json'):
            obj = dict(obj, second_pass=frozen)
        original_atomic(path,obj)
    g.atomic = annotate
    sys.argv = [str(PRIMARY),'--id',args.id,'--dataset',str(DATA),'--repo',str(mirror),'--toolchain',str(TOOL),
                '--out',str(root/'grade'),*mode]
    g.main()
    result = json.loads(g.small(root/'grade/result.json',g.MIB))
    check(result['second_pass']==frozen and result['test_patch_sha256']==old['test_patch_sha256'] and
          result['toolchain']==old['toolchain'], 'receipt consistency failure')
    return 2 if result['classification']=='ungradable' else 0


if __name__ == '__main__':
    def interrupt(sig, _frame):
        raise SystemExit(128+sig)
    for sig in (signal.SIGTERM,signal.SIGHUP):
        signal.signal(sig,interrupt)
    sys.exit(main())
