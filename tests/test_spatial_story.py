"""Step 14: Oc story combat for units that physically entered via the portal (spatial mode, story track on).
Written BEFORE the implementation (RED first). Source: ORDR_S2_2.331[R] war3map-recovered.j."""
import math, unittest
from test_wildcard_autonomy import TestArithmeticRoll  # step 28 test arithmetic fixture
from ordr import world as W, portals as P, episode as ep
from ordr.env import EpisodeEnv
from ordr.fidelity import FidelityConfig
from ordr.rules import Difficulty

CFG = FidelityConfig(wisp_track='held', story_track='cited-route')
OC_C = P.rect_center(P.OC_RECT)


def senv(seed=1000, mode='event'):
    e = EpisodeEnv(); e.reset(seed, Difficulty.EASY, config=CFG, control_mode='policy', profile='autonomous', step_mode=mode, spatial=W.GROUND_GRID_MODE, roll_state=TestArithmeticRoll(seed))
    return e



def _oi(e, *targets):
    """Script the shared OI so consecutive Mto(1,100) calls yield the requested roll values."""
    seq = [int((t - 0.5) / 100 * 0x7FFFFFFF) for t in targets]
    e.yto_state = type('O', (), {'seed': 0, 'step': lambda self: seq.pop(0) if seq else 0})()
    return e

def h06d(e, n=1):
    e.observe(); before = {id(a) for a in e.army}
    # step38: the starting wisps now have traced aPt positions too, so only the units these gambles created are returned
    e.res['gold'] = 10 ** 6; e.res['wood'] = 50
    for _ in range(n):
        _oi(e, 50, 50, 99)   # YnF :33800: >30, >4, >50 -> CU branch
        e.step('gamble_h06D')
    e.observe()
    return [a for a in e.army if id(a) not in before and e.world.position(a.uid)['state'] != 'unknown']


def live(e):
    return e._rc if getattr(e, '_rc', None) is not None else e  # event mode: round state is live on RoundCombat until round end


def put_story(e, u, xy, order='stop'):
    e.world.set_known(u.uid, xy, 'TEST FIXTURE story position', state='known_fixture', order=order, in_story=True,
                      path=[xy, OC_C] if order == 'move' else None)


class Source(unittest.TestCase):
    def test_spawn_chain_metadata(self):
        s = W.STORY_SOURCE
        self.assertEqual(s['spawn']['line'], 34048); self.assertEqual(s['spawn']['owner'], 'Player(5)')
        self.assertEqual(s['spawn']['xy'], OC_C)
        self.assertEqual(s['death']['line'], 34570); self.assertEqual(s['reward']['lines'], (71349, 71431))
        self.assertEqual(s['next_stage']['line'], 71425)
        self.assertIn('unknown', s['abilities_A904_A04Q'])
        self.assertEqual(s['respawn_same_stage'], 'none in source (next stage only)')

    def test_story_enemy_has_no_attack_and_no_move(self):
        f = ep._fields()
        for raw in ('n000', 'n002'):
            self.assertIsNone(f[raw].get('ua1r')); self.assertIsNone(f[raw].get('umvs'))

    def test_every_pad_center_within_h06d_ranges(self):
        d = [math.dist(P.rect_center(P.STORY_PADS[i]), OC_C) for i in range(4)]
        self.assertAlmostEqual(d[0], math.dist((-7088.0, -4784.0), OC_C), 3)
        self.assertLess(max(d), 525.0)


class Combat(unittest.TestCase):
    def test_natural_portal_entry_damages_story(self):
        e = senv(); u = h06d(e)[0]; hp0 = ep.story_stats(0, Difficulty.EASY)[0]
        e.step(f'move:{u.uid}:entry'); e.step('advance')
        self.assertTrue(e.world.position(u.uid)['in_story'])
        self.assertGreater(live(e).story_damage, 0.0); self.assertGreater(u.ready, 0.0)
        self.assertTrue(all(x[0] == u.uid and x[1] == 'spatial' for x in e.story_attrib))
        self.assertLess(live(e).story_hp, hp0)

    def test_out_of_range_in_story_no_damage(self):
        e = senv(); u = h06d(e)[0]
        put_story(e, u, (OC_C[0] - u.rng - 200.0, OC_C[1])); e.step('advance')
        self.assertEqual(live(e).story_damage, 0.0); self.assertEqual(u.ready, 0.0)

    def test_moving_in_story_no_damage(self):
        e = senv(); u = h06d(e)[0]
        put_story(e, u, (OC_C[0] - 3200.0, OC_C[1]), order='move'); e.step('advance')   # 3200 > 5 s * 522
        self.assertEqual(e.world.position(u.uid)['order'], 'move')      # still walking at t=5
        self.assertEqual(live(e).story_damage, 0.0)

    def test_known_lane_unit_never_hits_story_via_hidden_gate(self):
        e = senv(); u = h06d(e)[0]; e.story_travel = 1e9
        e.step('advance')
        self.assertFalse(any(x[0] == u.uid for x in e.story_attrib))

    def test_kill_once_reward_once_uid_kept(self):
        e = senv(); u = h06d(e)[0]; n = len(e.army); g0 = e.res['gold']
        put_story(e, u, P.rect_center(P.STORY_PADS[0]))
        e.story_hp, e.story_arm = 1.0, ep.story_stats(0, Difficulty.EASY)[1]   # TEST FIXTURE HP
        e.step('advance')
        self.assertEqual(len(live(e).story_done), 1); self.assertEqual(live(e).story_k, 1)
        self.assertEqual(live(e).story_rewards['gold'], 180 + 500)
        self.assertIn(u, e.army); self.assertEqual(e.world.position(u.uid)['in_story'], True)
        self.assertEqual(len(e.army), n + 3 * 0 + live(e).story_rewards['specials'] + live(e).story_rewards['uncommons'])

    def test_story_hp_survives_round_boundary(self):
        e = senv(mode='round'); u = h06d(e)[0]
        put_story(e, u, P.rect_center(P.STORY_PADS[0])); e.step('advance'); hp1 = e.story_hp
        e.step('advance')
        self.assertIsNotNone(hp1); self.assertLess(live(e).story_hp, hp1)

    def test_story_off_track_keeps_legacy_no_story(self):
        e = EpisodeEnv(); e.reset(1000, Difficulty.EASY, config=FidelityConfig(wisp_track='held'), control_mode='policy',
                                  profile='autonomous', step_mode='event', spatial=W.GROUND_GRID_MODE, roll_state=TestArithmeticRoll(1000))
        u = h06d(e)[0]; put_story(e, u, P.rect_center(P.STORY_PADS[0])); e.step('advance')
        self.assertEqual(live(e).story_damage, 0.0)


if __name__ == '__main__':
    unittest.main()
