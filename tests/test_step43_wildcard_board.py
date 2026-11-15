"""Step43 lane H: the Player(7) wildcard board is created in EVERY mode, not only in 이세계.

Lane F's decode, verified here: the wildcard's legal targets include any Player(7)-owned unit with A0BA
(or the h01C/h015 raw exception). One map function fills the Player(7) boards at game second 2:

  :85369-:85371  CreateTrigger + TriggerRegisterTimerEvent(...,2.,false) + TriggerAddAction(...,Aw)
  :79262         set Aw=function feo
  :51947-:51949  feo -> TriggerEvaluate(tQ)
  :78750         set tQ=CreateTrigger()
  :84049         TriggerAddCondition(tQ,Condition(kvt))
  :80845         set kvt=function USF
  :29747-:30089  USF: local sSF=Player(7) (:29748); 15 boards created with CreateUnit(sSF,<arr>[pSF],...)
                 Hv[0..32] is one of them (:29774 WSF=33, :29790 CreateUnit(sSF,Hv[pSF],...))

USF has no dx/pv gate, so the board exists with mode='off'. Of its 233 units only the Hv board is
wildcard-legal: 30 raws carry A0BA, and h015/h01C are legal by the raw exception at :26741; h010 (Hv[17])
is the single illegal one. That makes 32 legal Player(7) targets reachable at EASY - not an isekai-only path.

The live audit still says "board filled by ISF :15993 in dx(이세계) only". ISF (:15993/:16014, wv[0..13])
is a different board and none of its 14 raws carries A0BA. The false scoping is reported in
scratch/step43/H/report.md and the correction + wiring is staged in scratch/step43/H/patch.md; this test
pins the map fact so the wording cannot drift back.
"""
import re
import unittest

from ordr import trait_use
from ordr.data_skills import read_w3a
from ordr.objects import UNPACK, read_unit_fields

L = trait_use._map_text().split('\n')
S = '\n'.join(L)
UNITS = read_unit_fields((UNPACK / 'war3map.w3u').read_bytes())


def line(n):
    return L[n - 1]


def table(name):
    rows = re.findall(r'set ' + name + r'\[(\d+)\]=\$([0-9a-fA-F]{8})', S)
    return [bytes.fromhex(h).decode('latin1') for _, h in sorted(rows, key=lambda r: int(r[0]))]


def abilities(raw):
    return str(UNITS[raw].get('uabi', '')).split(',')


def legal_target(raw):
    return 'A0BA' in abilities(raw) or raw in ('h01C', 'h015')


class TheBoardIsFilledInEveryMode(unittest.TestCase):
    def test_the_timer_chain_reaches_usf(self):
        self.assertIn('call TriggerRegisterTimerEvent(xoo,2.,false)', line(85370))
        self.assertIn('call TriggerAddAction(xoo,Aw)', line(85371))
        self.assertIn('set Aw=function feo', line(79262))
        self.assertIn('call TriggerEvaluate(tQ)', line(51948))
        self.assertIn('set tQ=CreateTrigger()', line(78750))
        self.assertIn('call TriggerAddCondition(tQ,Condition(kvt))', line(84049))
        self.assertIn('set kvt=function USF', line(80845))

    def test_usf_has_no_mode_gate(self):
        start = next(i for i, l in enumerate(L) if l.startswith('function USF takes'))
        end = next(i for i in range(start + 1, len(L)) if L[i].startswith('endfunction'))
        body = '\n'.join(L[start:end + 1])
        self.assertIn('local player sSF=Player(7)', body)
        self.assertIsNone(re.search(r'\bdx\b', body), 'a dx gate here would make the board isekai-only')
        self.assertNotIn('pv[', body)
        self.assertGreaterEqual(body.count('CreateUnit(sSF,'), 15)

    def test_the_hv_board_line(self):
        self.assertIn('set WSF=33', line(29774))
        self.assertIn('call CreateUnit(sSF,Hv[pSF],nSF,CSF,bj_UNIT_FACING)', line(29790))
        self.assertEqual(len(table('Hv')), 33)


class Legality(unittest.TestCase):
    def test_thirty_hv_raws_carry_a0ba_plus_the_two_raw_exceptions(self):
        hv = table('Hv')
        with_a0ba = [r for r in hv if 'A0BA' in abilities(r)]
        self.assertEqual(len(with_a0ba), 30)
        self.assertEqual([r for r in hv if r not in with_a0ba], ['h015', 'h010', 'h01C'])
        self.assertEqual(sorted(r for r in hv if legal_target(r)), sorted(with_a0ba + ['h015', 'h01C']))
        self.assertFalse(legal_target('h010'), 'the one board unit with neither A0BA nor the raw exception')

    def test_only_the_hv_board_has_legal_targets(self):
        boards = ['tO', 'Hv', 'oO', 'Dv', 'Mv', 'ev', 'Zv', 'Bv', 'lv', 'Tv', 'Vv', 'dv', 'qv', 'fv', 'Yv']
        self.assertEqual([b for b in boards if any(legal_target(r) for r in table(b))], ['Hv'])
        self.assertEqual(len(table('oO')), 43)   # the rare pool drawn by lCF is a different board
        self.assertEqual(len(table('wv')), 14)   # the ISF isekai board: no A0BA either

    def test_rcf_allows_player7_and_rejects_the_rest_via_two_guards(self):
        self.assertIn('if GetOwningPlayer(icF)!=Player(7) and GetOwningPlayer(icF)!=ccF then', line(26733))
        self.assertIn('$41304241)<=0 and GetUnitTypeId(icF)!=$68303143 and GetUnitTypeId(icF)!=$68303135',
                      line(26741))
        self.assertIn('CreateUnit(Player(PcF),GetUnitTypeId(icF),LcF,mcF', line(26749))


class Range(unittest.TestCase):
    def test_a09c_range_is_the_map_override(self):
        o, f = read_w3a()['A09C']
        self.assertEqual(o, 'ANcl')
        self.assertEqual({f[('aran', lv)] for lv in (1, 2, 3, 4)}, {99999.0})
        self.assertEqual({f[('Ncl2', lv)] for lv in (1, 2, 3, 4)}, {1})   # unit-target
        self.assertIn('invulnerable', f[('atar', 1)])                     # no ownership filter in the ability
        self.assertNotIn(('amcs', 0), f)                                  # mana cost stays on the base row


if __name__ == '__main__':
    unittest.main()
