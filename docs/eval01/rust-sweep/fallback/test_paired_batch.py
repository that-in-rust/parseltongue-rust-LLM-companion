"""Selection rules for the second pass. Fixture statuses here are not benchmark grades."""
import json
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import paired_batch as batch


class Selection(unittest.TestCase):
    def test_only_paired_git_setup_failures_are_candidates(self):
        with tempfile.TemporaryDirectory() as t:
            d = Path(t)
            self.assertFalse(batch.candidate(d))
            (d/'controls.json').write_text(json.dumps({'scope':'grading_controls_only','classification':'ungradable','stage':'base'}))
            root = d/'controls-evidence'/'attempt-example'; root.mkdir(parents=True)
            control = {'scope':'grading_controls_only','classification':'ungradable','stage':'base','prebuild':False,'evidence':root.name}
            (d/'controls.json').write_text(json.dumps(control))
            for arm in ('B','C'):
                (d/arm).mkdir(); (d/arm/'result.json').write_text(json.dumps({'status':'completed'})); (d/(arm+'.patch')).touch()
            (root/'base-test.stderr').write_text('some unrelated build failure')
            self.assertFalse(batch.candidate(d))
            (root/'base-test.stderr').write_text("can't checkout from 'https://github.com/salsa-rs/salsa.git': offline mode")
            self.assertTrue(batch.candidate(d))
            (d/'C/result.json').write_text(json.dumps({'status':'infra_error'}))
            self.assertFalse(batch.candidate(d))
            (d/'C/result.json').unlink()
            self.assertFalse(batch.candidate(d))


if __name__ == '__main__':
    unittest.main()
