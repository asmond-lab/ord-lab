"""The four gamble handlers against war3map-recovered.j, line by line.

Each family in `ordr.action_audit.families()` was `unknown` until its handler body was read end to end.
This file pins the branch order and the payout constants so a later edit cannot reorder a draw or move a
threshold without a failing test. The source lines are re-read from the recovered script on every run,
so the test fails if the script itself changes underneath it.

  dnF :49507  h06B: Mto(1,$64)<=15 fail, Mto(1,$64)<=2 ship, Mto(1,$64)<=50 uv[Mto(1,9)], else pool
  ICF :15600  h06C: Mto(1,$64)<=30 fail, Mto(1,$3e8)<=45 ship, else pool JU
  YnF :33784  h06D: Mto(1,$64)<=30 fail (+LUMBER when pv==2), pv!=1 and Mto<=4 h05X, then XnF (0 for pv==1 else 50)
"""
import inspect
import unittest
from pathlib import Path

from ordr import episode as ep
from ordr.objects import UNPACK, read_unit_fields

SCRIPT = Path(__file__).resolve().parent.parent / 'waves' / 'ordr-2331-rules' / 'unpack' / 'war3map-recovered.j'


class GambleHandlers(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.lines = SCRIPT.read_text(encoding='utf-8', errors='replace').splitlines()

    def region(self, lo, hi):
        return '\n'.join(self.lines[lo - 1:hi])

    def test_h06b_branch_order_and_thresholds(self):
        body = self.region(49507, 49560)
        self.assertIn('if Mto(1,$64)<=15 then', body)
        self.assertIn('if Mto(1,$64)<=2 then', body)
        self.assertIn('if Mto(1,$64)<=50 then', body)
        self.assertIn('uv[Mto(1,9)]', body)
        self.assertIn('$68303630', body)

    def test_h06b_model_draws_the_same_order(self):
        src = inspect.getsource(ep.gamble_pick)
        self.assertLess(src.index('<= 15'), src.index('<= 2'))
        self.assertLess(src.index('<= 2'), src.index('<= 50'))
        self.assertIn('UV[', src)
        self.assertIn('pool("UU")', src)

    def test_h06c_uses_its_own_thousand_sided_ship_roll(self):
        body = self.region(15600, 15640)
        self.assertIn('if Mto(1,$64)<=30 then', body)
        self.assertIn('Mto(1,$3e8)<=45', body)
        src = inspect.getsource(ep.mid_gamble)
        self.assertIn('1, 1000', src)
        self.assertIn('<= 45', src)
        self.assertIn('pool("JU")', src)

    def test_h06d_fail_roll_h05x_and_the_pv_switch(self):
        body = self.region(33784, 33852)
        self.assertIn('if Mto(1,$64)<=30 then', body)
        self.assertIn('if pv[GnF]!=1 and Mto(1,$64)<=4 then', body)
        self.assertIn('$68303558', body)
        self.assertIn('if pv[GnF]==1 then', body)
        self.assertIn('set XnF=50', body)
        src = inspect.getsource(ep.highunit_gamble_branch_mto)
        self.assertIn('<= 30', src)
        self.assertIn('<= 4', src)
        self.assertIn('xn = 0 if pv == 1 else 50', src)

    def test_h06d_pv_two_adds_lumber_on_the_fail_branch(self):
        body = self.region(33799, 33810)
        self.assertIn('if pv[GnF]==2 then', body)
        self.assertIn('PLAYER_STATE_RESOURCE_LUMBER,GetPlayerState', body)

    def test_prices_come_from_the_objects(self):
        units = read_unit_fields((UNPACK / 'war3map.w3u').read_bytes())
        self.assertEqual(units['h06B']['ugol'], ep.GAMBLE_GOLD)
        self.assertEqual(units['h06B']['ulum'], ep.GAMBLE_WOOD)
        self.assertEqual(units['h06C']['ugol'], ep.MID_GOLD)
        self.assertEqual(units['h06C']['ulum'], ep.MID_WOOD)
        self.assertEqual(units['h06D']['ugol'], ep.HIGHU_GOLD)
        self.assertEqual(units['h06D']['ulum'], ep.HIGHU_WOOD)

    def test_the_ship_rawcode_is_the_one_the_map_names(self):
        self.assertEqual(bytes.fromhex('68303630').decode('latin1'), ep.SHIP)


if __name__ == '__main__':
    unittest.main()
