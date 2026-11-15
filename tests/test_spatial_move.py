"""Step 11: ground-grid-experimental movement, Ct/lA guards, per-uid move/stop, automatic RiF/HiF on region entry."""
import math, unittest
from test_wildcard_autonomy import TestArithmeticRoll  # step 28 test arithmetic fixture
from ordr import world as W, portals as P, episode as ep
from ordr.env import EpisodeEnv
from ordr.fidelity import FidelityConfig
from ordr.rules import Difficulty

HELD = FidelityConfig(wisp_track='held')


def senv(seed=1000):
    e = EpisodeEnv(); e.reset(seed, Difficulty.EASY, config=HELD, control_mode='policy', profile='autonomous', spatial=W.GROUND_GRID_MODE, roll_state=TestArithmeticRoll(seed))
    return e


def with_h06d(e, n=1):
    e.observe(); before = {id(a) for a in e.army}
    # step38: the starting wisps now have traced aPt positions too, so only the units these gambles created are returned
    e.res['gold'] = 10 ** 6; e.res['wood'] = 50
    for _ in range(n):
        e.step('gamble_h06D')
    e.observe()
    return [a for a in e.army if id(a) not in before and e.world.position(a.uid)['state'] != 'unknown']


class Grid(unittest.TestCase):
    def test_cited_points_walkable_and_row_order(self):
        g = W.grid()
        for xy in ((-3776.0, 4480.0), P.rect_center(P.ENTRY_REGIONS[0]), P.rect_center(P.STORY_PADS[0]), P.rect_center(P.OC_RECT), P.rect_center(P.EXIT_REGION)):
            self.assertTrue(g.walkable(g.cell_of(*xy)), xy)

    def test_invalid_points(self):
        g = W.grid()
        for xy in ((float('nan'), 0.0), (float('inf'), 0.0), (1e9, 0.0), ('1', 2)):
            self.assertIsNone(g.cell_of(*xy))
        self.assertIsNone(W.waypoints((1e9, 0.0), (-3776.0, 4480.0)))

    def test_path_deterministic_and_wall_safe(self):
        g = W.grid(); a, b = (-3776.0, 4480.0), P.rect_center(P.ENTRY_REGIONS[0])
        c1, c2 = g.path(a, b), g.path(a, b)
        self.assertEqual(c1, c2)
        for x, y in zip(c1, c1[1:]):
            self.assertEqual(abs(x[0] - y[0]) + abs(x[1] - y[1]), 1)
            self.assertTrue(g.walkable(y))

    def test_blocked_target(self):
        g = W.grid(); blocked = next((c, r) for r in range(g.h) for c in range(g.w) if not g.walkable((c, r)))
        self.assertIsNone(W.waypoints((-3776.0, 4480.0), g.center(blocked)))

    def test_advance_partition(self):
        pts = W.waypoints((-3776.0, 4480.0), P.rect_center(P.ENTRY_REGIONS[0]))
        one, _, _ = W.advance_along(pts[0], pts, 300.0)
        x, rest, _ = W.advance_along(pts[0], pts, 100.0); x, rest, _ = W.advance_along(x, rest, 200.0)
        self.assertAlmostEqual(one[0], x[0]); self.assertAlmostEqual(one[1], x[1])


class Lifecycle(unittest.TestCase):
    def test_reset_guards(self):
        # step 12: event mode is supported (per-tick movement); only the non-autonomous guard remains
        EpisodeEnv().reset(1000, Difficulty.EASY, config=HELD, control_mode='policy', profile='autonomous', step_mode='event', spatial=W.GROUND_GRID_MODE, roll_state=TestArithmeticRoll(1000))
        with self.assertRaises(ValueError):
            EpisodeEnv().reset(1000, Difficulty.EASY, config=FidelityConfig(), control_mode='policy', spatial=W.GROUND_GRID_MODE)

    def test_ct_la(self):
        e = senv(); self.assertEqual((e.ct_state(), e.la_state()), (0, 0))
        e.boss_timeout = True; self.assertIsNone(e.ct_state())

    def test_move_zero_time_and_rng(self):
        e = senv(); u = with_h06d(e)[0]
        self.assertEqual(e._speed(u.raw) is not None, True)
        m = e.mask(); self.assertEqual(m[f'move:{u.uid}:entry'], 'allowed')
        xy0 = e.world.position(u.uid)['xy']; st = e.rng.getstate()
        e.step(f'move:{u.uid}:entry')
        p = e.world.position(u.uid)
        self.assertEqual((p['xy'], p['order']), (xy0, 'move')); self.assertEqual(st, e.rng.getstate())
        e.step(f'stop:{u.uid}'); self.assertEqual(e.world.position(u.uid)['order'], 'stop'); self.assertEqual(st, e.rng.getstate())

    def test_unknown_or_no_speed_rejected(self):
        e = senv(); e.observe()
        # step38: starting wisps are created at aPt (traced); a unit whose position is unknown has no move key
        e.world.set_unknown(e.army[0].uid, 'TEST FIXTURE unknown position')
        self.assertEqual([k for k in e.mask() if k.startswith(f'move:{e.army[0].uid}:')], [])
        self.assertFalse(e.step(f'move:{e.army[0].uid}:entry')[3]['accepted'])

    def test_e2e_start_to_story_pad_one_unit(self):
        e = senv(); us = with_h06d(e, 3); self.assertGreaterEqual(len(us), 2)
        mover, stay = us[0], us[1]
        seen = []
        e._combat_runner = lambda env: (seen.append({a.uid for a in env.army}), ep.simulate_round_combat(env))
        e.step(f'move:{mover.uid}:entry'); e.step('advance'); e.observe()
        p = e.world.position(mover.uid)
        self.assertTrue(p['in_story']); self.assertEqual(p['xy'], P.rect_center(P.STORY_PADS[0])); self.assertEqual(p['order'], 'stop')
        # step 12: walker stays in the army but is skipped per tick (no lane attack); known fighters keep their position
        self.assertIn(mover.uid, seen[0]); self.assertIn(stay.uid, seen[0]); self.assertEqual(mover.ready, 0.0)
        self.assertEqual(e.world.position(stay.uid)['xy'], (-3776.0, 4480.0))
        self.assertIn(mover, e.army)
        # story pad -> exit rect hc -> HiF back to start
        e.step(f'move:{mover.uid}:exit'); e.step('advance'); e.observe()
        q = e.world.position(mover.uid)
        self.assertFalse(q['in_story']); self.assertEqual(q['xy'], (-3776.0, 4480.0))

    def test_entry_blocked_when_ct_unknown(self):
        e = senv(); u = with_h06d(e)[0]
        e.step(f'move:{u.uid}:entry'); e.boss_timeout = True   # Ct unknown -> fail closed (movement now happens inside combat ticks)
        e.step('advance'); p = e.world.position(u.uid)
        self.assertFalse(p['in_story']); self.assertTrue(P.rect_contains(P.ENTRY_REGIONS[0], *p['xy']))

    def test_compat_unchanged(self):
        e = EpisodeEnv(); e.reset(1000, Difficulty.EASY, config=FidelityConfig(), control_mode='policy')
        self.assertIsNone(e.spatial); self.assertEqual([k for k in e.mask() if k.startswith(('move:', 'stop:'))], [])


class PolicyV11(unittest.TestCase):
    def test_schema_migration_and_legal(self):
        import json, os, tempfile
        from ordr import linear_policy as lp
        self.assertEqual(lp.FEATURE_SCHEMA_V11, lp.FEATURE_SCHEMA_V10 + list(lp.SPATIAL_FEATURES))  # v11 history (v12 appends, step 18)
        self.assertEqual(lp.FEATURE_SCHEMA[:len(lp.FEATURE_SCHEMA_V11)], lp.FEATURE_SCHEMA_V11)
        e = senv(); u = with_h06d(e)[0]; o = e.observe()
        acts = lp.policy_legal_actions(o)
        self.assertIn(f'move:{u.uid}:entry', acts)
        v = dict(zip(lp.FEATURE_SCHEMA, lp.LinearSoftmaxPolicy().feature_vector(o, f'move:{u.uid}:entry')))
        self.assertEqual(v['action:kind:move:entry'], 1.0); self.assertGreater(v['spatial:unit_speed'], 0.0)
        self.assertEqual(lp.LinearSoftmaxPolicy().feature_vector(o, 'noop')[len(lp.FEATURE_SCHEMA_V10):len(lp.FEATURE_SCHEMA_V11)], [0.0] * len(lp.SPATIAL_FEATURES))
        w = [((i * 3) % 7 - 3) / 10 for i in range(len(lp.FEATURE_SCHEMA_V10))]
        path = os.path.join(tempfile.mkdtemp(), 'v10.json'); json.dump({'feature_schema': lp.FEATURE_SCHEMA_V10, 'weights': w}, open(path, 'w'))
        with self.assertRaises(ValueError):
            lp.LinearSoftmaxPolicy.load(path)
        m = lp.LinearSoftmaxPolicy.load(path, migrate=True)
        fv = m.feature_vector(o, 'advance')
        self.assertAlmostEqual(sum(a * b for a, b in zip(w, fv)), sum(a * b for a, b in zip(m.weights, fv)))
        bad = [n for n in lp.SPATIAL_FEATURES if any(k in n.lower() for k in ('gain', 'dps', 'plan', 'rng', 'uid'))]
        self.assertEqual(bad, [])


if __name__ == '__main__':
    unittest.main()
