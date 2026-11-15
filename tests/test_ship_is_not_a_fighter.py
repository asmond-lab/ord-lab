"""The ship (h060) is the strongest attacker in the pool, not a dead item.

war3map.w3u for h060: ua1b=510, ua1c=0.9, ua1r=600, ua1g covers air/ground/structure,
uabi='A0BB,A0JE,Avul', uhpm=10, uacq=620. A common pool fighter such as h007 has ua1b=24.

So a wisp-open draw that yields h060 (see test_wisp_ship_rate.py for why that is ~48% rather than the
24/10000 the guard reads like) is handing out a 510-damage long-range attacker for free. The earlier
reading in this session - "the army is mostly ships, and ships cannot fight" - was wrong: it came from a
field lookup that missed ua1b and would have made make_attacker return 0.

An army that is 36/41 h060 is therefore a very high-damage army, and hard/nightmare still losing at round
35 means the problem is not damage at all.
"""
from __future__ import annotations

import unittest

CITED_SHIP = 'h060'
CITED_SHIP_DAMAGE = 510
CITED_SHIP_RANGE = 600
CITED_SHIP_HP = 10
CITED_COMMON_DAMAGE = 24


def _units():
    from ordr.objects import UNPACK, read_unit_fields
    return read_unit_fields((UNPACK / 'war3map.w3u').read_bytes())


class ShipIsAPowerfulAttacker(unittest.TestCase):
    def test_damage_and_range(self):
        f = _units()[CITED_SHIP]
        self.assertEqual(f.get('ua1b'), CITED_SHIP_DAMAGE)
        self.assertEqual(f.get('ua1r'), CITED_SHIP_RANGE)

    def test_it_hits_air_and_ground(self):
        f = _units()[CITED_SHIP]
        self.assertIn('air', str(f.get('ua1g')))
        self.assertIn('ground', str(f.get('ua1g')))

    def test_it_is_far_stronger_than_a_common_fighter(self):
        units = _units()
        self.assertEqual(units['h007'].get('ua1b'), CITED_COMMON_DAMAGE)
        self.assertGreater(CITED_SHIP_DAMAGE, CITED_COMMON_DAMAGE * 10)

    def test_it_is_fragile(self):
        self.assertEqual(_units()[CITED_SHIP].get('uhpm'), CITED_SHIP_HP)


class MakeAttackerReadsItCorrectly(unittest.TestCase):
    def test_ship_damage_is_the_cited_value(self):
        from ordr import episode as ep
        ship = ep.make_attacker(CITED_SHIP)
        self.assertEqual(ship.dmg, CITED_SHIP_DAMAGE)

    def test_ship_outdamages_a_common_fighter(self):
        from ordr import episode as ep
        self.assertGreater(ep.make_attacker(CITED_SHIP).dmg, ep.make_attacker('h007').dmg)


if __name__ == '__main__':
    unittest.main()
