"""Step38 item 2: creation coordinates (aPt / Zyt / e018 / fusion v6t+KNo / Rqt / shops) and the held e01A."""
import inspect
import unittest

from ordr import autonomous_rl as ARL
from ordr import episode as ep
from ordr import world as W
from ordr.env import EpisodeEnv
from ordr.rules import Difficulty

GH_C = (-4768.0, 3232.0)  # GetRectCenter(gh) :81197
START = W.start_locations()[0]['xy']


def env():
    e = ARL.make_env(1, 'EASY')
    e.observe()
    return e


class Apt(unittest.TestCase):
    def test_offsets_are_jyt(self):
        L = W._jass_lines()
        self.assertIn('call SaveReal(jo,0,$68303036,2048.)', L[85308 - 1])
        self.assertIn('set gh=Rect(-4832.,3168.,-4704.,3296.)', L[81197 - 1])
        self.assertIn('set uW[0]=gh', L[85923 - 1])
        e = env()
        self.assertEqual(e._apt_xy('h003')[0], GH_C)
        self.assertEqual(e._apt_xy('h006')[0], (GH_C[0] + 2048.0, GH_C[1]))
        self.assertEqual(e._apt_xy('h060')[0], START)
        e.ao = True
        self.assertEqual(e._apt_xy('h003')[0], (GH_C[0], GH_C[1] - 225.0))

    def test_initial_wisps_are_known(self):
        e = env()
        for a in e.army:
            p = e.world.position(a.uid)
            self.assertEqual(p['state'], 'known_created', a.raw)
            self.assertEqual(p['xy'], e._apt_xy(a.raw)[0])

    def test_initial_wisp_can_walk_into_the_story(self):
        e = env()
        u = e.army[0].uid
        self.assertEqual(e.mask()[f'move:{u}:entry'], 'allowed')
        e.step(f'move:{u}:entry')
        for _ in range(50):
            if e.world.position(u)['in_story']:
                break
            e.step('advance')
        self.assertTrue(e.world.position(u)['in_story'])

    def test_open_and_select_wisp_are_known(self):
        e = env()
        e.held_wisps = 1
        e.step('open_wisp')
        e.observe()
        self.assertEqual(e.world.position(e.army[-1].uid)['state'], 'known_created')
        e.select_wisps = 1
        keys = [k for k, v in e.mask().items() if isinstance(k, str) and k.startswith('select_wisp:') and v == 'allowed']
        if keys:
            e.step(keys[0]); e.observe()
            p = e.world.position(e.army[-1].uid)
            self.assertEqual(p['state'], 'known_created')
            self.assertIn('CKt :8148', p['source'])

    def test_compat_unchanged(self):
        e = EpisodeEnv(); e.reset(1000); e.observe()
        self.assertEqual({e.world.position(a.uid)['state'] for a in e.army}, {'unknown'})


class Fusion(unittest.TestCase):
    def test_source_lines(self):
        L = W._jass_lines()
        self.assertIn('set YNo=WI', L[18305 - 1])
        self.assertIn('set eNo=CreateUnit(XNo,gNo,YNo,MNo,bj_UNIT_FACING)', L[18313 - 1])
        self.assertIn('set W6t=GetUnitX(GetSpellAbilityUnit())', L[72546 - 1])

    def test_output_at_caster_position(self):
        e = env()
        c = e.army[0]
        ab = next(iter(ep.unit_abilities(c.raw) or {'A000'}))
        c.abilities = frozenset(set(c.abilities) | {'ZZ99'})
        xy, src = e._fusion_caster_xy('ZZ99')
        self.assertEqual(xy, e.world.position(c.uid)['xy'])
        self.assertIn('v6t', src)
        e.world.set_unknown(c.uid, 'fixture')
        self.assertIsNone(e._fusion_caster_xy('ZZ99')[0])


class Shops(unittest.TestCase):
    def test_shop_branches(self):
        e = env()
        for raw, oj, want in (('h060', True, START), ('h003', True, GH_C), ('h03T', True, e.OJ0_XY), ('h03T', False, START)):
            a = ep.make_attacker(raw)
            e._shop_spawn(a, 'test', oj)
            self.assertEqual(a._spawn[0], want, raw)


class E01A(unittest.TestCase):
    def test_handlers_and_rects(self):
        L = W._jass_lines()
        self.assertIn('call ScF(mc,xAt)', L[83770 - 1]); self.assertIn('call ScF(Gc,NAt)', L[83771 - 1]); self.assertIn('call ScF(rc,WAt)', L[83772 - 1])
        self.assertIn('$68304252', L[68491 - 1]); self.assertIn('$68303453', L[33586 - 1])
        self.assertIn('$68303558', L[78153 - 1]); self.assertIn('$68303630', L[78156 - 1])
        self.assertIn('DUt(Player(h8F),$65303141', L[71499 - 1])

    def test_open_e01A(self):
        e = env()
        self.assertEqual(e.mask()['open_e01A:rc'], 'unavailable')
        e.held_e01A = 1
        n = len(e.army)
        self.assertTrue(e.step('open_e01A:rc')[3]['accepted'])
        self.assertEqual([a.raw for a in e.army[n:]], ['h05X', 'h060'])
        self.assertEqual(e.held_e01A, 0)
        e.observe()
        self.assertEqual(e.world.position(e.army[-1].uid)['xy'], START)
        self.assertEqual(e.mask()['open_e01A:mc'], 'unavailable')

    def test_story_e01A_is_held_not_select(self):
        src = inspect.getsource(ep)
        self.assertIn("ctx.held_e01A = getattr(ctx, 'held_e01A', 0) + got['e01A']", src)
        self.assertIn("self.select_wisps += got['e018']; self.pending_wisps += got['yEt']", src)

    def test_policy_supports(self):
        from ordr import linear_policy as lp
        for k in lp.E01A_ACTIONS:
            self.assertTrue(lp.action_supported(k))
        self.assertEqual(lp.FEATURE_SCHEMA_V22[-len(lp.E01A_FEATURES):], list(lp.E01A_FEATURES))


class RiF(unittest.TestCase):
    def test_blocked_branch_is_a_message_not_a_retry(self):
        L = W._jass_lines()
        self.assertIn('call TimerStart(KMo(miF),0.,false,tq)', L[26941 - 1])
        self.assertIn('set tq=function KiF', L[79661 - 1])
        self.assertIn('call Uqo(GetExpiredTimer())', L[18619 - 1])
        self.assertNotIn('FtF', L[18617 - 1] + L[18618 - 1] + L[18619 - 1])


if __name__ == '__main__':
    unittest.main()
