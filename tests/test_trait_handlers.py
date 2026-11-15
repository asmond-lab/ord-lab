"""Every 특성포인트 (trait-point) handler in ORDR 2.331, cited line by line.

The family stays `partial`: the ability-state transition of all 60 rows is now decoded and executable, but four
handler effects remain outside it (A0TE's hio roll, cSo/hbt hero-stat copy, A11Y's TriggerExecute(o3o), A04E's Nv=1).
This module pins the 60-row state layer so the residual is exact rather than "unsupported traits".
"""
from __future__ import annotations

import re
import unittest

from ordr import episode as ep
from ordr import trait_use as TU
from ordr import traits as T


def _text():
    return TU._map_text()


class EveryHandlerIsMapCited(unittest.TestCase):
    def test_sixty_rows_and_unique_spells(self):
        # 60 = the Kdt(12,$spell,spender) registrations of the map's spell dispatch.
        self.assertEqual(len(T.handlers()), 60)
        self.assertEqual(len(T.spells()), 60)

    def test_each_row_names_a_real_function_and_line(self):
        L = _text().split('\n')
        for spell, h in T.handlers().items():
            with self.subTest(spell=spell):
                self.assertTrue(h['handler_line'] > 0)
                self.assertRegex(L[h['handler_line'] - 1], r'^function ' + re.escape(h['handler']) + r' takes')
                self.assertTrue(h['casters'], spell)
                self.assertTrue(h['inc'] or h['add'] or h['set'] or h['creates'] or h['replaces_unit'], spell)
                # the body must be the shared one: a points check and a 4-point spend
                body = _body(h['handler'])
                self.assertIn('RESOURCE_FOOD_USED)<4', body)
                self.assertIn('RESOURCE_FOOD_USED)-4', body)

    def test_no_top_level_trait_body_rolls_randoms(self):
        # A0TE's *helper* hio :6333 does roll Mto(1,100); that call is listed in the family residual, not hidden here.
        for spell, h in T.handlers().items():
            body = _body(h['handler'])
            self.assertNotRegex(body, r'\bMto\(|\bGetRandom', spell)

    def test_cast_ability_removal_is_the_cited_call(self):
        for spell, h in T.handlers().items():
            body = _body(h['handler'])
            if h['removes_cast']:
                self.assertIn('UnitRemoveAbility(', body, spell)


def _body(fn):
    L = _text().split('\n')
    start = next(i for i, l in enumerate(L) if l.startswith(f'function {fn} takes'))
    end = next(i for i in range(start, len(L)) if L[i].startswith('endfunction'))
    return '\n'.join(L[start:end + 1])


def _caster(h):
    """A caster the unit table can build (w3u uabi also lists base-only units such as hpea)."""
    fields = ep._fields()
    return next(c for c in sorted(h['casters']) if c in fields)


class StateTransitionMatchesTheBody(unittest.TestCase):
    def test_inc_rows_increment_only_the_listed_abilities_on_the_caster(self):
        for spell, h in T.handlers().items():
            if not h['inc']:
                continue
            with self.subTest(spell=spell):
                a = ep.make_attacker(_caster(h))
                a.uid = 1
                plan = T.apply_use(a, spell)
                self.assertEqual({x: a.ability_levels[x] for x in h['inc']}, {x: 2 for x in h['inc']})
                self.assertEqual(set(a.removed or ()), {spell} if (h['removes_cast'] or spell in h['disables']) else set())
                self.assertEqual(plan['handler_line'], h['handler_line'])

    def test_set_rows_assign_the_literal_rank(self):
        rows = [(s, h) for s, h in T.handlers().items() if h['set']]
        self.assertTrue(rows)
        for spell, h in rows:
            with self.subTest(spell=spell):
                a = ep.make_attacker(_caster(h))
                a.uid = 1
                T.apply_use(a, spell)
                for ability, level in h['set']:
                    self.assertEqual(a.ability_levels[ability], level)
                self.assertEqual(set(a.removed or ()), {spell} if (h['removes_cast'] or spell in h['disables']) else set())

    def test_add_rows_grant_the_listed_abilities(self):
        for spell, h in T.handlers().items():
            if not h['add']:
                continue
            with self.subTest(spell=spell):
                a = ep.make_attacker(_caster(h))
                a.uid = 1
                T.apply_use(a, spell)
                self.assertTrue(set(h['add']) <= set(a.abilities))
                self.assertEqual(set(a.removed or ()), {spell} if (h['removes_cast'] or spell in h['disables']) else set())

    def test_cost_gate_matches_djo_30411(self):
        a = ep.make_attacker('h05C'); a.uid = 1
        self.assertFalse(T.can_use(a, 'A0RN', 3))   # FOOD_USED<4 -> stop
        self.assertTrue(T.can_use(a, 'A0RN', 4))

    def test_wrong_caster_is_refused(self):
        a = ep.make_attacker('h04A'); a.uid = 1
        self.assertFalse(T.can_use(a, 'A0RN', 9))   # A0RN belongs to h05C/h09U (w3u uabi)
        with self.assertRaises(ValueError):
            T.apply_use(a, 'A0RN')

    def test_every_row_is_executable_and_effect_status_is_declared(self):
        for spell in T.spells():
            self.assertIn(T.effect_status(spell), ('rank_model', 'state_only'))
        self.assertTrue(any(T.effect_status(s) == 'rank_model' for s in T.spells()))
        self.assertTrue(any(T.effect_status(s) == 'state_only' for s in T.spells()))

    def test_test_caster_is_a_map_built_unit(self):
        # A0TE's w3u uabi lists h05I and the base-table peasant hpea. `episode.make_attacker` is built on
        # objects.read_unit_fields, which has no hpea entry, so the test must use h05I (a real map unit).
        h = T.handler('A0TE')
        self.assertIn('h05I', h['casters'])
        self.assertNotIn('hpea', ep._fields())
        self.assertEqual(_caster(h), 'h05I')


if __name__ == '__main__':
    unittest.main()
