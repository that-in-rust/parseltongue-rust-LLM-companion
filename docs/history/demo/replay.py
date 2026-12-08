"""Replay the shutdown review with installed tools; not a Parseltongue command."""
import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile


def run(args, env=None):
    return subprocess.check_output(args, text=True, env=env).strip()


def require(ok, message):
    if not ok:
        raise SystemExit(message)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--pt', default='parseltongue', help='released v1.9.0 executable')
    parser.add_argument('--work-parent', type=Path, help='parent for a fresh, retained run')
    args = parser.parse_args()
    pt = shutil.which(args.pt)
    require(pt, 'Parseltongue not found; pass --pt /path/to/parseltongue')
    pt = str(Path(pt).resolve())
    cbm = 'codebase-memory-mcp'
    tools = [run([pt, '--version']), run([cbm, '--version']), run(['rustc', '-V'])]
    repo = run(['git', '-C', str(Path(__file__).resolve().parent), 'rev-parse', '--show-toplevel'])
    work = Path(tempfile.mkdtemp(prefix='pt-demo-', dir=args.work_parent)).resolve()
    print('Run directory:', work, flush=True)
    # Extract only tracked data, even if someone built in the fixture directory.
    archive = work / 'fixture.tar'
    with archive.open('wb') as writer:
        subprocess.run(['git', '-C', str(repo), 'archive', 'HEAD:test-fixtures/fixture-3/mini-redis'], stdout=writer, check=True)
    src = work / 'mini-redis'
    src.mkdir()
    subprocess.run(['tar', '-xf', str(archive), '-C', str(src)], check=True)
    archive.unlink()
    cfg = os.environ.copy()
    cfg['CBM_RUNTIME_DIR'] = str(work / 'r')
    cfg['CBM_CACHE_DIR'] = str(work / 'c')
    for key in ('CBM_RUNTIME_DIR', 'CBM_CACHE_DIR'):
        Path(cfg[key]).mkdir(mode=0o700)
    def save(name, cmd, env=None):
        obj = json.loads(run(cmd, env))
        (work / (name + '.json')).write_text(json.dumps(obj, indent=2) + '\n')
        return obj
    def scout(name, op, *flags):
        return save(name, [cbm, 'cli', op, '--project', str(src), *flags, '--format', 'json'], cfg)
    save('cbm-index', [cbm, 'cli', 'index_repository', '--repo-path', str(src), '--mode', 'full'], cfg)
    graph = scout('scout', 'search_graph', '--name-pattern', '^shutdown_purge_task$')
    require(graph['total'] == 1 and not graph['has_more'], 'Cannot choose a unique shutdown method')
    group = graph['groups'][0]
    key = group['qn_prefix'] + '.' + group['rows'][0][0]
    trace = scout('trace', 'trace_path', '--function-name', key, '--direction', 'both', '--depth', '1', '--include-evidence', 'true')
    scout('snippet', 'get_code_snippet', '--qualified-name', key)
    coverage = scout('coverage', 'check_index_coverage', '--paths', '["src/db.rs"]')
    require(coverage['paths'][0]['status'] == 'no_recorded_issue', 'Check MCP coverage before using this fixture')
    db = str(work / 'graph.duckdb')
    idx = save('index', [pt, 'index', '--workspace', str(src), '--target-dir', str(work / 'target'), '--output', db])
    require(idx['targets_discovered'] == idx['targets_succeeded'] == 3 and not idx['targets_failed'], 'Incomplete build: no verdict')
    offline = dict(os.environ, PATH='/nonexistent')
    def query(name, op, *flags):
        return save(name, [pt, op, '--dataset-file-path', db, *flags], offline)
    keys = query('keys', 'search', '--query', 'shutdown_purge_task')['matches']
    owners = [k for k in keys if k.startswith('mini_redis[') and k.endswith('::shutdown_purge_task')]
    require(len(owners) == 1, 'Ambiguous compiler owner: no verdict')
    card = query('impact', 'impact', '--entity', owners[0])
    def selected(direction, line, tail):
        hits = [r for r in card[direction] if r['file'] == 'src/db.rs' and r['line_columns'][0] == line and r['target'].endswith(tail) and r['evidence_source'] == 'rustc_thir' and r['build_config_key'] == 'default:mini-redis:lib']
        require(len(hits) == 1, 'Expected one compiler witness at src/db.rs:' + str(line))
        return hits[0]
    entry = selected('incoming', 116, '::shutdown_purge_task')
    drop = selected('outgoing', 282, '::mem::drop')
    wake = selected('outgoing', 283, '::notify_one')
    def neighbors(direction):
        return [{'symbol': g['qn_prefix'].rsplit('.', 1)[-1] + '::' + r[0], 'strategy': r[2], 'confidence': r[3]} for g in trace[direction]['groups'] for r in g['rows']]
    inbound, outbound = neighbors('callers'), neighbors('callees')
    require(any(r['symbol'] == 'DbDropGuard::drop' for r in inbound), 'MCP caller differs; inspect current trace')
    lines = (src / 'src/db.rs').read_text().splitlines()
    receipt = {'tools': tools, 'method': group['rows'][0][:3], 'file': group['file'], 'mcp_in': inbound, 'mcp_out': outbound, 'source': {str(n): lines[n-1].strip() for n in (116,276,277,282,283)}, 'entry': entry, 'drop': drop, 'wake': wake, 'built': idx['targets_succeeded'], 'discovered': idx['targets_discovered']}
    (work / 'receipt.json').write_text(json.dumps(receipt, indent=2) + '\n')
    print(*tools, sep=' | ')
    print('MCP caller:', inbound, '\nMCP outgoing candidates:', outbound)
    for row in (entry, drop, wake):
        print('{}:{}  {}  [{}]'.format(row['file'], row['line_columns'][0], row['target'], row['evidence_source']))
    print('Keep the explicit guard drop before the notification. Scheduling and contention were not measured.')


if __name__ == '__main__':
    main()
