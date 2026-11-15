"""Step34: preflight is difficulty-aware and the resolved rng blocker carries labelled engine-external evidence."""
import unittest
from pathlib import Path
from unittest.mock import patch

from ordr import eval_preflight as EP
from ordr.rules import Difficulty

ROOT = Path(__file__).resolve().parents[1]
QUEST = 'quest: Q005'


class Scope(unittest.TestCase):
    def test_easy_and_normal_are_not_blocked_by_q005(self):
        for d in (Difficulty.EASY, Difficulty.NORMAL):
            with self.subTest(d=d):
                self.assertEqual(EP.blockers_for(d), ())
                # step35 added an action-family condition; it is isolated here so this test still pins Q005 scope only
                with patch.object(EP, '_probe_production_reset', return_value=[]), \
                     patch.object(EP, 'family_gaps_for', return_value=[]):
                    self.assertIsNone(EP.require_eval_ready('unit', 'train', difficulty=d))

    def test_isekai_off_runs_are_not_blocked_by_q005(self):
        # step37: the blocker is keyed to dx (isekai mode), :5180 / :17827 / ISF :15993
        for d in Difficulty:
            with self.subTest(d=d):
                self.assertEqual(EP.blockers_for(d, 'off'), ())

    def test_isekai_runs_stay_blocked_by_q005(self):
        for d in (Difficulty.HELL, Difficulty.GOD, Difficulty.NIGHTMARE):
            with self.subTest(d=d):
                self.assertTrue(EP.blockers_for(d, 'isekai')[0].startswith(QUEST))
                with patch.object(EP, '_probe_production_reset', return_value=[]):
                    with self.assertRaises(EP.PreflightRefused) as cm:
                        EP.require_eval_ready('unit', 'eval', difficulty=d, mode='isekai')
                self.assertIn(QUEST, str(cm.exception))

    def test_undeclared_difficulty_is_strict(self):
        self.assertEqual(EP.blockers_for(None), EP.FIDELITY_BLOCKERS)
        with patch.object(EP, '_probe_production_reset', return_value=[]):
            with self.assertRaises(EP.PreflightRefused):
                EP.require_eval_ready('unit', 'train')

    def test_probe_failure_still_blocks_easy(self):
        with patch.object(EP, '_probe_production_reset', return_value=['1000: probe']):
            with self.assertRaises(EP.PreflightRefused) as cm:
                EP.require_eval_ready('unit', 'train', difficulty=Difficulty.EASY)
        self.assertIn('production autonomous reset blocked', str(cm.exception))

    def test_scope_rests_on_cited_lines(self):
        lines = (ROOT / 'waves/ordr-2331-rules/unpack/war3map-recovered.j').read_text(
            encoding='utf-8', errors='replace').split('\n')
        self.assertEqual(lines[15993 - 1].strip(), 'function ISF takes nothing returns nothing')
        self.assertEqual(lines[15994 - 1].strip(), 'local player aCF=Player(7)')
        self.assertEqual(lines[17827 - 1].strip(), 'if Lp<4 then')
        self.assertEqual(int(Difficulty.HELL), 4)
        self.assertEqual(EP.QUEST_BLOCKER_MODES, ('isekai',))
        self.assertEqual(lines[5180 - 1].strip(), 'set dx=true')

    def test_gated_entries_declare_difficulty_only_on_the_autonomous_path(self):
        # Step35: learn_smoke / policy_driver / eval_easy / eval_normal now run ordr.autonomous_rl (autonomous profile,
        # learned policy, env terminal reward) and declare their difficulty. aux_train trains on a trainer-side
        # auxiliary score (reward shaping), so it must never declare one and stays refused by the strict reading.
        for rel in ('ordr/learn_smoke.py', 'ordr/policy_driver.py', 'scripts/eval_easy.py', 'scripts/eval_normal.py',
                    'ordr/aux_train.py'):
            src = (ROOT / rel).read_text(encoding='utf-8-sig')
            call = src[src.index('require_eval_ready('):].split('\n', 1)[0]
            with self.subTest(rel=rel):
                if rel == 'ordr/aux_train.py':
                    self.assertNotIn('difficulty', call)
                else:
                    self.assertIn('difficulty=', call)


class EngineExternalEvidence(unittest.TestCase):
    KEYS = ('engine-external:jassdoc-random', 'engine-external:wc3c-unitpools', 'engine-external:hive-random',
            'engine-external:blizzard-j-modulointeger', 'engine-external:jassdoc-order-ids')

    def test_every_source_has_url_and_statements(self):
        self.assertEqual(sorted(EP.ENGINE_EXTERNAL_EVIDENCE), sorted(self.KEYS))
        for k in self.KEYS:
            e = EP.ENGINE_EXTERNAL_EVIDENCE[k]
            self.assertTrue(e['url'] and e['states'], k)

    def test_resolved_rng_points_at_existing_sources(self):
        (r,) = EP.RESOLVED_BLOCKERS
        self.assertEqual(r['id'], 'rng')
        for k in r['evidence']:
            self.assertIn(k, EP.ENGINE_EXTERNAL_EVIDENCE)
            self.assertTrue(k.startswith('engine-external:'))

    def test_doc_lists_every_url(self):
        doc = (ROOT / 'docs/engine-external-evidence.md').read_text(encoding='utf-8-sig')
        for url in ('https://github.com/lep/jassdoc/blob/master/common.j', 'https://wc3c.hiveworkshop.com/showthread.php?t=97706',
                    'https://www.hiveworkshop.com/threads/random.286109/', 'Blizzard.j'):
            self.assertIn(url, doc)
        for k in self.KEYS:
            self.assertIn(k, doc)

    def test_map_never_defines_modulointeger(self):
        j = (ROOT / 'waves/ordr-2331-rules/unpack/war3map-recovered.j').read_text(encoding='utf-8', errors='replace')
        self.assertNotIn('function ModuloInteger', j)
        self.assertEqual(sum(1 for l in j.split('\n') if 'ModuloInteger' in l), 46)  # 46 lines, 47 calls


class DistributionModel(unittest.TestCase):
    """The env draws each PlaceRandomUnit pool as an independent uniform pick over the full add-order list."""

    def test_pool_lists_match_the_script_adds(self):
        import re
        from ordr import episode as ep
        src = (ROOT / 'waves/ordr-2331-rules/unpack/war3map-recovered.j').read_text(encoding='utf-8', errors='replace')
        for name in ('KE', 'JU', 'nU', 'kU', 'EU', 'CU', 'UU', 'oS'):
            adds = [bytes.fromhex(h).decode() for h in re.findall(r'UnitPoolAddUnitType\(' + name + r',\$(\w{8}),1\.\)', src)]
            with self.subTest(pool=name):
                self.assertEqual(ep.pool(name), adds)
                self.assertEqual(len(adds), len(set(adds)))

    def test_draw_does_not_consume_the_pool(self):
        import random
        from ordr import episode as ep
        before = list(ep.pool('JU'))
        rng = random.Random(1)
        picks = [ep.mid_gamble(rng) for _ in range(200)] if hasattr(ep, 'mid_gamble') else []
        self.assertEqual(ep.pool('JU'), before)
        self.assertTrue(picks)


if __name__ == '__main__':
    unittest.main()
