"""Step 12: in-tick spatial sync (RoundCombat hooks): movement per combat tick, crossing-triggered RiF/HiF,
known-position lane attacks, event-mode move/stop. Written BEFORE the implementation (RED first)."""
import math, unittest
from test_wildcard_autonomy import TestArithmeticRoll  # step 28 test arithmetic fixture
from ordr import world as W, portals as P, episode as ep
from ordr.env import EpisodeEnv
from ordr.fidelity import FidelityConfig
from ordr.rules import Difficulty

HELD = FidelityConfig(wisp_track='held')
START = (-3776.0, 4480.0)


def senv(seed=1000, mode='round'):
    e = EpisodeEnv(); e.reset(seed, Difficulty.EASY, config=HELD, control_mode='policy', profile='autonomous', step_mode=mode, spatial=W.GROUND_GRID_MODE, roll_state=TestArithmeticRoll(seed))
    return e


def h06d(e, n=1):
    e.observe(); before = {id(a) for a in e.army}
    # step38: the starting wisps now have traced aPt positions too, so only the units these gambles created are returned
    e.res['gold'] = 10 ** 6; e.res['wood'] = 50
    for _ in range(n):
        e.step('gamble_h06D')
    e.observe()
    return [a for a in e.army if id(a) not in before and e.world.position(a.uid)['state'] != 'unknown']


def path_len(pts):
    return sum(math.dist(a, b) for a, b in zip(pts, pts[1:]))


class EventMove(unittest.TestCase):
    def test_reset_allows_event(self):
        senv(mode='event')

    def test_move_mid_combat_exact_distance(self):
        # Oc is not walk-reachable from the lane (story area is portal-only); LC start is a labelled TEST FIXTURE
        e = senv(mode='event'); u = h06d(e)[0]; LC = (-4992.0, 3456.0)
        e.world.set_known(u.uid, LC, 'TEST FIXTURE at lc', state='known_fixture', order='stop')
        e.step('advance')                          # combat runs to t=5
        self.assertIsNotNone(e._rc)
        st = e.rng.getstate()
        self.assertEqual(e.mask()[f'move:{u.uid}:entry'], 'allowed')
        r = e.step(f'move:{u.uid}:entry'); self.assertTrue(r[3]['accepted'])
        self.assertEqual(e.rng.getstate(), st)    # zero-time order: no RNG, no displacement
        self.assertEqual(e.world.position(u.uid)['xy'], LC)
        pts = W.waypoints(LC, P.rect_center(P.ENTRY_REGIONS[0]))
        self.assertGreater(path_len(pts), e._speed(u.raw) * 5.0)  # invariant: target not reached within 5 s
        e.step('advance')                          # 5 s more = 50 ticks of dt 0.1
        exp, _, _ = W.advance_along(LC, pts, e._speed(u.raw) * 5.0)
        got = e.world.position(u.uid)['xy']
        self.assertAlmostEqual(got[0], exp[0], places=6); self.assertAlmostEqual(got[1], exp[1], places=6)

    def test_stop_mid_move(self):
        e = senv(mode='event'); u = h06d(e)[0]
        e.world.set_known(u.uid, (-4992.0, 3456.0), 'TEST FIXTURE at lc', state='known_fixture', order='stop')
        e.step('advance'); self.assertTrue(e.step(f'move:{u.uid}:entry')[3]['accepted']); e.step('advance')
        self.assertEqual(e.world.position(u.uid)['order'], 'move')
        xy = e.world.position(u.uid)['xy']; e.step(f'stop:{u.uid}'); e.step('advance')
        self.assertEqual(e.world.position(u.uid)['xy'], xy); self.assertEqual(e.world.position(u.uid)['order'], 'stop')

    def test_invalid_mid_combat_no_change(self):
        e = senv(mode='event'); e.observe(); e.step('advance'); st = e.rng.getstate()
        uid0 = e.army[0].uid
        e.world.set_unknown(uid0, 'TEST FIXTURE unknown position')  # step38: starting wisps are traced (aPt); force unknown
        for a in (f'move:{uid0}:entry', 'move:999:entry', f'stop:{uid0}', 'move:x:entry'):
            self.assertFalse(e.step(a)[3]['accepted'])
        self.assertEqual(e.rng.getstate(), st)


class Partition(unittest.TestCase):
    def test_round_vs_event_identical_without_intervention(self):
        out = []
        for mode in ('round', 'event'):
            e = senv(mode=mode); u = h06d(e, 2)[0]; self.assertTrue(e.step(f'move:{u.uid}:entry')[3]['accepted'])
            while True:
                r = e.step('advance')
                if mode == 'round' or r[3].get('round_finished'):
                    break
            p = e.world.position(u.uid)
            out.append((p['xy'], p['order'], e.rng.getstate(), list(e.procs), round(sum(x[0] for x in e.line), 6), len(e.line), e.r))
        self.assertEqual(out[0], out[1])


class Crossing(unittest.TestCase):
    def test_portal_on_crossing_not_round_end(self):
        e = senv(mode='event'); u = h06d(e)[0]
        e.step(f'move:{u.uid}:entry'); e.step('advance')      # 747-1065 path at 522/s: crosses Sc within 5 s
        p = e.world.position(u.uid)
        self.assertIsNotNone(e._rc)                          # still mid-round
        self.assertTrue(p['in_story']); self.assertEqual(p['xy'], P.rect_center(P.STORY_PADS[0]))
        self.assertEqual((p['order'], p['path']), ('stop', None))  # FtF stop cancels the rest of the move

    def test_segment_intersection(self):
        r = (0.0, 0.0, 10.0, 10.0)
        self.assertEqual(W.segment_rect_entry((-5.0, 5.0), (20.0, 5.0), r), (0.0, 5.0))  # passes through in one tick
        self.assertIsNone(W.segment_rect_entry((-5.0, 20.0), (20.0, 20.0), r))
        self.assertEqual(W.segment_rect_entry((5.0, 5.0), (6.0, 5.0), r), (5.0, 5.0))

    def test_boss_alive_blocks_entry(self):
        e = senv(mode='event'); u = h06d(e)[0]; e.r = 10       # boss round
        e.step(f'move:{u.uid}:entry'); e.step('advance')
        self.assertTrue(any(len(x) > 4 and x[4] for x in e.line))   # boss spawned and alive at t=5
        self.assertEqual(e.ct_state(), 1)
        p = e.world.position(u.uid)
        self.assertFalse(p['in_story']); self.assertTrue(P.rect_contains(P.ENTRY_REGIONS[0], *p['xy']))


class Attacks(unittest.TestCase):
    def test_walker_and_story_make_no_lane_attacks(self):
        e = senv(); us = h06d(e, 2); mover = us[0]
        e.step(f'move:{mover.uid}:entry'); e.step('advance')
        self.assertEqual(mover.ready, 0.0)  # never attacked (ready is set on each attack)

    def test_known_position_controls_range(self):
        hit = {}
        for name, xy in (('lane_corner', (-4992.0, 3456.0)), ('story_pad', P.rect_center(P.STORY_PADS[0]))):
            e = senv(); u = h06d(e)[0]
            e.world.set_known(u.uid, xy, 'TEST FIXTURE position', state='known_fixture', order='stop')
            e.step('advance'); hit[name] = u.ready
        self.assertGreater(hit['lane_corner'], 0.0); self.assertEqual(hit['story_pad'], 0.0)

    def test_round_end_keeps_known_fighters(self):
        e = senv(); u = h06d(e)[0]; e.step('advance'); e.observe()
        self.assertEqual(e.world.position(u.uid)['xy'], START)


if __name__ == '__main__':
    unittest.main()
