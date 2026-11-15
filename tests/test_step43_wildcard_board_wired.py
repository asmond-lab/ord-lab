"""The Player(7) Hv board is a live wildcard target set (RcF :26733/:26741, USF :29747)."""
import unittest

from ordr import wildcard_board as WB
from test_wildcard_autonomy import auto_env


class Wired(unittest.TestCase):
    def test_sixteen_charges_expose_board_targets(self):
        e = auto_env(); e.r = 20; e.step('navi:UPo:2')
        mask = e.mask()
        self.assertEqual({k for k in mask if k.startswith('wildcard_board:')},
                         {f'wildcard_board:{raw}' for raw in WB.BOARD})
        self.assertTrue(all(mask[f'wildcard_board:{raw}'] == 'allowed' for raw in WB.BOARD))

    def test_a_board_clone_lands_at_the_start_and_spends_one_charge(self):
        e = auto_env(); e.r = 20; e.step('navi:UPo:2')
        n, start = len(e.army), e._start_xy()
        self.assertTrue(e.step('wildcard_board:h01K')[3]['accepted'])
        self.assertEqual((len(e.army), e.army[-1].raw, e.wildcard_charges), (n + 1, 'h01K', 2))
        # _sync_world consumes `_spawn` into the per-uid position record, so assert on that record.
        self.assertEqual(e.world.position(e.army[-1].uid)['xy'], start)
        self.assertEqual(e.world.position(e.army[-1].uid)['state'], 'known_created')

    def test_illegal_board_raws_are_not_offered(self):
        e = auto_env(); e.r = 20; e.step('navi:UPo:2')
        self.assertNotIn('wildcard_board:h010', e.mask())
        self.assertFalse(e.step('wildcard_board:h010')[3]['accepted'])

    def test_the_cast_runs_on_the_game_clock(self):
        from ordr import game_clock as GC
        self.assertEqual(GC.cast_spec('wildcard_board:h01K', None), ('A09C', 'wW', None, 1))


if __name__ == '__main__':
    unittest.main()
