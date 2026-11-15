"""Step 16: source-verified story rewards for all 14 stages in spatial exclusive mode (RED first for integration)."""
import unittest
from ordr import story_rewards as SR, portals as P, episode as ep
from ordr.rules import Difficulty
from tests.test_spatial_story import senv, h06d, live, put_story


def kill_stage(k, n_units=1, seed=1000, prior_pct=None, mode='event'):
    e = senv(seed, mode=mode); us = h06d(e, n_units)
    for u in us:
        put_story(e, u, P.rect_center(P.STORY_PADS[0]))
    e.story_k = k; e.story_hp, e.story_arm = 1.0, ep.story_stats(k, Difficulty.EASY)[1]  # TEST FIXTURE stage/HP
    if prior_pct is not None:  # TEST FIXTURE: credit already dealt by P0 this stage (b7F wY) as % of max life
        e.story_stage_dmg0 = e.story_damage - prior_pct / 100.0 * ep.story_stats(k, Difficulty.EASY)[0]
    snap = dict(gold=e.res['gold'], wood=e.res['wood'], sw=e.select_wisps, pw=e.pending_wisps, t=e.h0aw_tickets, n=len(e.army),
                cds=[(u.uid, u.cd) for u in us])
    e.step('advance')
    return e, live(e), snap, us


class Pure(unittest.TestCase):
    def test_threshold_table(self):
        self.assertEqual([SR.threshold_sm(n) for n in (1, 2, 3, 4)], [20, 30, 25, 20])

    def test_threshold_edges(self):
        self.assertFalse(SR.threshold_met(19.999, 20)); self.assertTrue(SR.threshold_met(20.0, 20)); self.assertTrue(SR.threshold_met(20.1, 20))
        self.assertIsNone(SR.contribution_pct(5.0, 0.0)); self.assertFalse(SR.threshold_met(None, 20))

    def test_credit_clamp_overkill(self):
        self.assertEqual(SR.credit_damage(90.0, 50.0, 100.0), 10.0); self.assertEqual(SR.credit_damage(100.0, 5.0, 100.0), 0.0)

    def test_mvp_tie_and_zero(self):
        self.assertEqual(SR.mvp_index([(0, 5.0), (1, 5.0)]), 1)
        self.assertEqual(SR.mvp_index([(0, 0.0)]), 0)

    def test_table_complete(self):
        self.assertEqual([s['raw'] for s in SR.STAGES], [x[0] for x in ep.STORY])


class Integration(unittest.TestCase):
    def test_stage4_threshold_yet_and_no_misplaced_item(self):
        e, L, s, us = kill_stage(3, prior_pct=25.0)
        self.assertEqual(L.story_k, 4)
        self.assertEqual(L.story_rewards['gold'], 2000 + 3000); self.assertEqual(L.story_rewards['wood'], 1)
        self.assertEqual(L.story_rewards['random_wisps'], 2)            # MVP yEt 1 + t5F yEt 1 (P0 100% >= 20)
        self.assertEqual(L.story_rewards['threshold'], ('yEt', True, 20))
        self.assertNotIn('AI02', getattr(e, 'items', {}) or {})          # legacy granted AI02 at stage 4; source: gtQ (stage 8)

    def test_stage4_below_threshold_no_bonus(self):
        e, L, s, us = kill_stage(3)          # HP-1 fixture: only one hit credited -> far below 20%
        self.assertEqual(L.story_rewards['threshold'][1], False); self.assertEqual(L.story_rewards['random_wisps'], 1)
        self.assertEqual(L.story_rewards['mvp'], 'P0')

    def test_stage7_wood_threshold_and_unmodelled(self):
        e, L, s, us = kill_stage(6, prior_pct=20.0)   # equality passes (>=)
        self.assertEqual(L.story_rewards['gold'], 6000); self.assertEqual(L.story_rewards['wood'], 4 + 1)
        self.assertEqual(L.story_rewards['select_wisps'], 1 + 2)   # mvp e018 + cited e019 x2 (:23817)
        self.assertNotIn('e019 x2 :23817', L.story_rewards['unmodelled'])

    def test_stage9_ticket(self):
        e, L, s, us = kill_stage(8)
        self.assertEqual(e.h0aw_tickets, min(ep.H0AW_CAP, s['t'] + 1))
        self.assertEqual(L.story_rewards['select_wisps'], 1 + 1)

    def test_stage14_last(self):
        e, L, s, us = kill_stage(13, prior_pct=50.0)
        self.assertEqual(L.story_k, 14); self.assertEqual(L.story_rewards['gold'], 5000); self.assertEqual(L.story_rewards['random_wisps'], 1)

    def test_multi_unit_overkill_once_uid_cd_kept(self):
        e, L, s, us = kill_stage(9, n_units=3)
        self.assertEqual(len(L.story_done), 1); self.assertEqual(L.story_rewards['gold'], 10000)
        self.assertEqual([(u.uid, u.cd) for u in us], s['cds']); self.assertTrue(all(u in e.army for u in us))

    def test_round_split_identity(self):
        a = kill_stage(4, prior_pct=30.0)[1].story_rewards
        b = kill_stage(4, prior_pct=30.0, mode='round')[1].story_rewards
        self.assertEqual(a['gold'], 3000 + 5000)
        for k in ('gold', 'wood', 'select_wisps', 'random_wisps', 'threshold', 'mvp'):
            self.assertEqual(a[k], b[k])


if __name__ == '__main__':
    unittest.main()
