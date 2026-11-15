"""Round 39 spawns a unit whose stats live in the base game table, not the map.

`:13398 set mv[39]=$6f303135` is `o015`, and `war3map.w3u` records `o015` as a custom unit derived from
`ogru` (the melee Ogre). Its own record is almost entirely inherited - the map stores only the deltas:

    o015 : uhpm 1, uhpr 0.0, ua1b None, uhpc None, umvs 300, upgr R024

`uhpm = 1` is not a real hit point value; it is the default that a custom object carries when the field is
never written and the parent's value is supposed to supply it. `ogru` itself is NOT in `war3map.w3u` - it
lives in the base game's UnitData tables, which are not part of the map archive - so `read_unit_fields`
cannot resolve the inheritance and leaves `uhpm = 1`.

Consequences, measured:
  - round 39 line HP sums to ~0 (35 units at 1 HP each) while its neighbours are 5.6M (r38) and 2.9M (r40,
    a boss round), so the round is trivially free rather than hard;
  - the bias is in the PLAYER's favour, so it does not explain any loss rate;
  - exactly ONE round of 65 is affected (checked every `mv[]` and `hp[]` entry for `uhpm <= 1`).

This module pins those facts so the gap stays visible instead of being mistaken for a balance decision.
It does not invent a hit point value: the authoritative number is in base-game data that the map does not
carry, and guessing one would be an unsourced rule.
"""
from __future__ import annotations

import unittest

from ordr.objects import UNPACK


class Round39InheritsFromTheBaseTable(unittest.TestCase):
    def test_the_script_names_o015_for_round_39(self):
        script = (UNPACK / 'war3map-recovered.j').read_bytes().decode('utf-8', 'replace')
        self.assertIn('set mv[39]=$6f303135', script)
        self.assertEqual(bytes.fromhex('6f303135').decode('latin-1'), 'o015')

    def test_o015_is_a_custom_child_of_ogru(self):
        raw = (UNPACK / 'war3map.w3u').read_bytes()
        at = raw.find(b'o015')
        self.assertGreater(at, 0)
        # the parent id sits immediately before the child id in the w3u record header
        self.assertIn(b'ogruo015', raw[at - 4:at + 4])

    def test_the_map_does_not_carry_the_parent_record(self):
        from ordr.episode import _fields
        self.assertNotIn('ogru', _fields(), 'if ogru ever becomes readable the inherited stats can be resolved')

    def test_only_round_39_is_affected(self):
        from ordr.episode import _fields
        from ordr.objects import UNPACK as U, read_boss_unit_ids, read_round_unit_ids

        script = (U / 'war3map-recovered.j').read_bytes()
        units = _fields()
        affected = []
        for round_number in range(1, 66):
            for source in (read_round_unit_ids(script), read_boss_unit_ids(script)):
                raw = source.get(round_number)
                if raw and raw in units and float(units[raw].get('uhpm') or 0) <= 1:
                    affected.append((round_number, raw))
        self.assertEqual(affected, [(39, 'o015')])


class TheBiasFavoursThePlayer(unittest.TestCase):
    def test_round_39_is_weaker_than_its_neighbours(self):
        from ordr.episode import round_units
        from ordr.rules import Difficulty

        hp = {r: sum(u[0] for u in round_units(r, Difficulty.NORMAL)) for r in (38, 39, 41)}
        self.assertLess(hp[39], hp[38] * 0.01, hp)
        self.assertLess(hp[39], hp[41] * 0.01, hp)


if __name__ == '__main__':
    unittest.main()
