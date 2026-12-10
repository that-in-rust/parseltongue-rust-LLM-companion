"""Local, offline adapter contracts (not benchmark tests)."""
import importlib.util
from pathlib import Path
import sys
import tempfile
import unittest

sys.dont_write_bytecode = True
HERE = Path(__file__).resolve().parent
SCRATCH = Path.home()/'.hermes/cache/scratch'


class Adapter(unittest.TestCase):
    def load(self):
        path = HERE/'native_git.py'
        self.assertTrue(path.is_file(), 'no separate offline Git seed adapter')
        spec = importlib.util.spec_from_file_location('adapter', path)
        assert spec is not None and spec.loader is not None
        m = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(m)
        return m

    def test_pinned_tree_only(self):
        m = self.load()
        src = 'git+https://github.com/nushell/reedline?branch=main#a580ea56d4e5a889468b2969d2a1534379504ab6'
        with tempfile.TemporaryDirectory(dir=SCRATCH) as tmp:
            db = Path(tmp)/'db'
            receipt = m.make_db(src, db)
            self.assertEqual(receipt['commit'], src.split('#')[1])
            self.assertEqual(m.git(db, 'rev-list', '--all').decode().splitlines(), [receipt['commit']])
            self.assertEqual(m.git(db, 'remote').strip(), b'')
            self.assertFalse((db/'objects/info/alternates').exists())
            self.assertFalse((db/'hooks').exists())
            entries = m.git(db,'cat-file','--batch-all-objects','--batch-check=%(objecttype)').splitlines()
            self.assertEqual(entries.count(b'commit'), 1)
            self.assertGreater(entries.count(b'blob'), 1)
            self.assertFalse(any(p.is_symlink() or (p.is_file() and p.stat().st_nlink != 1) for p in db.rglob('*')))

    def test_isolated_arm_reads_copy_not_host_or_staging(self):
        import shutil
        import subprocess
        m = self.load()
        g = m.primary()
        with tempfile.TemporaryDirectory(dir=SCRATCH) as t:
            root = Path(t)
            src, cache = root/'src',root/'cargo'
            src.mkdir(); cache.mkdir()
            (src/'Cargo.toml').write_text('[workspace]\n')
            name = m.SOURCES[m.SALSA][0]
            staged = root/'staged'
            m.make_db(m.SALSA,staged)
            clone = cache/'git/db'/name
            shutil.copytree(staged,clone,copy_function=shutil.copyfile)
            host = Path.home()/'.cargo/git/db'/name/'HEAD'  # public repo HEAD, not a secret
            self.assertTrue(host.is_file())
            dev = Path(g.trusted(['/usr/bin/xcode-select','-p'],root)).resolve()
            profile = g.policy(src,[cache],m.TOOL,g.seed_cache(Path.home()/'.cargo',cache),dev)
            # Original TCP + private-read probes, plus checking the copy is readable
            # and staging cannot be written. Only harmless, existing sentinel files.
            probe = g.PROBE + '''
                open(my $good,'<',$ARGV[1]) or die 'missing arm seed';
                open(my $write,'>>','../staged/HEAD') and die 'writable outer sentinel';
                die 'wrong write denial' unless $! == EPERM || $! == EACCES;'''
            for forbidden in (staged/'HEAD',host):
                p = subprocess.run(['/usr/bin/sandbox-exec','-p',profile,'/usr/bin/perl','-T','-MSocket',
                                    '-MErrno=EPERM,EACCES','-e',probe,str(forbidden),str(clone/'HEAD')],
                                   cwd=src,env=g.SYSTEM_ENV,capture_output=True,timeout=10)
                self.assertEqual(p.returncode,0,p.stderr)
                self.assertIn(b'private file and local TCP denied',p.stdout)

    def test_all_staged_public_pins(self):
        m = self.load()
        with tempfile.TemporaryDirectory(dir=SCRATCH) as t:
            for idx,src in enumerate(sorted(m.SOURCES)):
                with self.subTest(src=src):
                    result = m.make_db(src,Path(t)/str(idx))
                    self.assertEqual(result['tree'],m.SOURCES[src][1])
                    self.assertGreater(result['objects'],1)

    def test_reject_unknown_source_or_revision(self):
        m = self.load()
        invalid = ['git+file:///host/private#'+'a'*40, 'git+https://github.com/nushell/reedline?branch=main#'+'a'*40]
        for src in invalid:
            with self.assertRaises(ValueError):
                m.make_db(src, Path('/nonexistent'))


if __name__ == '__main__':
    unittest.main()
