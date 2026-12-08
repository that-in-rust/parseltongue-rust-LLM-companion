"""Run Demo01 in a fresh directory. Captures shell commands, stdout and raw evidence."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import time


def require(test, explanation):
    if not test:
        raise SystemExit(explanation)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--pt', default='parseltongue')
    p.add_argument('--parent', type=Path, help='short writable directory for scratch runs')
    args = p.parse_args()
    exe = shutil.which(args.pt)
    require(exe, 'Pass --pt /absolute/path/to/parseltongue')
    work = Path(tempfile.mkdtemp(prefix='d1-', dir=args.parent)).resolve()
    print('Run directory:', work, flush=True)
    pkg = Path(__file__).resolve().parent / 'one-slot'
    names = ['Cargo.toml', 'src/main.rs', 'src/worker.rs']
    src, ctrl = work / 'one-slot', work / 'control'
    for folder in (src, ctrl):
        for n in names:
            (folder / n).parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(pkg / n, folder / n)
    f = ctrl / 'src/worker.rs'
    text = f.read_text()
    marker = '        return "rejected";'
    require(text.count(marker) == 1, 'Expected exactly one early rejection')
    f.write_text(text.replace(marker, '        std::mem::forget(_ticket);\n' + marker))
    for n in ('r', 'c', 'raw', 'filters', 'bin'):
        (work / n).mkdir(mode=0o700)
    (work / 'bin/parseltongue').symlink_to(Path(exe).resolve())
    env = dict(os.environ, CARGO_NET_OFFLINE='true', CARGO_TARGET_DIR=str(work/'target'),
               CBM_RUNTIME_DIR=str(work/'r'), CBM_CACHE_DIR=str(work/'c'), CBM_WORKERS='2',
               PATH=str(work/'bin') + os.pathsep + os.environ['PATH'], DB=str(work/'one.duckdb'),
               RAW=str(work/'raw'), CONTROL=str(ctrl), FILTER=str(work/'filters'), BIN=str(work/'bin'))
    filters = {
        'trace': '.callers.groups[].rows[][0] as $caller | "caller: \\($caller) -> \\(.function)\\nrecorded outgoing calls: \\(.callees_total)"',
        'guard': '[.rows[] | select(.relation == "implicit_drop" and (.target | startswith("std::sync::MutexGuard<"))) | [.file,.line_columns[0],.relation,.target,.evidence_source]] | unique[] | "\\(.[0]):\\(.[1])  \\(.[2])\\n\\(.[3])  [\\(.[4])]"',
    }
    for key, body in filters.items():
        (work/'filters'/(key+'.jq')).write_text(body+'\n')
    events = {}
    def shell(key, cmd, *, cwd=src, extra=None):
        before = time.monotonic()
        r = subprocess.run(['/bin/bash','-euo','pipefail','-c',cmd],cwd=cwd,env=dict(env,**(extra or {})),text=True,capture_output=True)
        if r.returncode:
            raise SystemExit(f'{key} failed ({r.returncode}): {r.stderr.strip()}')
        events[key] = {'command': cmd, 'stdout':r.stdout.rstrip('\n'), 'elapsed_s':round(time.monotonic()-before,3)}
        return r.stdout
    def raw(name): return json.loads((work/'raw'/(name+'.json')).read_text())
    listing = shell('files', 'find . -type f | sort')
    require(listing.splitlines() == ['./'+n for n in names], 'Fixture must have exactly three inputs')
    shell('entry', 'nl -ba src/main.rs | tail -n 4')
    shell('worker', 'nl -ba src/worker.rs | tail -n 8')
    shell('versions', 'codebase-memory-mcp --version; parseltongue --version; rustc -V')
    shell('mcp_index','codebase-memory-mcp cli index_repository \\\n  --repo-path "$PWD" --mode full | tee "$RAW/mcp.json" | jq -r .status')
    require(raw('mcp')['status']=='indexed','MCP did not index this project')
    shell('scout','codebase-memory-mcp cli search_graph --project "$PWD" \\\n  --name-pattern "^run_job$" --format json > "$RAW/scout.json"')
    scout=raw('scout'); require(scout['total']==1 and not scout['has_more'], 'Expected unique worker')
    shell('trace','codebase-memory-mcp cli trace_path --project "$PWD" \\\n  --function-name run_job --direction both --depth 1 --format json \\\n  | tee "$RAW/trace.json" | jq -r -f "$FILTER/trace.jq"')
    require(any(r[0]=='main' for g in raw('trace')['callers']['groups'] for r in g['rows']), 'Expected main as caller')
    callees_total = raw('trace').get('callees_total')
    require(type(callees_total) is int and callees_total == 0, f'Expected zero recorded outgoing calls; got {callees_total!r}')
    shell('coverage','codebase-memory-mcp cli check_index_coverage --project "$PWD" --paths \'["src/main.rs","src/worker.rs"]\' --format json > "$RAW/coverage.json"')
    require(all(r['status']=='no_recorded_issue' for r in raw('coverage')['paths']), 'Inspect index coverage')
    shell('pt_index','parseltongue index --workspace . --output "$DB" \\\n  --target-dir "$CARGO_TARGET_DIR" | tee "$RAW/index.json" \\\n  | jq \'{targets_succeeded, targets_failed}\'')
    report=raw('index');require(report['targets_discovered']==report['targets_succeeded']==1 and not report['targets_failed'], 'No complete target; no verdict')
    shell('keys','"$BIN/parseltongue" search --dataset-file-path "$DB" --query run_job > "$RAW/keys.json"',extra={'PATH':'/nonexistent'})
    require('run_job' in raw('keys')['matches'], 'No MIR owner; do not substitute a guess')
    # PATH is cleared only for the query binary; tee/jq are host-side formatters.
    shell('guard','env PATH=/nonexistent "$BIN/parseltongue" callees \\\n  --dataset-file-path "$DB" --entity run_job \\\n  | tee "$RAW/edges.json" | jq -r -f "$FILTER/guard.jq"')
    guard=[r for r in raw('edges')['rows'] if r['relation']=='implicit_drop' and r['target'].startswith('std::sync::MutexGuard<')]
    require(guard and all(r['file']=='src/worker.rs' and r['line_columns'][0]==11 and r['evidence_source']=='rustc_mir' for r in guard), 'Unexpected guard evidence')
    ok=shell('good', 'cargo run --quiet --offline');require(ok.splitlines()==['First job: rejected','Next job:  accepted'], 'Baseline failed')
    shell('edit','grep -nF forget "$CONTROL/src/worker.rs"')
    bad=shell('bad','cargo run --quiet --offline --manifest-path "$CONTROL/Cargo.toml"',extra={'CARGO_TARGET_DIR':str(work/'control-target')});require(bad.splitlines()==['First job: rejected','Next job:  busy'], 'Negative control failed')
    record={'versions':events['versions']['stdout'].splitlines(), 'inputs':{n:hashlib.sha256((pkg/n).read_bytes()).hexdigest() for n in names},'events':events}
    (work/'receipt.json').write_text(json.dumps(record,indent=2)+'\n')
    for key in ('files','trace','pt_index','guard','good','edit','bad'):
        print('\n$ '+events[key]['command']+'\n'+events[key]['stdout'])


if __name__ == '__main__':
    main()
