"""Step37 item 3: the map story runs in the autonomous env on every difficulty; the round-35 forced loss on hard+.
Source: ORDR_S2_2.331[R] war3map-recovered.j - r7F :68388 (stage 0 at game start), u7F :71420-:71425 (kill -> next
stage), o0o :62253-:62300 (rv<=9/11/12/13 on Lp 3/4/5/6 -> Xlo every player), gtQ :15285 (n008 pays e019 x3),
DUt :4734 + dxF :49768 / BjF :7150 / ikF :55269 (story e016/e017/e019 are held units)."""
import unittest

from ordr import autonomous_rl as ARL, episode as ep, eval_preflight as EP, story_rewards as SR, portals as P, world as W
from ordr.fidelity import FidelityConfig
from ordr.rules import Difficulty

OC_C = P.rect_center(P.OC_RECT)


def at_round(diff, r, story_k, seed=2001):
    e = ARL.make_env(seed, diff)
    e.r = r; e.story_k = story_k
    e.deaths = 10 ** 6  # isolate the story rule from lane losses (test seam on a scalar only)
    return e


def finish_round(e, limit=2000):
    """Step38: production make_env is event mode; one decision 'advance' is <= DECISION_INTERVAL, so play to the round end."""
    r0, n = e.r, 0
    while not e.terminated and e.r == r0 and n < limit:
        e.step('advance'); n += 1
    return n


class Production(unittest.TestCase):
    def test_make_env_simulates_story_on_every_difficulty(self):
        for d in Difficulty:
            if d not in ep.END_ROUND:
                continue
            with self.subTest(d=d):
                e = ARL.make_env(2000, d)
                self.assertTrue(e.story_enabled)
                self.assertEqual(e.spatial, W.GROUND_GRID_MODE)
                self.assertEqual(e.config.story_track, ARL.AUTONOMOUS_STORY_TRACK)
                self.assertEqual(e.observe()['story_stage'], 0)
                self.assertEqual(e.observe()['story_hp_frac'], 1.0)

    def test_story_cannot_be_switched_off_for_autonomous(self):
        cfg = ARL.autonomous_config(FidelityConfig(story_track='off'))
        self.assertEqual(cfg.story_track, ARL.AUTONOMOUS_STORY_TRACK)
        self.assertEqual(cfg.wisp_track, 'held')

    def test_preflight_probe_uses_the_story_reset(self):
        self.assertEqual(EP._probe_production_reset(Difficulty.HARD), [])

    def test_compat_default_still_off(self):
        self.assertEqual(FidelityConfig().story_track, 'off')


class Deadline(unittest.TestCase):
    def test_hard_plus_thresholds_match_source(self):
        self.assertEqual(ep.STORY_DEADLINE, {Difficulty.HARD: 9, Difficulty.HELL: 11, Difficulty.GOD: 12, Difficulty.NIGHTMARE: 13})

    def test_round35_forced_loss_below_threshold(self):
        for d, need in ep.STORY_DEADLINE.items():
            with self.subTest(d=d):
                e = at_round(d, 35, need - 1)
                finish_round(e)
                self.assertTrue(e.lost)
                e = at_round(d, 35, need)
                finish_round(e)
                self.assertFalse(e.lost)

    def test_no_deadline_on_easy_normal(self):
        for d in (Difficulty.EASY, Difficulty.NORMAL):
            with self.subTest(d=d):
                e = at_round(d, 35, 0)
                finish_round(e)
                self.assertFalse(e.lost)

    def test_deadline_only_at_round_35(self):
        e = at_round(Difficulty.HARD, 34, 0)
        finish_round(e)
        self.assertFalse(e.lost)


class Rewards(unittest.TestCase):
    def test_n008_pays_e019_x3(self):
        st = next(s for s in SR.STAGES if s['raw'] == 'n008')
        self.assertEqual(st['all'].get('e019'), 3)
        self.assertNotIn('e019 x3 :15285 outside the n008 body', st.get('unmodelled', ()))

    def test_story_e016_e017_are_held_in_autonomous(self):
        e = ARL.make_env(2002, Difficulty.EASY)
        e.story_k = 3; e.story_hp = 1.0; e.story_arm = 0.0  # n004 v5F: all e017 1 + e016 2
        u = e.army[0]
        e.world.set_known(u.uid, OC_C, 'TEST FIXTURE story position', state='known_fixture', order='stop', in_story=True)
        n_army = len(e.army)
        finish_round(e)
        self.assertGreaterEqual(e.story_k, 4)
        self.assertEqual(e.held_e016, 2)
        self.assertEqual(e.held_e017, 1)
        self.assertEqual(len([a for a in e.army if a.raw in ep.pool('oS')]), 0)
        self.assertLessEqual(len(e.army), n_army + 1)  # no instant oS/KE units (+1 at most for unrelated round grants)

    def test_open_e016_places_oS_at_start(self):
        e = ARL.make_env(2003, Difficulty.EASY)
        e.held_e016 = 1
        self.assertEqual(e.mask()['open_e016'], 'allowed')
        before = {a.uid for a in e.army}
        e.step('open_e016')
        self.assertEqual(e.held_e016, 0)
        new = [a for a in e.army if a.uid not in before]
        self.assertEqual(len(new), 1)
        self.assertIn(new[0].raw, ep.pool('oS'))
        pos = e.world.position(new[0].uid)
        self.assertEqual(pos['xy'], W.start_locations()[0]['xy'])
        self.assertEqual(e.mask()['open_e016'], 'unavailable')


if __name__ == '__main__':
    unittest.main()
