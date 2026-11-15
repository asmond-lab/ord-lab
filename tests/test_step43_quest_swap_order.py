"""Step43 lane H: quest_reroll_slot draw order, and the exact scope of its FULL claim.

Map order, cited:
  deal   :5190-:5195  loop N5t=0..3 -> t5t(Player(N5t))       players in id order
         :4906-:4914  t5t: s=0,1,2 in order -> x5t(p,s)
         :4898-:4904  x5t: Q=Ts-1; I=Mto(0,Q); code=es[I]; es[I]=es[Q]; Ts--; Dgo(code,p,s)
  swap   :6636-:6660  B1t (sync QUST_INDX, payload = slot 0..2)
         :6645        reject if Dk>=10 or p invalid or slot invalid or qA[p] or dA[l1t] or BA[l1t]==0
         :6650-:6659  D1t=old; a1t=Ts-1; V1t=Mto(0,a1t)  <- the draw happens BEFORE the push-back
                      H1t=es[V1t]; es[V1t]=es[a1t]; Ts--; es[Ts]=D1t; Ts++; qA[p]=true; Dgo(H1t,p,slot)

What FULL means here, and what it cannot mean: every RNG call this family makes (12 deal Mto + 1 swap
Mto) is cited above and runs on the shared map OI state (ordr.combat.ROLL_MODULUS, ordr.quest_source.mto).
The stream value itself comes from the engine's global PRNG (`set OI=GetRandomInt(1,$f4240)` :4114, no
SetRandomSeed in the map), so WHICH value a real game sees is engine state, not a map rule - the standing
`rng` decision record covers that, and no family can reproduce it. The interleaving with other handlers
is the env's global action order; a per-family claim cannot pin it, and pinning it here would be wrong.
So this test pins the family surface only: the deal order, the swap draw position, and the shared OI.
"""
import unittest

from ordr import quest_source as QS
from ordr.combat import RollState
from ordr.trait_use import _map_text
from test_wildcard_autonomy import auto_env

L = _map_text().split('\n')


def line(n):
    return L[n - 1]


class MapFacts(unittest.TestCase):
    def test_deal_driver_order(self):
        self.assertIn('set N5t=0', line(5190))
        self.assertIn('exitwhen N5t>=4', line(5192))
        self.assertIn('call t5t(Player(N5t))', line(5193))
        self.assertIn('function t5t takes player d1t', line(4906))
        self.assertIn('exitwhen f1t>=q1t', line(4910))
        self.assertIn('call x5t(d1t,f1t)', line(4911))

    def test_draw_then_swap_remove(self):
        self.assertIn('local integer Q5t=Ts-1', line(4899))
        self.assertIn('local integer I5t=Mto(0,Q5t)', line(4900))
        self.assertIn('local integer s5t=es[I5t]', line(4901))
        self.assertIn('set es[I5t]=es[Q5t]', line(4902))
        self.assertIn('set Ts=Ts-1', line(4903))
        self.assertIn('call Dgo(s5t,o5t,F5t)', line(4904))

    def test_swap_draws_before_the_push_back(self):
        self.assertIn('set V1t=Mto(0,a1t)', line(6652))
        self.assertIn('set H1t=es[V1t]', line(6653))
        self.assertIn('set es[V1t]=es[a1t]', line(6654))
        self.assertIn('set Ts=Ts-1', line(6655))
        self.assertIn('set es[Ts]=D1t', line(6656))
        self.assertIn('set Ts=Ts+1', line(6657))
        self.assertIn('set qA[y1t]=true', line(6658))
        self.assertIn('call Dgo(H1t,b1t,w1t)', line(6659))


class Order(unittest.TestCase):
    def test_deal_consumes_twelve_draws_in_slot_order_on_the_shared_oi(self):
        drawn = []

        class Rec(RollState):
            def step(self):
                v = super().step(); drawn.append(v); return v

        roll = Rec(777)
        q = QS.QuestState(roll)
        self.assertEqual(len(drawn), 12)
        # replay the cited x5t algorithm over the recorded OI values, in the cited caller order
        es, expected = list(QS.POOL), []
        for v in drawn:
            i = QS.mto_value(v, 0, len(es) - 1)
            code = es[i]; es[i] = es[-1]; es.pop()
            expected.append(code)
        self.assertEqual([q.ba[(p, s)] for p in range(4) for s in range(3)], expected)
        self.assertEqual(len(es), 6)
        self.assertEqual(sorted(es), sorted(set(QS.POOL) - set(expected)))

    def test_swap_draw_is_taken_before_the_old_code_returns_to_the_pool(self):
        q = QS.QuestState(RollState(4242))
        old = q.ba[(0, 0)]
        ts = len(q.es)
        q.swap(0, 1)
        self.assertEqual(len(q.es), ts)                # one drawn out, the old one pushed back
        self.assertIn(old, q.es)
        self.assertNotEqual(q.ba[(0, 0)], old)


class Env(unittest.TestCase):
    def test_swap_uses_the_env_shared_oi(self):
        e = auto_env()
        seed = e.yto_state.seed
        self.assertTrue(e.step('quest_swap:0')[3]['accepted'])
        self.assertNotEqual(e.yto_state.seed, seed)
        self.assertIs(e.quest_state.roll, e.yto_state)


if __name__ == '__main__':
    unittest.main()
