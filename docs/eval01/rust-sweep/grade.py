# /// script
# requires-python = ">=3.11"
# dependencies = ["duckdb==2.0.1"]
# ///
"""Private native Darwin grader; NOT the official Docker harness. Run as an ordinary user.

uv run --script grade.py --dataset FILE --repo BASE_GIT_CLONE --id INSTANCE_ID \
    --patch-dir DIR --out NEW_DIR

DIR contains B.patch and C.patch (empty is valid). NEW_DIR must be outside Git.
Prestage public crates.io sparse index and archives in ~/.cargo or --cargo-seed;
no downloads, package installation, or Rustup toolchain switching inside a run.
--toolchain is an operator-trusted Rust sysroot (default: installed rustup stable).
Missing native dependencies, sandbox incompatibility, and incomplete tests are
ungradable, not solver losses. Evidence is private. Do not mount it for solvers.
A completed directory is never overwritten/reused; an interrupted same-input run
can restart in-place, preserving previous logs but redoing *all* arms cold.
SIGINT/SIGTERM unwind the active build. After an uncatchable kill, inspect old
attempt-*/work-* directories for abandoned builds; no old build is ever reused.
"""
import argparse
from collections import Counter, defaultdict
import csv
import fcntl
import hashlib
import io
import json
import os
from pathlib import Path
import platform
import re
import resource
import selectors
import shlex
import shutil
import signal
import stat
import subprocess as sp
import sys
import tempfile
import time

import duckdb

DATA_SHA = '92abca7cb527b41a9f66d03a26ce441ff7319e3a49f985998fd56be4bb9b08b2'
MANIFEST_SHA = 'feb45782c0aa0f79b1cac57f2441fa4fd1cee066169803922c85b7acb7daa812'
MANIFEST = Path(__file__).resolve().parents[1] / 'rust-instances.csv'
SYSTEM_ENV = dict(PATH='/usr/bin:/bin', HOME='/var/empty', USER='grader', LOGNAME='grader',
                  LC_ALL='C', GIT_CONFIG_NOSYSTEM='1', GIT_CONFIG_GLOBAL='/dev/null',
                  GIT_TERMINAL_PROMPT='0', GIT_ALLOW_PROTOCOL='', GIT_NO_REPLACE_OBJECTS='1')
GIT = ['/usr/bin/git', '-c', 'core.hooksPath=/dev/null', '-c', 'core.fsmonitor=false',
       '-c', 'gc.auto=0', '-c', 'maintenance.auto=false', '-c', 'protocol.allow=never']
MIB = 1024**2
RESERVE = 5 * 1024**3
LOG_LIMIT = 32 * MIB
TIME_LIMIT = 900
START = ": '>>>>> Start Test Output'"
END = ": '>>>>> End Test Output'"
LABEL = r'[A-Za-z0-9_][A-Za-z0-9_.:-]*'
# Trusted isolation canary, NOT a script from the dataset/submission. Require an
# access denial (not ENOENT or ECONNREFUSED). Never connect to a nonlocal address.
PROBE = '''open(my $r, '<', 'Cargo.toml') or die "unreadable source";
open(my $bad,'<',$ARGV[0]) and die "private file readable";
die "wrong file denial: $!" unless $! == EPERM || $! == EACCES;
if (socket(my $s, AF_INET, SOCK_STREAM, 0)) {
  connect($s, sockaddr_in(9, inet_aton('127.0.0.1'))) and die "TCP permitted";
}
die "wrong network denial: $!" unless $! == EPERM || $! == EACCES;
print "source readable; private file and local TCP denied\\n";'''


class Invalid(Exception):
    pass


def require(ok, message):
    if not ok:
        raise Invalid(message)


def sha(data):
    return hashlib.sha256(data).hexdigest()


def small(path, cap):
    # Do not follow candidate-controlled links, read devices or wait on FIFOs.
    fd = os.open(path, os.O_RDONLY | os.O_NONBLOCK | os.O_NOFOLLOW)
    with os.fdopen(fd, 'rb') as f:
        st = os.fstat(fd)
        require(stat.S_ISREG(st.st_mode) and st.st_size <= cap, 'nonregular/oversize input: ' + path.name)
        data = f.read(cap + 1)
        require(len(data) <= cap, 'oversize input: ' + path.name)
        return data


def atomic(path, data):
    with tempfile.NamedTemporaryFile(dir=path.parent, delete=False) as f:
        f.write((json.dumps(data, indent=2, sort_keys=True) + '\n').encode())
        f.flush(); os.fsync(f.fileno())
    os.replace(f.name, path)


def trusted(argv, cwd, *, input=None, env=SYSTEM_ENV):
    p = sp.run(argv, cwd=cwd, env=env, input=input or b'', stdout=sp.PIPE, stderr=sp.PIPE, timeout=120)
    if p.returncode:
        # No patch or dataset script is interpolated into an executable command.
        raise Invalid(f'{Path(argv[0]).name} exit {p.returncode}: ' + p.stderr.decode(errors='replace')[-900:])
    return p.stdout.decode().strip()


def git(cwd, *args, input=None):
    return trusted([*GIT, *args], cwd, input=input)


def plan(base, script, tests):
    # Parse the WHOLE pinned template. Never run the shell wrapper or heredoc.
    prefix = '\n'.join(['#!/bin/bash', 'set -uxo pipefail', 'cd /testbed',
        'git config --global --add safe.directory /testbed', 'git status', 'git show',
        f'git -c core.fileMode=false diff {base}', ''])
    require(script.startswith(prefix), 'unsupported setup preamble')
    marker = "git apply -v - <<'EOF_114329324912'\n" + tests + '\nEOF_114329324912\n'
    parts = script[len(prefix):].split(marker)
    require(len(parts) == 2, 'unsupported test patch wrapper or payload mismatch')
    reset = parts[0].strip().splitlines()
    require(len(reset) == 1, 'unsupported reset commands')
    restore, remove = [], []
    for segment in reset[0].split(' && '):
        words = segment.split()
        if words[:3] == ['git', 'checkout', base]:
            paths = words[3:]; restore.extend(paths)
        elif words[:2] == ['rm', '-f']:
            paths = words[2:]; remove.extend(paths)
        else:
            raise Invalid('unsupported reset operation')
        require(paths and all(re.fullmatch(r'[A-Za-z0-9_][A-Za-z0-9_/~.-]*', p) and
                not {'.', '..', '.git', ''}.intersection(p.split('/')) for p in paths), 'unsafe reset path')
    lines = parts[1].strip().splitlines()
    prebuild = lines[:1] == ['cargo build']
    if prebuild:
        lines = lines[1:]
    require(len(lines) == 4 and lines[0] == START and lines[2:] == [END, reset[0]], 'unsupported test wrapper')
    m = re.fullmatch(r'\(([^()\n]+)\) \| cat', lines[1])
    if m is None:
        raise Invalid('unsupported test pipe')
    words = shlex.split(m[1]); flags = ''
    if words and words[0] in ('RUSTFLAGS=-Awarnings', 'RUSTFLAGS=--cfg tokio_unstable'):
        flags = words.pop(0).split('=', 1)[1]
    require(words[:2] == ['cargo', 'test'], 'unsupported test executable')
    args = words[2:]; i = 0; libtest = False
    while i < len(args):
        token = args[i]; i += 1
        if not libtest and token in ('--package', '-p', '--test', '--features'):
            require(i < len(args) and re.fullmatch(r'[A-Za-z0-9_][A-Za-z0-9_-]*', args[i]), 'invalid cargo selector')
            i += 1
        elif token == '--' and not libtest:
            libtest = True
        elif not libtest and token in ('--lib', '--no-fail-fast') or libtest and token == '--exact':
            pass
        else:
            require(re.fullmatch(LABEL, token), 'unsupported cargo/libtest argument')
    return remove, restore, prebuild, flags, args


def read_task(a, data):
    manifest = MANIFEST.read_bytes()
    require(sha(manifest) == MANIFEST_SHA, 'wrong Rust manifest digest')
    rows = [r for r in csv.DictReader(io.StringIO(manifest.decode())) if r['instance_id'] == a.id]
    require(len(rows) == 1, 'instance not in pinned Rust slice')
    require(sha(data) == DATA_SHA, 'wrong dataset digest')
    # Query only a private copy of the exact bytes just hashed (no pathname race).
    with tempfile.NamedTemporaryFile(dir=a.attempt, suffix='.parquet') as f:
        f.write(data); f.flush()
        with duckdb.connect(config={'threads': '1', 'autoload_known_extensions': 'false'}) as db:
            task = db.execute('select repo,base_commit,patch,test_patch,eval_script,FAIL_TO_PASS,PASS_TO_PASS '
                              'from read_parquet(?) where instance_id=?', [f.name, a.id]).fetchall()
    require(len(task) == 1, 'missing/duplicate dataset row')
    repo, base, gold, tests, script, fail, passed = task[0]
    require((repo, base) == (rows[0]['repo'], rows[0]['base_commit']) and re.fullmatch('[0-9a-f]{40}', base), 'base mismatch')
    names = fail + passed
    require(fail and len(names) == len(set(names)) and all(re.fullmatch(LABEL, n) for n in names), 'unsupported test labels')
    return base, gold.encode(), tests.encode(), fail, passed, plan(base, script, tests)


def vol(path):
    # Darwin inode aliases keep login names out of HOME, PATH, TMPDIR, etc.
    st = path.stat(); alias = Path(f'/.vol/{st.st_dev}/{st.st_ino}')
    require(os.path.samefile(path, alias), 'Darwin volume aliases unavailable')
    return str(alias)


def free(path):
    require(shutil.disk_usage(path).free >= RESERVE, 'less than 5 GiB free disk')


def policy(src, writable, tool, seed, dev):
    # No system.sb: it grants additional IPC and host service access. Never allow
    # /System wholesale (/System/Volumes/Data), /usr/local, /opt/homebrew or HOME.
    quote = lambda path: json.dumps(str(path), ensure_ascii=False)
    dirs = lambda paths: ' '.join('(subpath ' + quote(p) + ')' for p in paths)
    ro = [src, tool, dev, '/usr/bin', '/bin', '/usr/lib', '/usr/libexec', '/usr/share',
          '/System/Library', '/private/var/db/timezone', *seed]
    return f'''(version 1)(deny default)(import "dyld-support.sb")
(allow process-exec process-fork sysctl-read file-read-metadata)
(deny sysctl-read (sysctl-name-prefix "kern.procargs"))
(deny syscall-unix (syscall-number SYS_setsid SYS_setpgid))
(allow signal (target same-sandbox))
(allow file-read* file-map-executable {dirs(ro + writable)})
(allow file-write* {dirs(writable)})
(allow file-read* (literal "/private/etc/ssl/openssl.cnf") (literal "/dev/random") (literal "/dev/urandom"))
(allow file-read* file-write-data (literal "/dev/null") (literal "/dev/zero"))
(deny network*)'''


def limits(nproc):
    for key, val in [(resource.RLIMIT_CORE, 0), (resource.RLIMIT_CPU, TIME_LIMIT),
            (resource.RLIMIT_FSIZE, 2*1024**3), (resource.RLIMIT_NOFILE, 1024),
            (resource.RLIMIT_NPROC, nproc)]:
        hard = resource.getrlimit(key)[1]
        limit = val if hard == resource.RLIM_INFINITY else min(hard, val)
        resource.setrlimit(key, (limit, limit))


def run(a, src, profile, env, cmd, name):
    free(a.attempt); start = time.monotonic(); total = 0; next_rss = start + 1
    with (a.attempt / (name + '.stdout')).open('xb') as stdout, (a.attempt / (name + '.stderr')).open('xb') as stderr:
        proc = sp.Popen(['/usr/bin/sandbox-exec', '-p', profile, *cmd], cwd=src, env=env,
                        stdin=sp.DEVNULL, stdout=sp.PIPE, stderr=sp.PIPE, start_new_session=True,
                        preexec_fn=lambda: limits(a.nproc))
        assert proc.stdout is not None and proc.stderr is not None
        try:
            with selectors.DefaultSelector() as sel:
                for stream, dest in ((proc.stdout, stdout), (proc.stderr, stderr)):
                    sel.register(stream, selectors.EVENT_READ, dest)
                while sel.get_map() or proc.poll() is None:
                    require(time.monotonic() - start < TIME_LIMIT, f'{name}: wall timeout')
                    free(a.attempt)
                    if time.monotonic() >= next_rss:
                        usage = trusted(['/bin/ps','-axo','pgid=,rss='], a.out)
                        rss = sum(int(kb) for pg,kb in (line.split() for line in usage.splitlines()) if int(pg) == proc.pid)
                        require(rss <= 6*1024**2, f'{name}: group RSS exceeds 6 GiB')
                        next_rss = time.monotonic() + 1
                    for k, _ in sel.select(0.25):
                        chunk = os.read(k.fd, 65536)
                        if not chunk:
                            sel.unregister(k.fileobj); continue
                        total += len(chunk); require(total <= LOG_LIMIT, f'{name}: output limit')
                        k.data.write(chunk)
        finally:
            try:
                os.killpg(proc.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            proc.wait(); proc.stdout.close(); proc.stderr.close()
    return proc.returncode


def statuses(text, names, code):
    # Only completed libtest blocks, not compiler messages, failure descriptions,
    # 'running 0 tests', ignored tests, or substring matches. Verify summary counts.
    seen = defaultdict(list); block = None; count = 0; failures = 0
    for line in text.splitlines():
        if m := re.fullmatch(r'running (\d+) tests?', line):
            require(block is None, 'incomplete libtest block'); block = []; count = int(m[1]); continue
        if block is None:
            continue
        if m := re.fullmatch(r'test (.+?) \.\.\. (ok|FAILED|ignored)(?:, .*)?', line):
            block.append((m[1], m[2])); continue
        if m := re.fullmatch(r'test result: (ok|FAILED)\. (\d+) passed; (\d+) failed; (\d+) ignored; .*', line):
            counts = Counter(s for _, s in block); num = tuple(map(int, m.groups()[1:]))
            require(sum(num) == count == len(block) and num == tuple(counts[s] for s in ('ok', 'FAILED', 'ignored'))
                    and (m[1] == 'FAILED') == bool(num[1]), 'libtest result count/status mismatch')
            failures += num[1]
            for n, s in block:
                seen[n].append(s)
            block = None
    require(block is None, 'incomplete libtest summary')
    missing = [n for n in names if seen[n] not in (['ok'], ['FAILED'])]
    require(not missing, f'{len(missing)} missing, duplicate, or skipped named test(s); see private logs')
    require(code == (101 if failures else 0), 'unexpected cargo exit for libtest results')
    return {n: seen[n][0] for n in names}


def seed_cache(root, cache):
    # Read-only, standard public crates.io sparse index + compressed archives only.
    # Never grant the child access to host cargo config, credentials, git remotes,
    # previous build products, registry/src, or the rest of the home directory.
    allow = []
    for kind in ('index', 'cache'):
        p = root / 'registry' / kind / 'index.crates.io-1949cf8c6b5b557f'
        if p.is_dir():
            require(p.resolve() == p, 'symlinked registry seed refused')
            dest = cache / 'registry' / kind / p.name
            dest.parent.mkdir(parents=True, exist_ok=True); dest.symlink_to(p, target_is_directory=True); allow.append(p)
    return allow


def arm(a, arm_name, base, changes, tests, spec, names):
    remove, paths, build, flags, args = spec
    free(a.out)
    with tempfile.TemporaryDirectory(prefix='work-', dir=a.attempt) as d:
        root = Path(d); src = root/'src'; src.mkdir()
        # Independent worktree + private index, no hooks or changes to input clone.
        git(src, 'init', '--quiet', '--template=')
        (src/'.git/objects/info/alternates').write_text(str(a.objects) + '\n')
        git(src, 'checkout', '--quiet', '--detach', base)
        require(git(src, 'rev-parse', 'HEAD') == base, 'checkout mismatch')
        if changes:
            git(src, 'apply', '--index', '--whitespace=nowarn', '-', input=changes)
        if paths:
            git(src, 'checkout', base, '--', *paths)
        for p in remove:
            f = src/p; require(f.parent.resolve() == f.parent, 'symlink in reset path'); f.unlink(missing_ok=True)
        git(src, 'apply', '--whitespace=nowarn', '-', input=tests)
        shutil.rmtree(src/'.git')   # No history, alternates or base objects visible to a build.
        if a.prepared_lock is not None and not (src/'Cargo.lock').exists():
            with (src/'Cargo.lock').open('xb') as f:
                f.write(a.prepared_lock)
        target, cache, home, tmp = [root / p for p in ('target', 'cargo', 'home', 'tmp')]
        writable = [target, cache, home, tmp]
        for path in writable:
            path.mkdir()
        # A fresh fixed target also supports repos which explicitly run target/debug/<bin>.
        (src/'target').symlink_to(target, target_is_directory=True)
        seed = seed_cache(a.seed, cache); sb = policy(src, writable, a.toolchain, seed, a.dev)
        bindir = vol(a.toolchain/'bin'); devbin = str(a.dev/'usr/bin')
        env = dict(SYSTEM_ENV, PATH=f'{bindir}:{devbin}:/usr/bin:/bin', HOME=vol(home), TMPDIR=vol(tmp),
                   SDKROOT=str(a.sdk), DEVELOPER_DIR=str(a.dev), CARGO_HOME='../cargo', CARGO_TARGET_DIR='../target',
                   RUSTC=bindir+'/rustc', RUSTDOC=bindir+'/rustdoc', CARGO_NET_OFFLINE='true', CARGO_TERM_COLOR='never',
                   CARGO_BUILD_JOBS='2', CARGO_INCREMENTAL='0', RUST_TEST_THREADS='1', RUSTFLAGS=flags,
                   CARGO_PROFILE_DEV_DEBUG='0', CARGO_PROFILE_TEST_DEBUG='0', OPENSSL_CONF='/dev/null', TZ='UTC')
        probe = ['/usr/bin/perl','-T','-MSocket','-MErrno=EPERM,EACCES','-e',PROBE,str(a.canary)]
        require(run(a, src, sb, env, probe, arm_name+'-isolation') == 0, 'sandbox read/network check failed')
        cargo = str(a.toolchain/'bin/cargo')
        # Some library workspaces do not track a lockfile. Let Cargo generate it
        # offline, permitting only that filename, then use --locked for the run.
        prelocked = (src/'Cargo.lock').is_file()
        if not prelocked:
            lock_sb = sb + '\n(allow file-write* (literal ' + json.dumps(str(src/'Cargo.lock')) + '))'
            require(run(a, src, lock_sb, env, [cargo,'generate-lockfile','--offline'],arm_name+'-lock') == 0,
                    f'{arm_name}: offline lockfile generation failed; see private lock log')
        lock_sha = sha(small(src/'Cargo.lock', 4*MIB))
        for verb in (['build', 'test'] if build else ['test']):
            cmd = [cargo, verb, '--offline', '--locked', *(args if verb == 'test' else [])]
            key = arm_name + '-' + verb; code = run(a, src, sb, env, cmd, key)
            if verb == 'build':
                require(code == 0, f'{key}: prebuild exit {code}'); continue
            err = (a.attempt/(key+'.stderr')).read_text(errors='replace')
            if not re.search(r'^\s*Running .+', err, re.M):
                hint = next((x[:240] for x in err.splitlines() if x.startswith('error:')), 'see private stderr')
                raise Invalid(f'{key}: no test executable ran (cargo exit {code}); {hint}')
            results = statuses((a.attempt/(key+'.stdout')).read_text(errors='replace'), names, code)
        return dict(patch_sha256=sha(changes), statuses=results, cargo_exit=code, generated_lock=not prelocked, lock_sha256=lock_sha,
                    resolved=all(s == 'ok' for s in results.values()))


def outside_git(path):
    return all(not (d/'.git').exists() and not ((d/'HEAD').is_file() and (d/'objects').is_dir())
               for d in (path, *path.parents))


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    for k in ('dataset', 'repo', 'out'):
        ap.add_argument('--'+k, required=True, type=Path)
    group = ap.add_mutually_exclusive_group(required=True)
    group.add_argument('--patch-dir', type=Path)
    group.add_argument('--controls-only', action='store_true', help='grade base, docs-only and reference; never report a solver outcome')
    ap.add_argument('--prepared-lock', type=Path, help='controller-staged dependency lock for workspaces not tracking Cargo.lock')
    ap.add_argument('--id', required=True); ap.add_argument('--toolchain', type=Path)
    ap.add_argument('--cargo-seed', type=Path, default=Path.home()/'.cargo'); a = ap.parse_args()
    os.umask(0o077)
    require(os.geteuid() != 0, 'refusing root')
    a.repo = a.repo.resolve(); a.out = a.out.resolve(); a.seed = a.cargo_seed.resolve()
    require(outside_git(a.out) and not a.out.is_relative_to(a.repo), '--out must be outside a repository')
    a.out.parent.mkdir(parents=True, exist_ok=True)
    # Only resume OUR incomplete directory, never adopt someone else's directory.
    try:
        a.out.mkdir(mode=0o700); created = True
    except FileExistsError:
        created = False
    require(a.out.is_dir() and a.out.stat().st_uid == os.getuid() and a.out.stat().st_mode & 0o077 == 0,
            '--out must be private (0700) and owned by the grader')
    if not created:
        require((a.out/'identity.json').is_file(), 'existing output is not an initialized grader run')
    lock = os.open(a.out/'lock', os.O_CREAT | os.O_RDWR | os.O_NOFOLLOW, 0o600)
    fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
    require(not (a.out/'result.json').exists(), 'completed result already exists; refusing stale reuse or overwrite')
    # Setup/input failures after claiming a fresh output still produce a result.
    a.attempt = Path(tempfile.mkdtemp(prefix='attempt-', dir=a.out)); result: dict = dict(instance_id=a.id,
        classification='ungradable', native=True, official=False, evidence=a.attempt.name, arms={})
    matched = created
    try:
        data = small(a.dataset, 8*MIB); submissions = {} if a.controls_only else {k:small(a.patch_dir/(k+'.patch'), 16*MIB) for k in ('B','C')}
        a.prepared_lock = small(a.prepared_lock, 4*MIB) if a.prepared_lock else None
        identity = dict(instance_id=a.id, dataset_sha256=sha(data), grader_sha256=sha(Path(__file__).read_bytes()),
                        scope='grading_controls_only' if a.controls_only else 'paired_repair', prepared_lock_sha256=sha(a.prepared_lock) if a.prepared_lock else None,
                        base_repo=str(a.repo), cargo_seed=str(a.seed), requested_toolchain=str(a.toolchain or 'rustup:stable'),
                        patch_sha256={k:sha(v) for k,v in submissions.items()})
        if created:
            atomic(a.out/'identity.json', identity)
        elif json.loads(small(a.out/'identity.json', MIB)) != identity:
            raise SystemExit('refusing resume: inputs or grader changed')
        matched = True
        result.update(identity); base, gold, tests, f2p, p2p, spec = read_task(a, data)
        result.update(base_commit=base, FAIL_TO_PASS=f2p, PASS_TO_PASS=p2p, test_patch_sha256=sha(tests),
                      cargo_args=spec[-1], rustflags=spec[-2], prebuild=spec[-3], platform=platform.platform(),
                      limits=dict(wall_seconds_per_command=TIME_LIMIT, free_disk_floor=RESERVE, cargo_jobs=2))
        require(sys.platform == 'darwin' and Path('/usr/bin/sandbox-exec').is_file(), 'requires Darwin sandbox-exec; no unsafe fallback')
        free(a.out)
        a.objects = Path(git(a.repo, 'rev-parse', '--path-format=absolute', '--git-path', 'objects')).resolve(strict=True)
        require('\n' not in str(a.objects), 'invalid object directory')
        if not a.toolchain:
            rustup = Path.home()/'.cargo/bin/rustup'
            c = trusted([rustup,'which','--toolchain','stable','cargo'], a.out,
                        env=dict(SYSTEM_ENV, RUSTUP_HOME=vol(Path.home()/'.rustup')))
            fd = os.open(c, os.O_RDONLY)
            try:
                a.toolchain = Path(os.fsdecode(fcntl.fcntl(fd, fcntl.F_GETPATH, bytes(1024)).split(b'\0')[0])).parent.parent
            finally:
                os.close(fd)
        a.toolchain = a.toolchain.resolve(strict=True)
        a.dev = Path(trusted(['/usr/bin/xcode-select','-p'], a.out)).resolve(strict=True)
        a.sdk = Path(trusted(['/usr/bin/xcrun','--show-sdk-path'], a.out)).resolve(strict=True)
        result.update(toolchain=dict(rustc=trusted([a.toolchain/'bin/rustc','-Vv'],a.out),
                      cargo=trusted([a.toolchain/'bin/cargo','-V'],a.out), sdk=a.sdk.name))
        a.nproc = len(trusted(['/bin/ps','-U',str(os.getuid()),'-o','pid='],a.out).splitlines()) + 128
        a.canary = a.attempt/'private-canary'; a.canary.write_text('private\n')
        docs = b'diff --git a/SWEEP-CONTROL.txt b/SWEEP-CONTROL.txt\nnew file mode 100644\n--- /dev/null\n+++ b/SWEEP-CONTROL.txt\n@@ -0,0 +1 @@\n+Documentation-only negative grading control.\n'
        for name, patch in [('base',b''),('wrong',docs),('reference',gold),*submissions.items()]:
            result['stage'] = name
            try:
                row = arm(a, name, base, patch, tests, spec, f2p+p2p)
            except (Invalid, OSError, ValueError, sp.SubprocessError) as e:
                row = dict(patch_sha256=sha(patch), resolved=None, reason=str(e))
                result['arms'][name] = row; atomic(a.attempt/(name+'.json'), row)
                if name not in submissions:
                    raise
                continue
            result['arms'][name] = row
            atomic(a.attempt/(name+'.json'), row)
            if name in ('base','wrong','reference'):
                expected = {n:'FAILED' if n in f2p and name != 'reference' else 'ok' for n in f2p+p2p}
                require(row['statuses'] == expected, name + ' control did not reproduce exact expected statuses')
        if a.controls_only:
            result['classification'] = 'controls_valid'
        else:
            b,c = (result['arms'][k]['resolved'] for k in ('B','C'))
            require(None not in (b,c), '; '.join(k+': '+result['arms'][k]['reason'] for k in ('B','C') if 'reason' in result['arms'][k]))
            result['classification'] = 'both' if b and c else 'B_only' if b else 'C_only' if c else 'neither'
        result['stage'] = 'complete'
    except (Invalid, OSError, ValueError, sp.SubprocessError, duckdb.Error) as e:
        if not matched:
            raise SystemExit('refusing resume: cannot verify original inputs') from e
        result['reason'] = str(e)
    atomic(a.out/'result.json', result)
    print(json.dumps(dict(instance_id=a.id, classification=result['classification'], result=str(a.out/'result.json'),
                          **({'reason':result['reason']} if 'reason' in result else {}))))


if __name__ == '__main__':
    def interrupt(sig, frame):
        raise SystemExit(128 + sig)
    signal.signal(signal.SIGTERM, interrupt)
    signal.signal(signal.SIGHUP, interrupt)
    try:
        main()
    except (Invalid, OSError) as e:
        sys.exit(str(e))
