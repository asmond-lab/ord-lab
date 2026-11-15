"""Parser bug (lane F): `fj` hex literals were dropped, making 25 GOLD requirements vanish.

war3map-recovered.j writes `fj` as a JASS integer literal: decimal in 1549 rows and `$`-hex in 25 rows. The old
regex `(\d+)` failed on the hex rows, which dropped the whole `qj/sk/fj` triple (all 25 are GOLD).
"""
import re
import sys
import unittest

sys.path.insert(0, '.')

from ordr import episode as ep
from ordr.fusion import BOARD_ONLY, DISPLAY_ONLY, MODELED, PASS_CHECKS, _jass_int, needs, parse_recipes, usable
from ordr.objects import UNPACK

SCRIPT_TEXT = (UNPACK / 'war3map-recovered.j').read_text(encoding='utf8', errors='replace')
SCRIPT = SCRIPT_TEXT.encode('utf8')
W3A = (UNPACK / 'war3map.w3a').read_bytes()

FJ = re.compile(r'SaveInteger\(fj,Hj,dj,(\$?[0-9a-fA-F]+)\)')
HEX_GOLD = {'A007': 5000, 'A0S0': 30000, 'A19W': 10000, 'TEST': 10000}


class HexFjParser(unittest.TestCase):
    def test_the_map_has_exactly_twentyfive_hex_fj_rows(self):
        rows = FJ.findall(SCRIPT_TEXT)
        self.assertEqual(len(rows), 1574)
        hex_rows = [r for r in rows if r.startswith('$')]
        self.assertEqual(len(hex_rows), 25)
        self.assertEqual(set(hex_rows), {'$1388', '$2710', '$7530'})

    def test_jass_literal_base(self):
        # `$` = hex, bare = decimal: :84696 `SaveInteger(dE,20,1,50)` vs :84699 `...,$64` = 100.
        self.assertEqual(_jass_int('50'), 50)
        self.assertEqual(_jass_int('$64'), 100)
        self.assertEqual(_jass_int('$1388'), 5000)
        self.assertEqual(_jass_int('$2710'), 10000)
        self.assertEqual(_jass_int('$7530'), 30000)

    def test_every_fj_row_is_parsed(self):
        recipes = parse_recipes()
        self.assertEqual(sum(len(r['req']) for r in recipes.values()), 1574)
        self.assertEqual(len(recipes), 267)

    def test_affected_recipes_carry_their_map_gold_cost(self):
        recipes = parse_recipes()
        for ab, gold in HEX_GOLD.items():
            with self.subTest(recipe=ab):
                self.assertEqual(needs(recipes[ab])[1], gold)
                self.assertIn(f'SaveInteger(fj,Hj,dj,${gold:x})', SCRIPT_TEXT)
        self.assertEqual(needs(recipes['A19U'])[1], 10000)
        self.assertEqual(needs(recipes['A0Y3'])[1], 10000)

    def test_gold_requirement_coverage_went_from_zero_to_twentyfive(self):
        recipes = parse_recipes()
        gold = {ab: needs(r)[1] for ab, r in recipes.items() if any(t == 'GOLD' for t, _v, _n in r['req'])}
        self.assertEqual(len(gold), 25)
        self.assertEqual(sum(gold.values()), 225000)  # 30000 + 9*5000 + 15*10000
        self.assertEqual(sorted(gold.values()).count(5000), 9)
        self.assertEqual(sorted(gold.values()).count(10000), 15)
        self.assertEqual(sorted(gold.values()).count(30000), 1)

    def test_the_fifteen_previously_free_craftable_recipes_now_cost_gold(self):
        free_before = ['A007', 'A0S0', 'A0UH', 'A0RP', 'A1A5', 'A02O', 'A10A', 'A0Y3', 'A0Y9',
                       'A0XT', 'A1AD', 'A0Y6', 'A0YK', 'A10V', 'A12C']
        recipes = parse_recipes()
        self.assertEqual(len(free_before), 15)
        for ab in free_before:
            self.assertTrue(usable(recipes[ab]), ab)
            self.assertIn(ab, {r[0] for r in ep.recipes()}, ab)
            self.assertGreater(needs(recipes[ab])[1], 0, ab)


class RdunIsNotAGap(unittest.TestCase):
    def test_no_rdun_handler_and_no_w3a_ability(self):
        self.assertNotIn(b'SaveTriggerHandle(tk,1,$5244554e', SCRIPT)
        self.assertNotIn(b'SaveTriggerHandle(tk,2,$5244554e', SCRIPT)
        self.assertNotIn(b'IS01', W3A)
        self.assertNotIn(b'IS14', W3A)

    def test_no_carrier_and_no_recipe_pattern(self):
        fields = ep._fields()
        recipes = parse_recipes()
        self.assertNotIn(b'set pI=$4953', SCRIPT)  # IS.. is never assigned as the fusion pattern
        for ab, rc in recipes.items():
            if not any(t == 'RDUN' for t, _v, _n in rc['req']):
                continue
            carriers = [k for k, f in fields.items() if ab in str(f.get('uabi', '')).split(',')]
            self.assertEqual(carriers, [], ab)
            self.assertFalse(usable(rc), ab)

    def test_rdun_is_not_in_any_modeled_or_pass_set(self):
        self.assertNotIn('RDUN', MODELED)
        self.assertNotIn('RDUN', DISPLAY_ONLY)
        self.assertNotIn('RDUN', PASS_CHECKS)


class PickIsAPassCheck(unittest.TestCase):
    def test_pick_is_a_pass_check(self):
        self.assertIn('PICK', PASS_CHECKS)

    def test_every_pick_carrier_carries_a800_and_is_an_ingredient(self):
        fields = ep._fields()
        recipes = parse_recipes()
        carriers = [k for k, f in fields.items() if 'A800' in str(f.get('uabi', '')).split(',')]
        self.assertEqual(len(carriers), 14)
        self.assertEqual(set(carriers), set(ep.ISEKAI_UNITS))
        for ab, rc in recipes.items():
            if not any(t == 'PICK' for t, _v, _n in rc['req']):
                continue
            value, count = next((v, n) for t, v, n in rc['req'] if t == 'PICK')
            self.assertEqual((bytes.fromhex(value).decode('latin1'), count), ('A800', 1), ab)
            casters = [k for k, f in fields.items() if ab in str(f.get('uabi', '')).split(',')]
            self.assertTrue(casters, ab)
            units = {v for t, v, _n in rc['req'] if t == 'UNIT'}
            for caster in casters:
                self.assertIn(caster, carriers, ab)
                self.assertIn(caster, units, ab)  # target the ingredient: Zxo passes, jNo kills an already-spent unit

    def test_usable_count_grows_by_the_six_pick_recipes(self):
        recipes = parse_recipes()
        self.assertEqual(sum(1 for r in recipes.values() if usable(r)), 234)
        pick = [ab for ab, rc in recipes.items() if any(t == 'PICK' for t, _v, _n in rc['req'])]
        self.assertEqual(len(pick), 6)
        for ab in pick:
            self.assertTrue(usable(recipes[ab]), ab)


if __name__ == '__main__':
    unittest.main()
