"""Step 15: spatial story exclusivity (no legacy abstract hits on the Oc entity), source reward mapping,
story enemy data honesty. Written BEFORE the implementation (RED first)."""
import unittest
from ordr import world as W, portals as P, episode as ep
from ordr.rules import Difficulty
from tests.test_spatial_story import senv, h06d, live, put_story, OC_C


class Exclusive(unittest.TestCase):
    def test_mode_recorded(self):
        e = senv(); self.assertEqual(e.spatial_story_mode, 'exclusive')

    def test_natural_entry_only_spatial_hits(self):
        e = senv(); u = h06d(e)[0]
        e.step(f'move:{u.uid}:entry'); e.step('advance')
        self.assertGreater(live(e).story_damage, 0.0)
        self.assertTrue(e.story_attrib and all(x[0] == u.uid and x[1] == 'spatial' and x[3] == 'exclusive' for x in e.story_attrib))
        self.assertEqual(e.story_counters['legacy_abstract'], 0)

    def test_no_story_units_no_story_damage(self):
        e = senv(); h06d(e); e.story_travel = 1e9      # legacy gate would open; exclusive mode ignores it
        e.step('advance'); e.step('advance')
        self.assertEqual(live(e).story_damage, 0.0); self.assertEqual(e.story_counters['legacy_abstract'], 0)

    def test_invalid_move_no_state_or_rng_change(self):
        e = senv(); h06d(e); st = e.rng.getstate(); g = dict(e.res)
        self.assertFalse(e.step('move:99999:entry')[3]['accepted'])   # env convention: rejected, not raised
        self.assertEqual(e.rng.getstate(), st); self.assertEqual(dict(e.res), g)


class Reward(unittest.TestCase):
    def kill(self, n_units):
        e = senv(); us = h06d(e, n_units)
        for u in us:
            put_story(e, u, P.rect_center(P.STORY_PADS[0]))
        e.story_hp, e.story_arm = 1.0, ep.story_stats(0, Difficulty.EASY)[1]   # TEST FIXTURE HP (not a natural clear)
        g0, s0, p0 = e.res['gold'], e.select_wisps, e.pending_wisps
        e.step('advance'); L = live(e)
        return e, L, g0, s0, p0

    def test_stage1_source_mapping(self):
        e, L, g0, s0, p0 = self.kill(1)
        self.assertEqual(L.story_done[0][0], 0); self.assertEqual(L.story_k, 1)
        # L7F :71399-71401 (+180 all CO, XEt 3 e018), n7F :71338 (yEt 1 each CO), MVP CuF 500 + yEt 1 (:71408-71409)
        self.assertEqual(L.story_rewards['gold'], 680); self.assertEqual(L.story_rewards['select_wisps'], 3)
        self.assertEqual(L.story_rewards['random_wisps'], 2)
        self.assertEqual(L.story_rewards['all_player_yEt'], 1); self.assertEqual(L.story_rewards['mvp'], 'P0')

    def test_multi_unit_same_tick_kills_once(self):
        e, L, *_ = self.kill(3)
        self.assertEqual(len(L.story_done), 1); self.assertEqual(L.story_k, 1); self.assertEqual(L.story_rewards['gold'], 680)

    def test_reward_source_metadata(self):
        r = W.STORY_REWARD_SOURCE
        self.assertEqual(r['all_player_yEt_stages'], {0: 71407, 1: 63957, 2: 17800})
        self.assertIn('MY=0', r['mvp'])


class EnemyData(unittest.TestCase):
    def test_base_ids_and_unknowns(self):
        d = W.STORY_ENEMY_DATA
        self.assertEqual(d['n000']['base'], 'nfgo'); self.assertEqual(d['n002']['base'], 'nfgo')
        self.assertIn('unknown', d['attack_and_move'])
        self.assertEqual(d['A04Q']['base'], 'Aegr'); self.assertAlmostEqual(d['A04Q']['Def5'][1], 0.75, 5)
        self.assertEqual(d['A904']['base'], 'AId1'); self.assertEqual(d['Rv_init'], (21, 641))
        self.assertIn('not ground truth', d['hp_armor_contract'])
        self.assertNotIn('enemy_attack', W.STORY_SOURCE)  # Step 14's "no counter-damage" claim retracted


if __name__ == '__main__':
    unittest.main()
