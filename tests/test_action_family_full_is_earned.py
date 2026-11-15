"""A family may only claim `full` when a line-level source comparison backs it.

`ordr.action_audit.families()` reports a fidelity label per action family. The audit started at 0 `full` out of
59, and the label is only worth something if promotion is earned rather than asserted. This test pins the
first promoted family and the invariants a promotion must satisfy, so a later edit cannot quietly relabel a
family `full` while its `remaining_unmodelled` list is non-empty or while it still carries the `unknown`
"not re-audited" excuse.
"""
import sys
import unittest

sys.path.insert(0, '.')

from ordr import action_audit as A


def _families():
    return {f['stable_id']: f for f in A.families()}


class FullFamiliesAreEarned(unittest.TestCase):
    def test_no_full_family_still_lists_unmodelled_work(self):
        for sid, f in _families().items():
            if f['fidelity'] == 'full':
                self.assertEqual(f['remaining_unmodelled'], [],
                                 f'{sid} claims full but still lists unmodelled work')

    def test_no_full_family_keeps_the_not_reaudited_excuse(self):
        for sid, f in _families().items():
            if f['fidelity'] == 'full':
                self.assertNotIn('not re-audited', f['fidelity_reason'], f'{sid} claims full on an unaudited body')
                self.assertNotIn('not re-audited', ' '.join(f['remaining_unmodelled']))

    def test_open_wisp_is_full_against_the_cited_lines(self):
        f = _families()['open_wisp']
        self.assertEqual(f['fidelity'], 'full')
        self.assertEqual(f['impl_label'], 'implemented')
        self.assertEqual(f['path'], 'natural')
        self.assertEqual(f['remaining_unmodelled'], [])
        self.assertIn(':34970', f['fidelity_reason'])
        self.assertIn('ModuloInteger(Oo[hyt]+1,2)==0', f['fidelity_reason'])
        self.assertIn('po[Gyt]', f['fidelity_reason'])

    def test_the_wisp_pick_test_named_by_the_audit_exists(self):
        f = _families()['open_wisp']
        self.assertIn('test_wisp_pick_source.py', f['tests'])

    def test_buy_supply_is_full_against_the_cited_handler(self):
        f = _families()['buy_supply']
        self.assertEqual(f['fidelity'], 'full')
        self.assertEqual(f['impl_label'], 'implemented')
        self.assertEqual(f['remaining_unmodelled'], [])
        self.assertIn(':22425', f['fidelity_reason'])
        self.assertIn(':22435', f['fidelity_reason'])
        self.assertIn('usrg', f['fidelity_reason'])
        self.assertTrue(f['full_evidence'])

    def test_buy_wood_is_full_and_cites_the_real_handler(self):
        f = _families()['buy_wood']
        self.assertEqual(f['fidelity'], 'full')
        self.assertEqual(f['remaining_unmodelled'], [])
        self.assertIn(':65504', f['fidelity_reason'], 'qMt is the wood handler')
        self.assertIn('Loo', f['fidelity_reason'], 'the reason must record that Loo was the wrong earlier citation')
        self.assertTrue(f['full_evidence'])

    def test_the_shop_purchases_are_full_with_sourced_constants(self):
        fam = _families()
        expected = {
            'buy_supply': ':22425',
            'buy_wood': ':65504',
            'buy_rare': ':17589',
            'buy_h0az': ':65574',
            'buy_h0al': ':31061',
            'buy_h0ax': ':22425',
            'buy_h06f': ':10747',
            'recycle': ':13251',
        }
        for sid, cite in expected.items():
            with self.subTest(family=sid):
                f = fam[sid]
                self.assertEqual(f['fidelity'], 'full')
                self.assertEqual(f['impl_label'], 'implemented')
                self.assertIn(cite, f['fidelity_reason'])

    def test_buy_h0aw_is_partial_until_the_a0yz_cast_is_modelled(self):
        # step36: buy_h0aw now runs wnF exactly (isekai_draw, incl. the pv==1 casino branch), so the old navi:PPo:1
        # excuse is gone; the A0YZ ability the success branch grants (:75155) has its own cast TWt (:83557) - still open.
        f = _families()['buy_h0aw']
        self.assertEqual(f['fidelity'], 'partial')
        self.assertIn(':75119', f['fidelity_reason'])
        self.assertIn('FAILURE', f['fidelity_reason'])
        self.assertEqual(len(f['remaining_unmodelled']), 1)
        self.assertIn(':83557', f['remaining_unmodelled'][0])

    def test_recycle_quest_gate_matches_the_deal_flag_not_the_profile(self):
        f = _families()['recycle']
        self.assertEqual(f['fidelity'], 'full')
        self.assertEqual(f['remaining_unmodelled'], [])
        self.assertNotIn('divergence', f['fidelity_reason'])
        self.assertIn('was removed', f['fidelity_reason'])
        self.assertIn('_recycle_quest_active', f['fidelity_reason'])
        self.assertIn('Q016', f['fidelity_reason'], '$51303136 decodes to Q016')

    def test_unknown_families_are_never_silently_counted_as_full(self):
        fam = _families()
        unknown = [sid for sid, f in fam.items() if f['fidelity'] == 'unknown']
        self.assertEqual(unknown, [],
                         'every family has now been compared to source; a new unknown means a family was added '
                         'without reading its handler')
        for sid, f in fam.items():
            if f['fidelity'] == 'unknown':
                self.assertNotEqual(f['impl_label'], 'implemented',
                                    f'{sid} is unknown fidelity but implemented label; make the labels agree')

    def test_every_family_names_a_source_location(self):
        for sid, f in _families().items():
            if f['fidelity'] in ('full', 'partial'):
                self.assertRegex(f['fidelity_reason'], r':\d{3,}',
                                 f'{sid} claims {f["fidelity"]} without naming a source line')


if __name__ == '__main__':
    unittest.main()
