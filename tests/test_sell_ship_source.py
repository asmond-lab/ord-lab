"""sell_ship against w5o :74464-:74476.

The distinction this test exists for: selling a ship pays a SELECT wisp (`XEt`), while recycle and the
other four sell casts pay RANDOM wisps (`yEt`). Conflating the two grant kinds would silently change what
the player can choose, because a select wisp is a player decision and a random wisp is not.
"""
import inspect
import unittest
from pathlib import Path

from ordr import episode as ep
from ordr.env import EpisodeEnv
from ordr.fidelity import FidelityConfig
from ordr.rules import Difficulty

SCRIPT = Path(__file__).resolve().parent.parent / 'waves' / 'ordr-2331-rules' / 'unpack' / 'war3map-recovered.j'


class ShipSaleAgainstSource(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.lines = SCRIPT.read_text(encoding='utf-8', errors='replace').splitlines()

    def body(self):
        return '\n'.join(self.lines[74464 - 1:74476])

    def test_it_pays_one_select_wisp_and_one_lumber(self):
        body = self.body()
        self.assertIn('call XEt(Player(K5o),1)', body)
        self.assertIn('PLAYER_STATE_RESOURCE_LUMBER,GetPlayerState', body)

    def test_it_does_not_pay_a_random_wisp(self):
        self.assertNotIn('yEt(', self.body(),
                         'w5o uses XEt (select), not yEt (random); the two are different grants')

    def test_the_unit_is_consumed(self):
        self.assertIn('ShowUnit(b5o,false)', self.body())
        self.assertIn('KillUnit(b5o)', self.body())

    def test_the_model_grants_exactly_that(self):
        src = inspect.getsource(EpisodeEnv._sell_ship)
        self.assertIn("res['wood'] += 1", src)
        self.assertIn('select_wisps += 1', src)
        self.assertNotIn('_random_wisp', src)

    def test_selling_a_ship_updates_the_state(self):
        env = EpisodeEnv()
        env.reset(1000, Difficulty.EASY, control_mode='policy', profile='autonomous',
                  config=FidelityConfig(wisp_track='held'))
        env.army.append(ep.make_attacker(ep.SHIP))
        wood0 = env.res['wood']
        sel0 = env.select_wisps
        _o, _r, _d, info = env.step('sell_ship')
        self.assertTrue(info['accepted'])
        self.assertEqual(env.res['wood'], wood0 + 1)
        self.assertEqual(env.select_wisps, sel0 + 1)
        self.assertEqual(env.ships_sold, 1)


if __name__ == '__main__':
    unittest.main()
