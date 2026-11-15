"""Step43: the advance family is engine-approx, and the two w3u weapon-field defects are loud.

Part 1 pins the unit-data fallback: war3map.w3u is a modification table, so a missing ua1r/ua1b is
"not overridden", NOT zero and NOT the base SLK value (the base SLK is absent from the unpack and no
Reforged-labelled source gives hrif's range). make_attacker therefore uses documented sentinels and
records every rawcode it builds with one; this test pins the exact reachable set so a new defect or a
silent zero-range unit cannot slip in.

Part 2 pins the label: `advance` is engine-approx only while its single residual (engine target
acquisition) is backed by url+quote+residual engine-external entries, and eval_preflight drops it from
the easy/off gate.
"""
import unittest

from ordr import action_audit as A
from ordr import episode as ep
from ordr import orders as ORD
from ordr.eval_preflight import engine_approx_evidenced, family_gaps_for
from ordr.rules import Difficulty

# Every pool that can hand a unit to env/episode.make_attacker, plus the fusion recipe outputs.
ATTACKER_POOLS = ('KE', 'HE', 'VE', 'oS', 'UU', 'JU', 'nU', 'kU', 'EU', 'CU')
EXPECTED_NO_UA1R = {'h011', 'h05P'}
EXPECTED_NO_UA1B = {'h05P'}


def reachable_raws():
    """Rawcodes the env can turn into an Attacker: wisp pools, the UV commons, fusion outputs."""
    raws = set(ep.UV)
    for name in ATTACKER_POOLS:
        raws.update(ep.pool(name))
    for _ability, _units, _gold, _wood, out in ep.recipes():
        raws.update(raw for raw, _n in out)
    return raws


class WeaponFieldFallback(unittest.TestCase):
    def test_sentinels_are_documented_constants(self):
        self.assertEqual(ep.UA1R_MISSING, 0.0)
        self.assertEqual(ep.UA1B_MISSING, 0)

    def test_blast_radius_is_exactly_two_reachable_rawcodes(self):
        fields = ep._fields()
        raws = reachable_raws()
        self.assertGreater(len(raws), 200)  # the probe should be over the real playable set
        no_rng = {r for r in raws if 'ua1r' not in fields[r]}
        no_dmg = {r for r in raws if 'ua1b' not in fields[r]}
        self.assertEqual(no_rng, EXPECTED_NO_UA1R)
        self.assertEqual(no_dmg, EXPECTED_NO_UA1B)

    def test_absent_fields_are_not_invented(self):
        # the map really does not carry the inherited value: both units have base hrif and no ua1r.
        fields = ep._fields()
        for raw in EXPECTED_NO_UA1R:
            self.assertNotIn('ua1r', fields[raw], raw)
        self.assertEqual(fields['h011']['ua1b'], 400)
        self.assertNotIn('ua1b', fields['h05P'])

    def test_h011_is_built_with_the_range_sentinel_and_is_recorded(self):
        a = ep.make_attacker('h011')
        self.assertEqual(a.dmg, 400)
        self.assertAlmostEqual(a.cd, 0.55, places=5)
        self.assertEqual(a.rng, ep.UA1R_MISSING)
        self.assertEqual(ep.missing_weapon_fields()['h011'], ('ua1r',))

    def test_h05P_is_built_with_damage_and_range_sentinels(self):
        a = ep.make_attacker('h05P')
        self.assertEqual(a.dmg, ep.UA1B_MISSING)
        self.assertEqual(a.rng, ep.UA1R_MISSING)
        self.assertEqual(ep.missing_weapon_fields()['h05P'], ('ua1b', 'ua1r'))

    def test_registry_never_silently_flags_a_playable_unit(self):
        reachable = reachable_raws()
        flagged = {raw for raw in ep.missing_weapon_fields() if raw in reachable}
        self.assertEqual(flagged, EXPECTED_NO_UA1R)

    def test_a_complete_unit_is_untouched(self):
        a = ep.make_attacker('h001')
        self.assertEqual(a.rng, 420.0)
        self.assertEqual(a.dmg, 24)
        self.assertNotIn('h001', tuple(ep.missing_weapon_fields()))


class AdvanceLabel(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.fam = next(x for x in A.families() if x['stable_id'] == 'advance')

    def test_fidelity_is_engine_approx(self):
        self.assertEqual(self.fam['fidelity'], 'engine-approx')

    def test_only_the_acquisition_residual_remains(self):
        self.assertEqual(self.fam['remaining_unmodelled'], [
            "engine target acquisition is modelled as 'nearest line unit within the attacker's ua1r "
            "from its station', not as the engine's uacq-driven acquisition and chase.",
        ])

    def test_engine_external_entries_are_complete(self):
        ev = self.fam['engine_external']
        self.assertEqual(len(ev), 2)
        for entry in ev:
            self.assertTrue(entry['url'].startswith('https://'), entry)
            self.assertTrue(entry['quote'].strip(), entry)
            self.assertTrue(entry['residual'].strip(), entry)
        self.assertTrue(engine_approx_evidenced(self.fam))

    def test_quotes_are_the_registered_ones(self):
        # the jassdoc quote is shared verbatim with ordr.orders (docs/engine-external-evidence.md Step43)
        self.assertEqual(self.fam['engine_external'][0]['quote'], ORD.ACQUIRE_RANGE_EVIDENCE['quote'])
        urls = [e['url'] for e in self.fam['engine_external']]
        self.assertIn('https://github.com/lep/jassdoc/blob/master/common.j', urls)
        self.assertIn('https://world-editor-tutorials.thehelper.net/uniteditor.php', urls)
        # the community stat page was rejected (states no patch), so it must not register a value.
        self.assertFalse(any('unitstatistics.com' in u for u in urls))

    def test_gate_drops_advance_but_keeps_move_stop(self):
        gaps = {sid: rem for sid, _fid, rem in family_gaps_for(Difficulty.EASY, 'off')}
        self.assertNotIn('advance', gaps)
        self.assertIn('move_stop', gaps)
        rem = ' '.join(gaps['move_stop'])
        self.assertIn('pathing', rem)
        self.assertIn('attack/patrol/smart', rem)


if __name__ == '__main__':
    unittest.main()
