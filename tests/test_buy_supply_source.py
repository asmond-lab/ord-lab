"""buy_supply against OCF :22425-:22469, plus the w3u object fields that set its price and stock.

Registration: `call Kdt(13,$68304158,Wxt)` at :83276 with `set Wxt=function OCF` at :80584, so the
supply item h0AX ($68304158) is handled by OCF.

OCF body, in order:
  :22433  ShowUnit(vCF,false)
  :22434  KillUnit(vCF)                                  the sold token is consumed
  :22435  SetPlayerState(GOLD) += 30                     the refund
  :22436  if Mto(1,$3e8)<=10 then  -> CreateUnit($68303630) at GetStartLocation   (h060, 1.0%)
  :22446  elseif Mto(1,$64)<=50 then ACF=uv[Mto(1,9)] -> CreateUnit at ko/no       (UV, 50%)
          (that branch also adds $4130544a or $41303759 depending on Ao[xCF])
  :22456  else ACF=tO[Mto(0,12)] -> CreateUnit at GetRectCenter(Oj[xCF])          (TO, remainder)
  every branch prints "물품 지원으로 ... 획득!"

Object data for h0AX (war3map.w3u): ugol=100 (price), usma=2 (stock), usrg=3600 (restock seconds).
`usrg` is not modelled: 3600s is far longer than any episode, so the two units never come back and the
env's `SUPPLY_STOCK = 2` with no regeneration is exact for this episode length. That is a stated scope
choice, not a silent omission, and this test pins it.
"""
import unittest
from pathlib import Path

from ordr import action_audit as A
from ordr import episode as ep
from ordr.env import EpisodeEnv
from ordr.fidelity import FidelityConfig
from ordr.objects import UNPACK, read_unit_fields
from ordr.rules import Difficulty

SCRIPT = Path(__file__).resolve().parent.parent / 'waves' / 'ordr-2331-rules' / 'unpack' / 'war3map-recovered.j'


class SupplyObjectFields(unittest.TestCase):
    def test_price_stock_and_restock_come_from_the_unit_object(self):
        f = read_unit_fields((UNPACK / 'war3map.w3u').read_bytes())['h0AX']
        self.assertEqual(f['ugol'], ep.SUPPLY_COST, 'price must equal the object ugol')
        self.assertEqual(f['usma'], ep.SUPPLY_STOCK, 'stock must equal the object usma')
        self.assertEqual(f['usrg'], 3600)

    def test_restock_is_out_of_scope_by_arithmetic_not_by_omission(self):
        f = read_unit_fields((UNPACK / 'war3map.w3u').read_bytes())['h0AX']
        self.assertGreater(int(f['usrg']), 41 * 30, 'the easy clear round times the longest plausible round length')
        env = EpisodeEnv()
        env.reset(1000, Difficulty.EASY, control_mode='policy', profile='autonomous',
                  config=FidelityConfig(wisp_track='held'))
        self.assertEqual(env.stock, 2)
        self.assertFalse(hasattr(env, 'stock_timer'), 'no restock clock exists; none is needed at this horizon')


class SupplyHandlerAgainstSource(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.lines = SCRIPT.read_text(encoding='utf-8', errors='replace').splitlines()
        cls.ocf = '\n'.join(cls.lines[22425 - 1:22469])

    def test_the_refund_is_thirty_gold(self):
        self.assertIn('PLAYER_STATE_RESOURCE_GOLD)+30', self.ocf)
        self.assertEqual(ep.SUPPLY_REFUND, 30)

    def test_the_three_branches_are_the_three_modelled_branches(self):
        self.assertIn('if Mto(1,$3e8)<=10 then', self.ocf)
        self.assertIn('$68303630', self.ocf)
        self.assertIn('if Mto(1,$64)<=50 then', self.ocf)
        self.assertIn('uv[Mto(1,9)]', self.ocf)
        self.assertIn('tO[Mto(0,12)]', self.ocf)

    def test_the_model_uses_the_same_ranges(self):
        import inspect
        src = inspect.getsource(ep.supply_pick)
        self.assertIn('1, 1000', src)
        self.assertIn('<= 10', src)
        self.assertIn('1, 100', src)
        self.assertIn('<= 50', src)
        self.assertIn('UV[', src)
        self.assertIn('TO[', src)

    def test_special_is_the_same_rawcode_as_the_source(self):
        self.assertEqual(bytes.fromhex('68303630').decode('latin1'), ep.SHIP)

    def test_the_special_branch_announces_separately_from_the_join(self):
        self.assertEqual(self.ocf.count('物품 지원으로 "+GetUnitName'), 0)
        self.assertEqual(self.ocf.count('+GetUnitName(pCF)+" 획득!"'), 2,
                         'once inside the 1-in-1000 special branch (:22440) and once after the branch join (:22466)')

    def test_buying_spends_stock_and_pays_the_refund(self):
        env = EpisodeEnv()
        env.reset(1000, Difficulty.EASY, control_mode='policy', profile='autonomous',
                  config=FidelityConfig(wisp_track='held'))
        env.res['gold'] = ep.SUPPLY_COST
        before_army = len(env.army)
        _, _r, _d, info = env.step('buy_supply')
        self.assertTrue(info['accepted'])
        self.assertEqual(env.res['gold'], ep.SUPPLY_REFUND)
        self.assertEqual(env.stock, ep.SUPPLY_STOCK - 1)
        self.assertEqual(len(env.army), before_army + 1)


class WoodPurchaseAgainstSource(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.lines = SCRIPT.read_text(encoding='utf-8', errors='replace').splitlines()

    def _region(self, lo, hi):
        return '\n'.join(self.lines[lo - 1:hi])

    def test_the_handler_is_qmt_not_loo(self):
        self.assertIn('call Kdt(13,$6830414b,qst)', self._region(83083, 83083))
        self.assertIn('set qst=function qMt', self._region(80574, 80574))
        self.assertIn('call Kdt(13,$4830415a,oxt)', self._region(83086, 83086))
        self.assertIn('set oxt=function Loo', self._region(80577, 80577))

    def test_one_lumber_per_purchase_and_a_stock_decrement(self):
        body = self._region(65504, 65515)
        self.assertIn('PLAYER_STATE_RESOURCE_LUMBER)+1', body)
        self.assertIn('set w[BMt]=w[BMt]-1', body)
        self.assertNotIn('RESOURCE_GOLD', body, 'the shop charges the price; the handler does not')

    def test_the_initial_stock_is_the_graduation_grant_of_five(self):
        self.assertIn('set w[Uoo]=w[Uoo]+5', self._region(19766, 19768))
        self.assertEqual(ep.WOOD_BUY_STOCK, 5)

    def test_the_price_and_cap_come_from_the_object(self):
        f = read_unit_fields((UNPACK / 'war3map.w3u').read_bytes())['h0AK']
        self.assertEqual(f['ugol'], ep.WOOD_BUY_COST)
        self.assertEqual(f['usma'], 7, 'the AddUnitToStock cap, which must be >= the grant of 5')
        self.assertGreaterEqual(int(f['usma']), ep.WOOD_BUY_STOCK)

    def test_buying_wood_moves_one_unit_of_lumber(self):
        env = EpisodeEnv()
        env.reset(1000, Difficulty.EASY, control_mode='policy', profile='autonomous',
                  config=FidelityConfig(wisp_track='held'))
        env.graduated = True
        env.wood_stock = 5
        env.res['gold'] = ep.WOOD_BUY_COST
        wood0 = env.res['wood']
        _, _r, _d, info = env.step('buy_wood')
        self.assertTrue(info['accepted'])
        self.assertEqual(env.res['wood'], wood0 + 1)
        self.assertEqual(env.res['gold'], 0)
        self.assertEqual(env.wood_stock, 4)


class RarePurchaseAgainstSource(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.lines = SCRIPT.read_text(encoding='utf-8', errors='replace').splitlines()

    def _body(self):
        return '\n'.join(self.lines[17589 - 1:17611])

    def test_the_branch_roll_and_the_two_pools(self):
        body = self._body()
        self.assertIn('if Mto(1,$64)<=99 then', body)
        self.assertIn('PlaceRandomUnit(nU', body)
        self.assertIn('PlaceRandomUnit(kU', body)

    def test_a0ye_is_added_only_on_the_nu_branch_and_not_to_h05x(self):
        body = self._body()
        self.assertIn('GetUnitTypeId(bj_lastCreatedUnit)!=$68303558', body)
        self.assertIn('UnitAddAbility(bj_lastCreatedUnit,$41305945)', body)
        self.assertEqual(bytes.fromhex('68303558').decode('latin1'), 'h05X')

    def test_the_model_draws_the_same_threshold(self):
        import inspect
        src = inspect.getsource(ep.rare_pick_branch)
        self.assertIn('randint(1, 100)', src)
        self.assertIn('<= 99', src)
        self.assertIn("pool(\"nU\")", src)
        self.assertIn("pool(\"kU\")", src)

    def test_holding_position_is_issued_in_the_source(self):
        self.assertIn('IssueImmediateOrder(bj_lastCreatedUnit,"holdposition")', self._body())


class HighGambleAgainstSource(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.lines = SCRIPT.read_text(encoding='utf-8', errors='replace').splitlines()

    def _body(self):
        return '\n'.join(self.lines[19737 - 1:19770])

    def test_the_success_and_failure_ranges(self):
        body = self._body()
        self.assertIn('if Mto(1,$64)>30 then', body)
        self.assertIn('Mto($1f4,$1194)', body)
        self.assertIn('Mto($12c,$190)', body)
        self.assertEqual((0x1f4, 0x1194, 0x12c, 0x190), (500, 4500, 300, 400))

    def test_the_cap_is_the_hex_the_source_compares(self):
        self.assertIn('Vp[Uoo]>=$88b8', self._body())
        self.assertEqual(0x88b8, ep.HIGH_CAP)

    def test_the_object_fields_match_the_constants(self):
        f = read_unit_fields((UNPACK / 'war3map.w3u').read_bytes())['H0AZ']
        self.assertEqual(f['ugol'], ep.HIGH_COST)
        self.assertEqual(f['usma'], ep.HIGH_STOCK)
        self.assertEqual(f['usrg'], ep.HIGH_RESTOCK)

    def test_the_accumulator_takes_the_payout_not_the_net(self):
        body = self._body()
        self.assertIn('set Vp[Uoo]=Vp[Uoo]+Joo', body)
        self.assertNotIn('Vp[Uoo]=Vp[Uoo]+Joo-', body)

    def test_the_model_rolls_the_same_way(self):
        import inspect
        src = inspect.getsource(ep.high_gamble)
        self.assertIn('1, 100', src)
        self.assertIn('30', src)


class CheapGambleAgainstSource(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.lines = SCRIPT.read_text(encoding='utf-8', errors='replace').splitlines()

    def _body(self):
        return '\n'.join(self.lines[10747 - 1:10763])

    def test_the_threshold_and_both_payout_ranges(self):
        body = self._body()
        self.assertIn('if Mto(1,$64)>25 then', body)
        self.assertIn('Mto(10,50)', body)
        self.assertIn('Mto(3,5)', body)

    def test_the_model_matches_the_source_branch(self):
        import inspect
        src = inspect.getsource(ep.cheap_gamble)
        self.assertIn('randint(1, 100) > 25', src)
        self.assertIn('randint(10, 50)', src)
        self.assertIn('randint(3, 5)', src)

    def test_the_object_has_a_price_and_restock_but_no_stock_field(self):
        f = read_unit_fields((UNPACK / 'war3map.w3u').read_bytes())['h06F']
        self.assertEqual(f['ugol'], ep.CHEAP_COST)
        self.assertEqual(f['usrg'], int(ep.CHEAP_RESTOCK))
        self.assertNotIn('usma', f, 'the map sets no usma for h06F, so stock 1 is the engine default')

    def test_the_token_is_consumed(self):
        body = self._body()
        self.assertIn('ShowUnit(Soo,false)', body)
        self.assertIn('KillUnit(Soo)', body)


class RecycleAgainstSource(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.lines = SCRIPT.read_text(encoding='utf-8', errors='replace').splitlines()

    def test_the_third_sale_rule_is_a_modulo_of_the_counter(self):
        body = '\n'.join(self.lines[13251 - 1:13270])
        self.assertIn('set Wo[c5o]=Wo[c5o]+1', body)
        self.assertIn('if P5o-P5o/3*3==0 then', body)
        self.assertIn('call yEt(Player(c5o),1)', body)

    def test_the_lumber_roll_is_thirty_five_percent(self):
        body = '\n'.join(self.lines[13251 - 1:13270])
        self.assertIn('if Mto(1,$64)<=35 then', body)

    def test_the_model_uses_the_same_three_step_cycle(self):
        import inspect
        src = inspect.getsource(EpisodeEnv._recycle)
        self.assertIn('recycled % 3 == 0', src)
        self.assertIn('_mto(1, 100) <= 35', src)

    def test_the_quest_threshold_is_nine(self):
        body = '\n'.join(self.lines[8652 - 1:8665])
        self.assertIn('if Wo[ndo]>=9 then', body)
        self.assertIn('if Wk[ndo] and opo(', body)

    def test_the_quest_gate_has_no_profile_term(self):
        import inspect
        src = inspect.getsource(EpisodeEnv._recycle)
        self.assertNotIn("profile != 'autonomous'", src,
                         'the source gates on Wk[ndo] only; a profile term is not a source rule')
        self.assertIn('_recycle_quest_active', src)
        helper = inspect.getsource(EpisodeEnv._recycle_quest_active)
        self.assertIn('Cdo :8652-:8665', helper)

    def test_the_quest_check_runs_on_every_sale_not_only_thirds(self):
        import inspect
        src = inspect.getsource(EpisodeEnv._recycle)
        tail = src.split('% 3 == 0', 1)[1]
        self.assertIn('recycled >= 9', tail)

    def test_with_the_ability_the_unit_is_consumed_and_counted(self):
        from ordr import unit_state as US
        env = EpisodeEnv()
        env.reset(1000, Difficulty.EASY, control_mode='policy', profile='autonomous',
                  config=FidelityConfig(wisp_track='held'))
        victim = env.army[0]
        victim.abilities = frozenset(set(victim.abilities) | {'A09G'})
        self.assertTrue(US.has_ability(victim, 'A09G'))
        mask = env.mask()
        self.assertEqual(mask['recycle'], 'unavailable',
                         'the uid-less form is not a map action; G5o needs a chosen caster')
        self.assertEqual(mask[f'recycle:{victim.uid}'], 'allowed')
        before = len(env.army)
        _o, _r, _d, info = env.step(f'recycle:{victim.uid}')
        self.assertTrue(info['accepted'])
        self.assertEqual(len(env.army), before - 1)
        self.assertEqual(env.recycled, 1)


if __name__ == '__main__':
    unittest.main()
