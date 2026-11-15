"""Step43 lane H: the rerolled caster is hidden+killed (:58544-:58545) and that death runs no map handler.

Cast path: EVENT_PLAYER_UNIT_SPELL_EFFECT (:85466) -> Yb=gdt :53120-:53122 -> RF row 12 by ability id ->
`call Kdt(12,$41305945,eWt)` :83556 (`eWt=function lCF` :80714) -> lCF :58516-:58561.

lCF, in order:
  :58524  pv[p]==2 -> wCF=0 (:58525) else wCF=2 (:58527)          lumber cost
  :58529  Cv[p]<=0 -> message + holdposition, return              charge gate
  :58535  lumber < wCF -> message + holdposition, return
  :58541  Cv[p]=Cv[p]-1                                           charge spend
  :58542  SetPlayerState(LUMBER, LUMBER-wCF)
  :58544  ShowUnit(DCF,false)
  :58545  KillUnit(DCF)                                           intentional consume
  :58546  loop wCF=Mto(0,41) exitwhen oO[wCF]!=bCF                 redraw until the type changes
  :58550  CreateUnit(Player(p),oO[wCF],TCF,KCF)
  :58551  UnitAddAbility(...,$41305945)                           replacement carries A0YE
  :58552  IssueImmediateOrder(...,"holdposition")
  :58554  Cv[p]<=0 -> SetPlayerAbilityAvailable(...,A0YE,false)

Death dispatch (the residual named at :58544-:58545):
  :85456-:85457  TriggerRegisterAnyUnitEventBJ(mdt,EVENT_PLAYER_UNIT_DEATH) + Condition(gb); gb=Zdt (:79182)
  :34570-:34573  Zdt: TriggerEvaluate(RF row 9 for GetUnitTypeId(GetTriggerUnit())), then TriggerEvaluate(XF)
  :4052-:4057    JcF: the only writer of RF row 9 (TriggerAddCondition on the per-type trigger)
  :78775         XF is created and never gets a condition or an action
The 31 JcF calls (:6948-:6950, :38227, :55643, :62681, :63270, :74282, :81471, :83022-:83026,
:83505-:83531, :83969-:83971) cover 28 distinct rawcodes. No oO raw is among them, and every A0YE
grant draws from nU/CU/HE/oO
(:17600, :33840, :55287, :75140, :58551), which are oO itself or subsets of it. So a rerolled caster's
death fires no map handler: `env.army.remove` is the complete model, not a stub.
"""
import re
import unittest

from ordr import episode as ep
from ordr import trait_use
from test_wildcard_autonomy import auto_env, land_casts

L = trait_use._map_text().split('\n')


def line(n):
    return L[n - 1]


def _raws(pattern):
    return {bytes.fromhex(m.group(1)).decode('latin1') for m in re.finditer(pattern, '\n'.join(L))}


def row9_handlers():
    """Rawcodes with a JcF (RF row 9 = EVENT_UNIT_DEATH class) registration."""
    return _raws(r'call JcF\(\$([0-9a-fA-F]{8}),\w+\)')


def rare_pool():
    return _raws(r'set oO\[\d+\]=\$([0-9a-fA-F]{8})')


def pool_members(name):
    return _raws(r'call UnitPoolAddUnitType\(' + name + r',\$([0-9a-fA-F]{8}),[0-9.]+\)')


class MapFacts(unittest.TestCase):
    def test_the_cost_and_consume_lines(self):
        self.assertIn('if pv[eCF]==2 then', line(58524))
        self.assertIn('set wCF=0', line(58525))
        self.assertIn('set wCF=2', line(58527))
        self.assertIn('if Cv[eCF]<=0 then', line(58529))
        self.assertIn('set Cv[eCF]=Cv[eCF]-1', line(58541))
        self.assertIn('PLAYER_STATE_RESOURCE_LUMBER', line(58542))
        self.assertEqual(line(58544).strip(), 'call ShowUnit(DCF,false)')
        self.assertEqual(line(58545).strip(), 'call KillUnit(DCF)')

    def test_the_redraw_and_replacement(self):
        self.assertEqual(line(58546).strip(), 'loop')
        self.assertIn('set wCF=Mto(0,41)', line(58547))
        self.assertIn('exitwhen oO[wCF]!=bCF', line(58548))
        self.assertIn('CreateUnit(Player(eCF),oO[wCF],TCF,KCF', line(58550))
        self.assertIn('UnitAddAbility(bj_lastCreatedUnit,$41305945)', line(58551))
        self.assertIn('"holdposition"', line(58552))
        self.assertIn('SetPlayerAbilityAvailable(Player(eCF),$41305945,false)', line(58555))

    def test_registration_points_at_lcf(self):
        self.assertIn('call Kdt(12,$41305945,eWt)', line(83556))
        self.assertIn('set eWt=function lCF', line(80714))
        self.assertIn('function lCF takes nothing returns nothing', line(58516))

    def test_death_dispatch_is_zdt_and_xf_is_empty(self):
        self.assertIn('TriggerRegisterAnyUnitEventBJ(mdt,EVENT_PLAYER_UNIT_DEATH)', line(85456))
        self.assertIn('TriggerAddCondition(mdt,Condition(gb))', line(85457))
        self.assertIn('set gb=function Zdt', line(79182))
        self.assertIn('TriggerEvaluate(LoadTriggerHandle(RF,9,GetUnitTypeId(GetTriggerUnit())))', line(34571))
        self.assertIn('TriggerEvaluate(XF)', line(34572))
        self.assertIn('set XF=CreateTrigger()', line(78775))
        self.assertFalse(any('TriggerAddCondition(XF' in l or 'TriggerAddAction(XF' in l for l in L),
                         'XF would carry a death side effect if a condition/action were added')

    def test_no_rare_type_has_a_death_handler(self):
        handlers, pool = row9_handlers(), rare_pool()
        self.assertEqual(len(pool), 43)
        self.assertTrue(handlers, 'the row-9 registrations must be found')
        self.assertEqual(sorted(pool & handlers), [],
                         'a rare type with a row-9 handler would make the caster death consequential')

    def test_a0ye_is_only_granted_to_rare_pool_types(self):
        pool = rare_pool()
        self.assertEqual(pool_members('nU'), pool)              # nU is exactly oO (:17600 draws nU)
        self.assertLessEqual(pool_members('CU'), pool)          # :33840
        self.assertLessEqual(pool_members('HE'), pool)          # :55287
        self.assertNotIn('$41305945', '\n'.join(
            [line(17603), line(55289)]))                        # the else branches do not add A0YE
        grants = [i for i, l in enumerate(L, 1) if 'UnitAddAbility(bj_lastCreatedUnit,$41305945)' in l]
        self.assertEqual(grants, [17600, 33840, 55287, 58551, 75140])

    def test_the_generic_death_conditions_only_record_the_event(self):
        # gg/Zg/Xg map EVENT_PLAYER_UNIT_DEATH to QlF/RdF/ryF; each copies player/unit/killer into the
        # round-event slots and returns false - no unit action.
        for fn, n in (('QlF', 25396), ('RdF', 26763), ('ryF', 69238)):
            self.assertIn(f'function {fn} takes nothing returns boolean', line(n))
            body = '\n'.join(L[n:n + 8])
            self.assertIn('return false', body)
            self.assertNotRegex(body.replace('YX', '').replace('MX', '').replace('wR', ''),
                                r'CreateUnit|KillUnit|UnitAddAbility|SetPlayerState|RemoveUnit')


class Runtime(unittest.TestCase):
    def test_the_replacement_death_leaves_the_death_budget_alone(self):
        # SPELL_EFFECT only lands on a round-combat tick (env._cast_tick), so the cast must run in combat.
        env = auto_env(1000, mode='event')
        env.res['wood'] = 10
        unit = ep.make_attacker(ep.OO[0])
        unit.abilities = frozenset({'A0YE'})
        env.army.append(unit)
        env._ensure_ids()
        env.step('advance')
        self.assertEqual(env.observe()['phase'], 'combat')
        deaths, charges, wood = env.deaths, env.rare_reroll_charges, env.res['wood']
        # lCF :58546-:58549 redraws until the type changes, so the first draw (index 0 = oO[0], the
        # caster's own type) must be followed by a different index; the OI for Mto(0,41)==i is
        # (i+0.5)/42 * $7fffffff.
        seq = [int((i + 0.5) / 42 * 0x7FFFFFFF) for i in (0, 5)]
        env.yto_state = type('O', (), {'seed': 0, 'step': lambda self: seq.pop(0) if seq else 0})()
        ok = env.step(f'reroll:{unit.uid}')[3]
        self.assertTrue(ok['accepted'], ok)
        land_casts(env)
        self.assertNotIn(unit, env.army)
        self.assertEqual(env.deaths, deaths, 'no map death handler for a rare type: the budget cannot move')
        self.assertEqual(env.rare_reroll_charges, charges - 1)
        self.assertEqual((env.res['wood'], wood), (wood - 2, 10))
        self.assertTrue(any('A0YE' in a.abilities for a in env.army))


if __name__ == '__main__':
    unittest.main()
