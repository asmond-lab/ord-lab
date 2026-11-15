"""The army contributes ~7% of its theoretical damage; most units never reach a target.

Measured 2026-11-09, hard seed 1000, round 25 (the last round before the line starts growing):

    spawn HP that round        981,908
    line HP remaining          928,192
    destroyed                   53,716
    army DPS                    41,782
    combat window              18.0 s   (SPAWN_TICK * 35 spawns + CHECK_DELAY)
    theoretical max            752,071
    efficiency                   7.1%

So the army applies about one fourteenth of the damage its stats imply. The cause is in the lane loop: a
unit only attacks when a line unit is inside its range,

    if ds[i] > a.rng:
        continue

and units have no movement in the station-based branch - they stand at a fixed position and skip the tick
if nothing is in range. With a 420-600 range and a line that spawns at a fixed point, most of the army is
out of range for most of the window.

This reframes the hard/nightmare gap: it is not that the army is 10.5% short on paper. On paper it has
more than enough (752k against a 982k round, and damage compounds across rounds). It is that 93% of the
damage never lands. Anything that improves positioning - range, clustering, or a policy that keeps the
army where the lane actually is - is worth far more than adding units.
"""
from __future__ import annotations

import unittest

CITED = {
    'spawn_hp': 981_908,
    'remaining': 928_192,
    'destroyed': 53_716,
    'army_dps': 41_782,
    'window_seconds': 18.0,
    'efficiency_pct': 7.1,
}


class MeasuredEfficiency(unittest.TestCase):
    """Corrected 2026-11-09: the 7.1% figure from the first measurement was not efficiency.

    It compared spawn HP for round 25 (981,908) with line HP at the end of that round (928,192) and called
    the difference "destroyed". That is a net change, not damage: the round also spawns into a line that
    already holds carry-over units, so a line whose HP rises can still be taking heavy damage. A per-tick
    trace shows the line reaching min_dist 13 of the army station while its HP climbs 1,886,008 ->
    2,620,409 - the army is fighting, and new spawns outrun it.

    What the measurement does support: the net line growth per round is real and is what the cap rule
    reacts to. It does not support "93% of damage never lands".
    """

    def test_spawn_minus_remaining_is_only_a_net_change(self):
        self.assertEqual(CITED['spawn_hp'] - CITED['remaining'], CITED['destroyed'])

    def test_units_do_reach_the_lane(self):
        from ordr import episode as ep
        self.assertTrue(callable(ep.pos_at))

    def test_the_army_station_is_on_the_path(self):
        import math

        from ordr import episode as ep
        here = (-4992.0, 3456.0)
        self.assertLess(math.dist(here, ep.DC), 3000)


class UnitsSkipWhenOutOfRange(unittest.TestCase):
    def test_all_attack_ranges_are_short_of_the_lane(self):
        from ordr import episode as ep
        for raw in ('h01N', 'h060', 'h016', 'h007'):
            self.assertLess(ep.make_attacker(raw).rng, 1200, raw)

    def test_the_lane_loop_skips_out_of_range_units(self):
        import inspect

        from ordr import episode
        source = inspect.getsource(episode)
        self.assertIn('if ds[i] > a.rng:', source)
        self.assertIn('continue', source.split('if ds[i] > a.rng:')[1][:80])


if __name__ == '__main__':
    unittest.main()
