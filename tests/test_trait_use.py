"""Trait-point (특성포인트 = PLAYER_STATE_RESOURCE_FOOD_USED) use entry points, extracted from the map."""
import unittest

from ordr import trait_use as tu

FIX = '''function Kdt takes integer Mdt,integer edt,code Tdt returns nothing
endfunction
function Aht takes nothing returns nothing
if GetPlayerState(GetOwningPlayer(GetTriggerUnit()),PLAYER_STATE_RESOURCE_FOOD_USED)<4 then
call IssueImmediateOrder(GetTriggerUnit(),"stop")
return
endif
call IncUnitAbilityLevel(Wht,$41304847)
call UnitRemoveAbility(GetTriggerUnit(),GetSpellAbilityId())
call SetPlayerState(p,PLAYER_STATE_RESOURCE_FOOD_USED,GetPlayerState(p,PLAYER_STATE_RESOURCE_FOOD_USED)-4)
endfunction
function Bxx takes nothing returns nothing
call UnitAddAbility(GetTriggerUnit(),$41323037)
call SetPlayerState(p,PLAYER_STATE_RESOURCE_FOOD_USED,GetPlayerState(p,PLAYER_STATE_RESOURCE_FOOD_USED)-4)
endfunction
function init takes nothing returns nothing
set aa=function Aht
set bb=function Bxx
call Kdt(12,$41304c4f,aa)
call TriggerEvaluate(LoadTriggerHandle(RF,12,GetSpellAbilityId()))
endfunction
'''


class Fixture(unittest.TestCase):
    def setUp(self):
        self.rows = tu.extract(FIX, 'fix.j')

    def test_rows(self):
        self.assertEqual([r['spell'] for r in self.rows], ['A0LO'])
        r = self.rows[0]
        self.assertEqual(r['cost_points'], 4)
        self.assertTrue(r['requires_points_check'])
        self.assertEqual(r['inc_abilities'], ['A0HG'])
        self.assertTrue(r['removes_cast_ability'])
        self.assertEqual(r['handler'], 'Aht')

    def test_unregistered_handler_reported_not_dropped(self):
        self.assertEqual(tu.unregistered(FIX), ['Bxx'])

    def test_citations_exact(self):
        lines = FIX.splitlines()
        for c in self.rows[0]['citations']:
            self.assertIn(c['snippet'], lines[c['line'] - 1])


class RealMap(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.rows = tu.load_map_rows()

    def test_all_rows_cost_four_with_check_and_dispatch(self):
        self.assertTrue(self.rows)
        for r in self.rows:
            self.assertEqual(r['cost_points'], 4, r)
            self.assertTrue(r['requires_points_check'], r)
        self.assertEqual(len({r['spell'] for r in self.rows}), len(self.rows))
        self.assertTrue(tu.dispatch_cited())

    def test_casters_from_w3u_abilities(self):
        withcaster = [r for r in self.rows if r['casters']]
        self.assertTrue(withcaster)
        for r in self.rows:
            self.assertIn('combat_effect_status', r)
            self.assertEqual(r['combat_effect_status'], 'unsupported_per_attacker_ability_state')

    def test_h07a_is_boss_challenge_not_trait(self):
        cls = tu.classify_h07a()
        self.assertEqual(len(cls), 7)
        self.assertTrue(all(v['system'] == 'boss_challenge_summon' for v in cls.values()))


if __name__ == '__main__':
    unittest.main()
