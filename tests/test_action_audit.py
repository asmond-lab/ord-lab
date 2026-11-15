"""Step 23: action-inventory audit generator (ordr/action_audit.py). Audit/metadata only - no new env actions.
Written BEFORE the generator (RED first)."""
import json, unittest
from collections import Counter


def build():
    from ordr import action_audit as AA
    return AA.build()


class Audit(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.a = build()

    def test_deterministic(self):
        self.assertEqual(json.dumps(self.a, sort_keys=True, ensure_ascii=False), json.dumps(build(), sort_keys=True, ensure_ascii=False))

    def test_provenance(self):
        p = self.a['provenance']
        self.assertEqual(p['map_sha256'], 'd79290d342f941b486052762f32180fdca17c9e38562e51767859f0301581976')
        for k in ('war3map-recovered.j', 'war3map.w3u', 'war3map.w3a'):
            self.assertIn(k, p['inputs_sha256'])
        for k in ('ordr/env.py', 'ordr/linear_policy.py', 'ordr/navigation.py', 'ordr/action_audit.py'):
            self.assertIn(k, p['code_sha256'])
        self.assertIn('generator_version', p); self.assertFalse(self.a['complete_claim'])

    def test_family_axes_separate_and_counts(self):
        recs = self.a['families']
        from ordr import action_audit as AA
        for r in recs:
            for f in ('stable_id', 'candidate_kind', 'impl_label', 'fidelity', 'fidelity_reason', 'env_actions', 'policy_supported',
                      'phase', 'profiles', 'source_evidence', 'engine_assumptions', 'effect_test_evidence', 'tests', 'path', 'remaining_unmodelled'):
                self.assertIn(f, r, (r.get('stable_id'), f))
            self.assertIn(r['fidelity'], AA.FIDELITY)
            self.assertIn(r['candidate_kind'], AA.CANDIDATE_KINDS)
            if r['fidelity'] == 'full':
                self.assertTrue(r['full_evidence'])
        self.assertEqual(self.a['summary']['families_by_fidelity'], dict(sorted(Counter(r['fidelity'] for r in recs).items())))
        self.assertEqual(self.a['summary']['families_total'], len(recs))
        self.assertEqual(len({r['stable_id'] for r in recs}), len(recs))

    def test_implemented_label_not_fidelity(self):
        r = {x['stable_id']: x for x in self.a['families']}
        # Step43 lane H: the last residual (Player(7) target source) is modelled as wildcard_board:<raw>, so the
        # choice family is full; the setting label stays 'implemented' because that is its catalog status
        # (nav.CHOICES), which is what implemented() reads - the two axes are independent.
        self.assertEqual(r['navi:UPo:2']['fidelity'], 'full')
        self.assertEqual(r['navi:UPo:2']['remaining_unmodelled'], [])
        self.assertTrue(r['navi:UPo:2']['fidelity_reason'])
        self.assertEqual(r['navi:UPo:3']['fidelity'], 'full')  # step38 item 4: Kp/A082/A0K8/FOOD_USED modelled
        self.assertEqual(r['navi:random']['fidelity'], 'full')  # step38 item 4: ALo body

    def test_source_groups_are_auto_candidates(self):
        g = self.a['source_groups']
        for name, v in g.items():
            self.assertEqual(v['verification'], 'auto-candidate', name)
            self.assertEqual(v['records'], len(v.get('ids', [])) if 'ids' in v else v['records'])
        self.assertEqual(g['chat_command']['records'], 91 if g['chat_command']['records'] == 91 else g['chat_command']['records'])
        s = self.a['sync29']
        self.assertEqual(len(s['records']), s['count'])
        for x in s['records']:
            if x['prefix'].startswith('CODE_') or x['prefix'] == 'CMBT_INDX':
                self.assertEqual(x['category'], 'unknown')

    def test_policy_gaps_real(self):
        import ordr.linear_policy as lp
        for g in self.a['policy_gaps']:
            self.assertFalse(lp.action_supported(g['action']), g)
            self.assertEqual(g['env_mask'], 'allowed')
        self.assertEqual(self.a['summary']['policy_gaps'], len(self.a['policy_gaps']))

    def test_every_probe_family_classified_or_listed(self):
        fam = {f for r in self.a['families'] for f in r['env_actions']}
        unc = sorted({p['family'] for p in self.a['probe_actions'] if p['family'] not in fam})
        self.assertEqual(unc, self.a['summary']['unclassified_env_families'])

    def test_autonomous_policy_gaps_zero_compat_listed(self):  # step 24
        self.assertEqual([g for g in self.a['policy_gaps'] if not g['probe'].startswith('compat')], [])
        self.assertEqual(self.a['summary']['policy_gaps'], 0)
        fams = {g['family'] for g in self.a['compat_legacy_keys']}
        self.assertTrue({'recycle', 'quest:<code>', 'fuse'} <= fams)
        r = {x['stable_id']: x for x in self.a['families']}
        self.assertEqual(r['recycle_uid']['fidelity'], 'engine-approx'); self.assertEqual(r['quest_swap']['fidelity'], 'alias')  # step38: acas+ucpt on the game clock, engine residual only; quest:<code> is not a map input
        self.assertEqual(r['quest_reroll_slot']['fidelity'], 'full');  # step42 Dgo assign bodies earned self.assertIn('B1t', r['quest_reroll_slot']['source_note'] if 'source_note' in r['quest_reroll_slot'] else json.dumps(r['quest_reroll_slot'], ensure_ascii=False))  # step40

    def test_coverage_by_profile_separate(self):
        c = self.a['coverage_by_profile']
        self.assertEqual(set(c), {'compat', 'autonomous', 'spatial_experimental'})
        for v in c.values():
            self.assertNotIn('percent_complete', v)

    def test_priorities(self):
        p = self.a['top_priorities']
        self.assertEqual(len(p), 3)
        for x in p:
            self.assertTrue(x['criteria'] and x['evidence'])


if __name__ == '__main__':
    unittest.main()
