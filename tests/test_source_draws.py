"""Step 27 (RED first): source Mto call structure for Zyt/dnF/ICF/YnF/JnF/mnF, qt/fjF chain, OI modulo contract."""
import unittest
from ordr import episode as ep, quest_source as QS
from ordr.combat import RollState
from ordr.trait_use import _map_text
from test_wildcard_autonomy import auto_env
from test_shared_oi import with_q

L = _map_text().split('\n')


class Script:
    """TEST draw recorder: randint = scripted Mto results, choice = native PlaceRandomUnit stand-in (records)."""
    def __init__(self, *vals):
        self.vals = list(vals); self.log = []
    def randint(self, a, b):
        self.log.append(('mto', a, b)); return self.vals.pop(0)
    def choice(self, seq):
        self.log.append(('native', len(seq))); return seq[0]


class Citations(unittest.TestCase):
    def test_lines(self):
        self.assertIn('if Mto(1,$2710)<=24 then', L[34976]); self.assertIn('set gyt=$68303630', L[34977])
        self.assertEqual(bytes.fromhex('68303630').decode(), 'h060')       # Zyt special = h060 (ship), not h06C
        self.assertIn('PlaceRandomUnit(UU', L[49559]); self.assertIn('PlaceRandomUnit(JU', L[15631])
        self.assertIn('if pv[GnF]!=1 and Mto(1,$64)<=4 then', L[33816])
        self.assertIn('call TriggerRegisterEnterRegion(ncF,CcF,null)', L[4073]); self.assertIn('call ScF(Ki,bWt)', L[83561])
        self.assertIn('call KillUnit(nKt)', '\n'.join(L[8143:8148])); self.assertIn('EVENT_PLAYER_UNIT_DEATH', L[85455])
        self.assertIn('call TriggerEvaluate(LoadTriggerHandle(RF,9,GetUnitTypeId(GetTriggerUnit())))', L[34570])
        self.assertFalse(any(l.startswith('function ModuloInteger') for l in L))   # engine (blizzard.j) - not in map


class Draws(unittest.TestCase):
    def test_zyt_special_one_draw_no_parity(self):
        s = Script(24); c = {}; p = [0]
        self.assertEqual(ep.wisp_pick(s, c, p, special=ep.SHIP), 'h060'); self.assertEqual((s.log, p[0], c), ([('mto', 1, 10000)], 0, {}))

    def test_zyt_odd_and_parity_redraw(self):
        s = Script(25, 4); p = [0]; self.assertEqual(ep.wisp_pick(s, {}, p, special=ep.SHIP), ep.PO[4]); self.assertEqual(len(s.log), 2)
        s = Script(25, 3, 3, 3, 5); p = [1]; ep.wisp_pick(s, {}, p, special=ep.SHIP)
        self.assertEqual(s.log, [('mto', 1, 10000)] + [('mto', 0, 8)] * 4); self.assertEqual(p[0], 2)

    def test_dnF_branches(self):
        s = Script(15); self.assertIsNone(ep.gamble_pick(s)); self.assertEqual(len(s.log), 1)
        s = Script(16, 2); self.assertEqual(ep.gamble_pick(s), ep.SHIP); self.assertEqual(len(s.log), 2)
        s = Script(16, 3, 50, 9); self.assertEqual(ep.gamble_pick(s), ep.UV[8]); self.assertEqual(s.log[-1], ('mto', 1, 9))
        s = Script(16, 3, 51); ep.gamble_pick(s); self.assertEqual([k for k, *_ in s.log], ['mto', 'mto', 'mto', 'native'])

    def test_ICF_branches(self):
        s = Script(30); self.assertIsNone(ep.mid_gamble(s)); self.assertEqual(len(s.log), 1)
        s = Script(31, 45); self.assertEqual(ep.mid_gamble(s), ep.SHIP)
        s = Script(31, 46); ep.mid_gamble(s); self.assertEqual(s.log, [('mto', 1, 100), ('mto', 1, 1000), ('native', len(ep.pool('JU')))])

    def test_YnF_pv1_short_circuit(self):
        s = Script(31, 1); ep.highunit_gamble_branch(s, 1); self.assertEqual([k for k, *_ in s.log], ['mto', 'mto', 'native'])
        s = Script(31, 5, 50); ep.highunit_gamble_branch(s, 2); self.assertEqual([k for k, *_ in s.log], ['mto', 'mto', 'mto', 'native'])

    def test_JnF(self):
        s = Script(100); r, b = ep.rare_pick_branch(s); self.assertEqual(b, 'kU'); self.assertEqual([k for k, *_ in s.log], ['mto', 'native'])


class Env(unittest.TestCase):
    # Step 27 design change BEFORE green (recorded): the first RED expected open_wisp/h06C on the shared OI; the move was
    # attempted, broke 36 tests (scratch/step27/full_suite_conversion_attempt.txt) because the float-division
    # modulo yielded out-of-range Mto ~50% of steps. With the engine remainder in place every draw is in band.
    def test_open_wisp_advances_the_shared_oi(self):
        e = auto_env(); e.held_wisps = max(e.held_wisps, 1); s0 = e.yto_state.seed
        self.assertTrue(e.step('open_wisp')[3]['accepted']); self.assertNotEqual(e.yto_state.seed, s0)
        self.assertNotIn('Zyt', e.observe()['rng_contract']['blocked'])

    def test_autonomous_special_is_ship(self):
        from test_recycle_quest import FixedRng
        e = auto_env(); e.held_wisps = max(e.held_wisps, 1); e.rng = FixedRng(24)
        self.assertEqual(ep.wisp_pick(e.rng, e.counts, e.picks, special=ep.SHIP), ep.SHIP)

    def test_map_lcg_oi_is_never_negative(self):
        # The brief's "negative OI, Mto(1,100)=-46" was the float-division defect; the engine remainder
        # of the same wrapped product is 1129920459, and Mto stays inside [1,100].
        r = RollState(1); r.step(); r.step(); v = r.step()
        self.assertEqual(v, 1129920459)
        self.assertTrue(1 <= QS.mto(type('N', (), {'step': lambda s: v})(), 1, 100) <= 100)

    def test_oi_range_contract_records_the_resolved_modulo(self):
        e = auto_env(); o = e.observe()
        note = o['rng_contract']['modulo']
        self.assertIn('Blizzard.j', note)
        self.assertIn('modulus + divisor', note)   # the guard the simulator used to omit
        self.assertNotIn('UNKNOWN', note)


class Qt(unittest.TestCase):
    def test_10_no_11_yes_once(self):
        e = with_q(['Q001', 'Q000', 'Q002']); e.select_wisps = 30
        for _ in range(10):
            e.step('select_wisp:h001')
        self.assertEqual(e.quest_log, [])
        e.step('select_wisp:h001'); self.assertEqual(e.quest_log, ['Q001'])
        e.step('select_wisp:h001'); self.assertEqual(e.quest_log, ['Q001'])

    def test_round14_yes_15_no(self):
        for r, want in ((14, ['Q001']), (15, [])):
            e = with_q(['Q001', 'Q000', 'Q002']); e.select_wisps = 11; e.r = r
            for _ in range(11):
                e.step('select_wisp:h001')
            self.assertEqual(e.quest_log, want)
