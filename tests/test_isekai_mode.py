"""The 이세계 (isekai) mode: off by default, hell+ only, and its gambling draw is reproducible.

Source (waves/ordr-2331-rules/unpack/war3map-recovered.j):

  :405    boolean dx=false                     the mode flag
  :17827  if Lp<4 then                         the picker refuses below 지옥: :17828 prints
          "지옥 난이도 이상에서만 모드를 선택할 수 있습니다" and :17829 returns
  :17840  elseif GetTriggerUnit()==Ls then     Ls is the 이세계 toggle unit, rp[2] flips :17841-:17848
  :17846  "... [이세계모드] 게임에 이세계 유닛이 추가되며 도박소에 이세계 도박이 활성화됩니다."
  :5173   if rp[2]then -> :5176-:5179 SetPlayerTechResearched($52303050 = R00P), :5180 set dx=true,
          :5181 call TriggerEvaluate(IQ)  (IQ's condition is ISF, :84050)
  :15993  function ISF: creates 14 `wv[0..13]` units for Player(7) - the display board
  :13678  set wv[0]=$68303655 .. :13691 set wv[13]=$68303658
  :83228  call Kdt(13,$48304157,sxt)           selling H0AW fires the draw (sxt=function wnF :80581)
  :75128  set KnF=15                           base success threshold
  :75135  set KnF=15+Bx[MnF]                   리스크헷지 (pv==2) adds Bx
  :75137  if Mto(1,$64)>KnF then               FAIL branch; success needs <= KnF
  :75143  fail consolation CreateUnit(...,$68303647)  = h06G
  :75154  success CreateUnit(...,wv[Mto(0,13)],...)   = one of the 14

rp[1] (:17832-:17839) is a DIFFERENT mode (변질모드) and is not touched here.

THE ACQUISITION PATH. The 14 have no `useu`/`utra` entry in war3map.w3u, so no shop sells or trains
them, and the ISF board gives them to Player(7), not to the player. The player's only path is the
H0AW stock item in Vs[p]: buying it fires wnF, which hides+kills the dummy (:75130-:75131),
decrements stock Hx[p] (:75132), and rolls. wnF itself has no dx test - the gate is the ITEM:
w3u H0AW has ureq='R00P', and R00P is researched only inside the rp[2] activation block
(:5176-:5179). So mode off => the item cannot be learned => the gamble is unavailable.

The `SaveInteger(Ik,Hj,Bj,$68303655)` block at :48384 is the recipe-graph key table (Bj is a
per-recipe slot index): it registers these units as recipe COMPONENTS, it does not sell them.
"""
from __future__ import annotations

import unittest

from ordr import episode as ep
from ordr import objects
from ordr import quest_source as QS
from ordr.env import EpisodeEnv
from ordr.fidelity import FidelityConfig
from ordr.objects import UNPACK
from ordr.rules import Difficulty

ISEKAI_RAWCODES = ['h06U', 'h06V', 'h070', 'h06T', 'h09L', 'h06Z', 'h073', 'h09K',
                   'h06Y', 'h071', 'h072', 'h06W', 'h065', 'h06X']
HELD = FidelityConfig(wisp_track='held')


def script() -> str:
    return (UNPACK / 'war3map-recovered.j').read_bytes().decode('utf-8', 'replace')


def ise_env(seed=1000, difficulty=Difficulty.NIGHTMARE, mode='isekai'):
    env = EpisodeEnv()
    env.reset(seed, difficulty, mode=mode, config=HELD, control_mode='policy')
    return env


class ScriptedDraw:
    """TEST-ONLY: returns the given Mto values in draw order and records the (lo,hi) bands asked for."""

    def __init__(self, values):
        self.values = list(values)
        self.calls = []

    def __call__(self, lo, hi):
        self.calls.append((lo, hi))
        value = self.values.pop(0)
        assert lo <= value <= hi, (lo, hi, value)
        return value


class TheModeIsOffByDefault(unittest.TestCase):
    def test_default_episode_says_off(self):
        env = EpisodeEnv()
        env.reset(1000, Difficulty.NIGHTMARE, config=HELD, control_mode='policy')
        self.assertFalse(env.isekai)
        self.assertEqual(env.mode, 'off')

    def test_observe_reports_it(self):
        env = EpisodeEnv()
        env.reset(1000, Difficulty.NIGHTMARE, config=HELD, control_mode='policy')
        obs = env.observe()
        self.assertIs(obs['isekai'], False)
        self.assertTrue(obs['isekai_contract']['toggle'].startswith('rp[2] :17840-:17848'))

    def test_mode_off_has_no_gamble(self):
        env = EpisodeEnv()
        env.reset(1000, Difficulty.NIGHTMARE, config=HELD, control_mode='policy')
        env.h0aw_tickets, env.res['gold'], env.res['wood'] = 5, 10 ** 6, 50
        self.assertEqual(env.mask()['isekai_gamble'], 'unavailable')
        self.assertFalse(env.step('isekai_gamble')[3]['accepted'])

    def test_an_unknown_mode_is_rejected(self):
        with self.assertRaises(ValueError):
            EpisodeEnv().reset(1000, Difficulty.NIGHTMARE, mode='bogus', control_mode='policy')


class TheModeIsHellOnly(unittest.TestCase):
    def test_below_hell_raises(self):
        for difficulty in (Difficulty.EASY, Difficulty.NORMAL, Difficulty.HARD):
            with self.assertRaises(ValueError, msg=difficulty.name):
                EpisodeEnv().reset(1000, difficulty, mode='isekai', control_mode='policy')

    def test_hell_and_above_accept_it(self):
        for difficulty in (Difficulty.HELL, Difficulty.GOD, Difficulty.NIGHTMARE):
            self.assertTrue(ise_env(difficulty=difficulty).isekai, difficulty.name)


class TheGambleAppearsOnlyWithTheMode(unittest.TestCase):
    def test_mask_entry_tracks_the_mode(self):
        on = ise_env()
        on.h0aw_tickets, on.res['gold'], on.res['wood'] = 2, 10 ** 6, 50
        self.assertEqual(on.mask()['isekai_gamble'], 'allowed')
        off = ise_env(mode='off')
        off.h0aw_tickets, off.res['gold'], off.res['wood'] = 2, 10 ** 6, 50
        self.assertEqual(off.mask()['isekai_gamble'], 'unavailable')

    def test_needs_a_ticket_and_the_sale_price(self):
        env = ise_env()
        env.h0aw_tickets, env.res['gold'], env.res['wood'] = 0, 10 ** 6, 50
        self.assertEqual(env.mask()['isekai_gamble'], 'unavailable')
        env.h0aw_tickets = 1
        self.assertEqual(env.mask()['isekai_gamble'], 'allowed')
        env.res['gold'] = ep.H0AW_GOLD - 1
        self.assertEqual(env.mask()['isekai_gamble'], 'unavailable')
        env.res['gold'] = ep.H0AW_GOLD
        env.res['wood'] = ep.H0AW_WOOD - 1
        self.assertEqual(env.mask()['isekai_gamble'], 'unavailable')


class TheDrawIsReproducible(unittest.TestCase):
    """Both branches pinned by a stubbed roll, driven twice on the same seed."""

    def _run(self, seed, values):
        env = ise_env(seed)
        env.h0aw_tickets, env.res['gold'], env.res['wood'] = 1, 10 ** 6, 50
        stub = ScriptedDraw(values)
        env._isekai_mto = stub              # same band signature as the shared-OI draw
        before = list(env.army)
        obs, _reward, _done, info = env.step('isekai_gamble')
        self.assertTrue(info['accepted'], info)
        gained = [a.raw for a in env.army[len(before):]]
        return env, gained, stub

    def test_success_grants_one_of_the_fourteen(self):
        for _ in range(2):                   # the same seed twice must give the same answer
            env, gained, stub = self._run(1000, [5, 3])      # <=15 -> success, then wv index 3
            self.assertEqual(gained, [ISEKAI_RAWCODES[3]])
            self.assertEqual(stub.calls, [(1, 100), (0, 13)])
            self.assertEqual((env.isekai_rolls, env.isekai_successes), (1, 1))
            self.assertEqual(env.h0aw_tickets, 0)
            self.assertEqual((env.res['gold'], env.res['wood']), (10 ** 6 - ep.H0AW_GOLD, 50 - ep.H0AW_WOOD))

    def test_success_covers_the_whole_wv_band(self):
        self.assertEqual(self._run(1000, [1, 13])[1], [ISEKAI_RAWCODES[13]])
        self.assertEqual(self._run(1000, [15, 0])[1], [ISEKAI_RAWCODES[0]])   # 15 is still a success (:75137 uses >)

    def test_failure_grants_only_the_consolation(self):
        env, gained, stub = self._run(1000, [16])            # > 15 -> fail
        self.assertEqual(gained, [ep.ISEKAI_FAIL_UNIT])
        self.assertEqual(stub.calls, [(1, 100)])             # no wv pick on the fail branch
        self.assertEqual((env.isekai_rolls, env.isekai_successes), (1, 0))
        self.assertEqual(env.h0aw_tickets, 0)

    def test_two_runs_on_the_same_seed_agree(self):
        self.assertEqual(self._run(1000, [16])[1], self._run(1000, [16])[1])

    def test_pv2_fail_banks_fifteen(self):
        raw, branch, bx = ep.isekai_draw(ScriptedDraw([16]), pv=2, bx=0)       # :75135 KnF=15, :75148 bx+=15
        self.assertEqual((branch, raw, bx), ('fail', ep.ISEKAI_FAIL_UNIT, 15))
        raw, branch, bx = ep.isekai_draw(ScriptedDraw([16, 4]), pv=2, bx=15)   # KnF=30 -> 16 succeeds, bx=0
        self.assertEqual((branch, raw, bx), ('unit', ep.ISEKAI_UNITS[4], 0))

    def test_the_env_carries_bx_across_gambles(self):
        env = ise_env(seed=1000)
        env.pv = 2
        env.h0aw_tickets, env.res['gold'], env.res['wood'] = 2, 10 ** 6, 50
        rolls = [16, 31]                 # > KnF=15, then > KnF=30 -> both fail, bx climbs by 15 each time
        env._isekai_mto = lambda lo, hi: rolls.pop(0) if lo == 1 else 0
        env.step('isekai_gamble')
        self.assertEqual(env.isekai_bx, 15)
        self.assertEqual(env.observe()['isekai_contract']['bx'], 15)
        env.step('isekai_gamble')
        self.assertEqual(env.isekai_bx, 30)

    def test_pv1_fail_can_pay_the_casino_unit(self):
        raw, branch, _bx = ep.isekai_draw(ScriptedDraw([16, 1, 7]), pv=1)     # :75138/:75139
        self.assertEqual((branch, raw), ('casino', ep.OO[7]))
        raw, branch, _bx = ep.isekai_draw(ScriptedDraw([16, 2]), pv=1)        # Mto(1,2)!=1 -> consolation
        self.assertEqual((branch, raw), ('fail', ep.ISEKAI_FAIL_UNIT))

    def test_the_draw_never_touches_the_python_rng(self):
        env = ise_env(seed=1000)
        self.assertEqual(env.profile, 'compat')
        env.h0aw_tickets, env.res['gold'], env.res['wood'] = 1, 10 ** 6, 50
        state, seed0 = env.rng.getstate(), env.yto_state.seed
        env.step('isekai_gamble')
        self.assertEqual(env.rng.getstate(), state, 'python rng must not advance')
        self.assertNotEqual(env.yto_state.seed, seed0, 'the shared OI must advance')

    def test_the_draw_consumes_exactly_the_map_draws(self):
        env = ise_env(seed=1000)
        env.h0aw_tickets, env.res['gold'], env.res['wood'] = 1, 10 ** 6, 50
        ref = QS.RollState(env.yto_state.seed)
        arm0 = len(env.army)
        env.step('isekai_gamble')
        raw, _branch, _bx = ep.isekai_draw(lambda lo, hi: ep._shared_mto(ref, lo, hi), pv=0, bx=0)
        self.assertEqual(env.yto_state.seed, ref.seed)
        self.assertEqual([a.raw for a in env.army[arm0:]], [raw])


class TheCasinoTopsUpTheStock(unittest.TestCase):
    """The other implemented consumer: :5592-:5596 Hx = 2*Hx + iE, capped by usma 16."""

    def test_tops_up_only_with_the_mode(self):
        on = ise_env(seed=1000)
        on.r, on.isekai_rolls = 20, 3
        self.assertTrue(on.step('navi:PPo:1')[3]['accepted'])
        self.assertEqual(on.h0aw_tickets, 3)                 # :5594 2*0 + 3
        off = ise_env(seed=1000, mode='off')
        off.r, off.isekai_rolls = 20, 3
        self.assertTrue(off.step('navi:PPo:1')[3]['accepted'])
        self.assertEqual(off.h0aw_tickets, 0)                # no dx branch, no stock added

    def test_cap_is_the_item_stock_max(self):
        env = ise_env(seed=1000)
        env.r, env.h0aw_tickets, env.isekai_rolls = 20, 16, 16
        env.step('navi:PPo:1')
        self.assertEqual(env.h0aw_tickets, ep.H0AW_CAP)      # :5595 AddUnitToStock(...,16)
        self.assertEqual(ep.H0AW_CAP, 16)

    def test_ticket_then_roll_moves_the_counters(self):
        env = ise_env(seed=1000)
        env.r, env.isekai_rolls = 20, 2
        env.step('navi:PPo:1')
        self.assertEqual(env.h0aw_tickets, 2)
        env.res['gold'], env.res['wood'] = 10 ** 6, 50
        env.step('isekai_gamble')
        self.assertEqual((env.h0aw_tickets, env.isekai_rolls), (1, 3))
        self.assertEqual(env.observe()['isekai_contract']['rolls'], 3)


class TheMapLinesExist(unittest.TestCase):
    def test_threshold_and_fail_test(self):
        text = script()
        self.assertIn('set KnF=15', text)                    # :75128
        self.assertIn('if Mto(1,$64)>KnF then', text)        # :75137
        self.assertIn('set KnF=15+Bx[MnF]', text)            # :75135

    def test_board_hell_gate_and_activation(self):
        text = script()
        self.assertIn('function ISF takes nothing returns nothing', text)   # :15993
        self.assertIn('local integer VCF=14', text)                          # :15995
        self.assertIn('if Lp<4 then', text)                                  # :17827
        self.assertIn('지옥 난이도 이상에서만 모드를 선택할 수 있습니다', text)      # :17828
        self.assertIn('boolean dx=false', text)                              # :405
        self.assertIn('set dx=true', text)                                   # :5180
        self.assertIn('call Kdt(13,$48304157,sxt)', text)                    # :83228 (H0AW sale fires wnF)
        self.assertIn('set sxt=function wnF', text)                          # :80581
        self.assertIn('call TriggerEvaluate(IQ)', text)                      # :5181

    def test_fourteen_board_units_decode(self):
        text = script()
        for i, raw in enumerate(ISEKAI_RAWCODES):
            hexcode = raw.encode('latin-1').hex()
            self.assertIn(f'set wv[{i}]=$6{hexcode[1:]}', text, raw)
        self.assertEqual(list(ep.ISEKAI_UNITS), ISEKAI_RAWCODES)
        self.assertEqual(ep.h0aw_pool(), ISEKAI_RAWCODES)

    def test_the_mode_gate_is_the_items_own_requirement(self):
        """R00P is researched only inside the rp[2] activation block, and H0AW requires it."""
        fields = objects.read_unit_fields((objects.UNPACK / 'war3map.w3u').read_bytes())
        self.assertEqual(fields['H0AW']['ureq'], 'R00P')
        lines = script().split('\n')
        gate = next(i for i, ln in enumerate(lines, 1) if ln.strip() == 'if rp[2]then' and i > 5000)
        research = [i for i, ln in enumerate(lines, 1) if '$52303050,1)' in ln]
        self.assertEqual(gate, 5173)                                     # :5173 activation block
        self.assertEqual((research[0], research[-1]), (5176, 5179))       # R00P research
        self.assertIn('set dx=true', lines[5179])                        # :5180

    def test_constants_match_the_script(self):
        self.assertEqual(ep.ISEKAI_SUCCESS, 15)              # :75128
        self.assertEqual(ep.ISEKAI_HEDGE, 15)                # :75148
        self.assertEqual(ep.ISEKAI_FAIL_UNIT, 'h06G')        # :75143 $68303647
        self.assertEqual(ep.ISEKAI_EXCHANGE_COST, 20)        # :69842


class TheUnitsAreNotOnSale(unittest.TestCase):
    """The acquisition path is the H0AW sale callback, not a shop entry: prove the 14 have no seller."""

    def test_no_shop_sells_or_trains_them(self):
        fields = objects.read_unit_fields((objects.UNPACK / 'war3map.w3u').read_bytes())
        for raw in ISEKAI_RAWCODES:
            self.assertEqual(fields[raw].get('useu'), None, raw)
            self.assertEqual(fields[raw].get('utra'), None, raw)
        sellers = [name for name, d in fields.items()
                   if any(raw in str(d.get('useu') or '') for raw in ISEKAI_RAWCODES)]
        self.assertEqual(sellers, [])


if __name__ == '__main__':
    unittest.main()
