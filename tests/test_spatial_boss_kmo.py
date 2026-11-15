"""Step 13 (test-first): known-position units in boss chase rounds; RiF blocked path = KMo one-shot 0 s timer -> KiF message only."""
import unittest
from ordr import world as W, portals as P, episode as ep
from ordr.trait_use import _map_text
from test_spatial_tick import senv, h06d, START

L = None
def src():
    global L
    if L is None:
        L = _map_text().split('\n')
    return L

DC = (-4960.0, 5632.0)  # loop start pos_at(0): spawn point of line units


class KMoSource(unittest.TestCase):
    def test_chain(self):
        s = src()
        self.assertIn('if Ct[miF]!=0 or lA[miF]!=0 then', s[26939])
        self.assertIn('call TimerStart(KMo(miF),0.,false,tq)', s[26940])  # one-shot, 0 s, not periodic
        self.assertIn('set tq=function KiF', s[79660])
        self.assertTrue(s[4151].startswith('function KMo takes integer TMo returns timer'))  # pooled timer + player id
        self.assertIn('call SaveInteger(BS,0,GetHandleId(qr[dS]),TMo)', s[4162])
        self.assertEqual([x.strip()[:22] for x in s[18616:18619]], ['local integer TiF=Load', 'call DisplayTimedTextT', 'call Uqo(GetExpiredTim'])
        self.assertTrue(s[4402].startswith('function Uqo takes timer Eqo'))  # recycle only

    def test_model_metadata(self):
        self.assertEqual(W.RIF_BLOCKED, {'timer': 'KMo pooled one-shot 0.0s', 'callback': 'KiF: message + Uqo recycle',
                                         'retry': False, 'reentry_required': True, 'rng': False})


class BlockedThenClear(unittest.TestCase):
    def setUp(self):
        self.e = senv(mode='event'); self.u = h06d(self.e)[0]

    def test_no_retry_when_ct_becomes_zero_inside_rect(self):
        e, u = self.e, self.u
        inside = P.rect_center(P.ENTRY_REGIONS[0])
        e.world.set_known(u.uid, inside, 'TEST FIXTURE: already inside Sc', state='known_fixture', order='stop')
        e.step('advance'); e.observe()  # Ct == 0 this round, but no entry event: unit started inside
        p = e.world.position(u.uid)
        self.assertFalse(p['in_story']); self.assertEqual(p['xy'], inside)

    def test_reentry_after_leaving_triggers(self):
        e, u = self.e, self.u
        inside = P.rect_center(P.ENTRY_REGIONS[0])
        e.world.set_known(u.uid, inside, 'TEST FIXTURE: inside Sc', state='known_fixture', order='stop')
        e.step('advance')
        self.assertTrue(e.step(f'move:{u.uid}:start')[3]['accepted']); e.step('advance')   # leave the rect
        self.assertFalse(P.rect_contains(P.ENTRY_REGIONS[0], *e.world.position(u.uid)['xy']))
        self.assertTrue(e.step(f'move:{u.uid}:entry')[3]['accepted']); e.step('advance')    # re-enter -> RiF
        self.assertTrue(e.world.position(u.uid)['in_story'])


class BossChase(unittest.TestCase):
    def boss_env(self, xy, mode='round', story=False):
        e = senv(mode=mode); u = h06d(e)[0]; e.r = 10
        e.world.set_known(u.uid, xy, 'TEST FIXTURE position', state='known_fixture', order='stop', in_story=story)
        return e, u

    def test_known_far_unit_not_teleported_no_damage(self):
        e, u = self.boss_env(P.rect_center(P.STORY_PADS[0]))   # far from the loop, not in story flag
        e.step('advance')
        self.assertEqual(u.ready, 0.0)
        self.assertEqual(e.world.position(u.uid)['xy'], P.rect_center(P.STORY_PADS[0]))

    def test_known_unit_in_range_attacks_boss(self):
        e, u = self.boss_env(DC)
        e.step('advance')
        self.assertGreater(u.ready, 0.0)
        self.assertEqual(e.world.position(u.uid)['xy'], DC)   # no auto chase movement (fail-closed contract)

    def test_story_unit_no_boss_damage(self):
        e, u = self.boss_env(DC, story=True)
        e.step('advance'); self.assertEqual(u.ready, 0.0)

    def test_contract_metadata(self):
        self.assertEqual(W.BOSS_CHASE_CONTRACT['known'], 'no automatic chase; attack only from the known position when in range')
        self.assertEqual(W.BOSS_CHASE_CONTRACT['unknown'], 'legacy A21 abstract chase from the lane anchor (policy assumption, not a map position)')

    def test_split_identity_boss_round(self):
        out = []
        for mode in ('round', 'event'):
            e, u = self.boss_env(DC, mode=mode)
            while True:
                r = e.step('advance')
                if mode == 'round' or r[3].get('round_finished'):
                    break
            out.append((e.world.position(u.uid)['xy'], e.rng.getstate(), list(e.procs), round(sum(x[0] for x in e.line), 6), len(e.line), e.r, e.lost))
        self.assertEqual(out[0], out[1])


if __name__ == '__main__':
    unittest.main()
