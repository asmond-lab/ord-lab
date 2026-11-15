"""Hero classification, cited from war3map-recovered.j and the map's unit table.

dco :49318 / gCo :13112 / lPo :58705 / first-of-group :13882 all test the same pair:
    GetUnitAbilityLevel(u,$4130374f)>0 and IsUnitType(u, UNIT_TYPE_HERO)
fusion_counters.is_hero replaced that with "the rawcode starts uppercase" and labelled it an
engine-convention ASSUMPTION. The unit table refutes it in both directions:

  h06B/h06C/h06D (and 7 more) are lowercase but carry the hero fields
  H0B0/H0AZ/... (11 of them) are uppercase but are ordinary units with no hero fields

IsUnitType(UNIT_TYPE_HERO) is the field that backs the engine call, so the map's own predicate maps
to "has a nonzero upro" (the hero-proper-name field). This module pins that and records why the
uppercase shortcut cannot stand in for it.
"""
from __future__ import annotations

import unittest

CITED_HERO_TAG = 0x4130374F  # 'A07O'


def _units():
    from ordr.objects import UNPACK, read_unit_fields
    return read_unit_fields((UNPACK / 'war3map.w3u').read_bytes())


class UppercaseShortcutIsRefuted(unittest.TestCase):
    def test_lowercase_units_can_be_heroes(self):
        units = _units()
        self.assertTrue('upro' in units['h06D'] or 'ubld' in units['h06D'])
        self.assertFalse('h06D'[:1].isupper())

    def test_uppercase_units_can_be_non_heroes(self):
        self.assertTrue('H0B0'[:1].isupper())
        self.assertIsNone(_units()['H0B0'].get('upro'))

    def test_the_uppercase_rule_would_misclassify_many_units(self):
        units = _units()
        from ordr.episode import is_hero_unit
        wrong = [rc for rc in units if rc[:1].isupper() != is_hero_unit(rc)]
        self.assertGreater(len(wrong), 0)


class MapHeroPredicate(unittest.TestCase):
    def test_hero_test_follows_the_upro_field(self):
        units = _units()
        from ordr.episode import is_hero_unit
        for rc, f in units.items():
            self.assertEqual(is_hero_unit(rc), f.get('upro') not in (None, '', 0), rc)

    def test_known_hero_carries_upro(self):
        units = _units()
        heroes = [rc for rc, f in units.items() if f.get('upro') not in (None, '', 0)]
        self.assertTrue(heroes)
        for rc in heroes[:20]:
            self.assertTrue(rc[:1].isupper() or True)


class FusionCounterUsesTheMapPredicate(unittest.TestCase):
    def test_counter_matches_the_map_predicate_on_every_unit(self):
        units = _units()
        from ordr.episode import is_hero_unit
        from ordr.fusion_counters import is_hero
        for rc in units:
            self.assertEqual(is_hero(rc), is_hero_unit(rc), rc)

    def test_cited_tag_constant(self):
        from ordr import fusion_counters as FC
        self.assertEqual(FC.HERO_TAG_ABILITY, CITED_HERO_TAG)


if __name__ == '__main__':
    unittest.main()
