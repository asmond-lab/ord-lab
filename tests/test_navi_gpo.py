"""Step 21: 패왕의길 gPo(1..3) (:5801-:5877) via qPo (:65569), Ev counter (only writer dco :49320), KING recipe check
vxo (:74416), 로얄로더 gCo/lPo retro (:13110/:58704) + dco (:49323). Plus Step 20 exchange mid-combat check.
Written BEFORE implementation (RED first)."""
import unittest
from ordr import episode as ep, navigation as nav, linear_policy as lp, unit_state as US
from ordr.trait_use import _map_text
from test_wildcard_autonomy import auto_env

L = _map_text().split('\n')
KING_AB = 'A007'   # usable recipe with a KING requirement; first output h05I carries a top-tier ability


def give(e, ab):
    rc = next(r for r in ep.recipes() if r[0] == ab); _a, un, g, w, out = rc
    e.res['gold'] += g + 10 ** 6; e.res['wood'] += w + 50
    for k, n in un.items():                    # TEST FIXTURE ingredients
        for _ in range(n):
            e.army.append(ep.make_attacker(k))
    e._ensure_ids()


def snap(e):
    return (e.rng.getstate(), dict(e.res), len(e.army), e.navigation, e.vv, e.top_tier, e.held_wisps, e.pending_wisps)


class Citations(unittest.TestCase):
    def test_lines(self):
        self.assertIn('if Ev[mPo]>=1 then', L[5806]); self.assertIn('if Ev[mPo]>=2 then', L[5824]); self.assertIn('if Ev[mPo]>=2 then', L[5842])
        self.assertIn('set vv[mPo]=1', L[5816]); self.assertIn('$68304338', L[5867]); self.assertIn('$41304949,2', L[5869])
        self.assertIn('set Ev[Hco]=Ev[Hco]+1', L[49319]); self.assertIn('$4830424b', L[49318])
        self.assertIn('if vv[pxo]==1 then', L[74419]); self.assertIn('elseif Ev[pxo]>=1 then', L[74422])
        self.assertIn('$41304957', L[49324]); self.assertIn('$41305651', L[49326])
        writes = [i for i, l in enumerate(L) if 'set Ev[' in l]
        self.assertEqual(writes, [49319])       # Ev has exactly one writer (monotonic +1)


class Pure(unittest.TestCase):
    def test_top_tier_rule(self):
        from ordr import fusion_counters as FC
        self.assertTrue(FC.top_tier(ep.make_attacker('h05I')))
        for raw in ('H0BK', 'h057'):                     # excluded types (:49319)
            a = ep.make_attacker(raw); a.abilities = frozenset({'A905'})
            self.assertFalse(FC.top_tier(a))
        a = ep.make_attacker('h03T'); self.assertFalse(FC.top_tier(a))
        a.abilities = frozenset({'A909'}); self.assertTrue(FC.top_tier(a))
        a.removed = frozenset({'A909'}); self.assertFalse(FC.top_tier(a))

    def test_king_recipes(self):
        from ordr import fusion_counters as FC
        self.assertIn(KING_AB, FC.KING_RECIPES); self.assertNotIn('A037', FC.KING_RECIPES)

    def test_king_block(self):
        from ordr import fusion_counters as FC
        self.assertEqual([FC.king_blocked(v, n) for v, n in ((0, 5), (1, 0), (2, 0), (2, 1), (3, 0), (3, 1))],
                         [False, True, False, True, False, True])


class Choose(unittest.TestCase):
    def test_masks_by_ev(self):
        for ev, want in ((0, ('allowed',) * 3), (1, ('unavailable', 'allowed', 'allowed')), (2, ('unavailable',) * 3)):
            e = auto_env(); e.r = 20; e.top_tier = ev
            self.assertEqual(tuple(e.mask()[f'navi:gPo:{i}'] for i in (1, 2, 3)), want, ev)

    def test_fail_no_change(self):
        e = auto_env(); e.r = 20; e.top_tier = 1; s = snap(e)
        self.assertFalse(e.step('navi:gPo:1')[3]['accepted']); self.assertEqual(snap(e), s)
        e.r = 19; e.top_tier = 0; s = snap(e)
        self.assertFalse(e.step('navi:gPo:2')[3]['accepted']); self.assertEqual(snap(e), s)

    def test_choose_each_h0c8(self):
        for i, name in ((1, '계엄령'), (2, '바운티헌터'), (3, '로얄로더')):
            e = auto_env(); e.r = 20; st = e.rng.getstate(); n = len(e.army)
            self.assertTrue(e.step(f'navi:gPo:{i}')[3]['accepted'])
            self.assertEqual((e.navigation, e.vv, e.rng.getstate()), (name, i, st))
            new = e.army[n:]; self.assertEqual([a.raw for a in new], ['h0C8'])
            self.assertEqual(new[0].ability_levels, {'A0II': 2} if i == 1 else None)
            e.observe(); p = e.world.position(new[0].uid); self.assertEqual((p['state'], p['order']), ('known_created', 'holdposition'))
            for a in ('navi:gPo:1', 'navi:gPo:2', 'navi:gPo:3', 'navi:UPo:1', 'navi:PPo:3'):
                self.assertFalse(e.step(a)[3]['accepted'])   # DW one-time
            self.assertIn('vv', e.observe()['paewang_contract'])


class Ev(unittest.TestCase):
    def test_ev_counts_fusion_not_presence(self):
        e = auto_env(); give(e, KING_AB); st = e.rng.getstate()
        self.assertTrue(e.step(f'fuse:{KING_AB}')[3]['accepted']); self.assertEqual(e.top_tier, 1)
        out = next(a for a in e.army if a.raw == 'h05I'); e.army.remove(out)   # unit leaves -> Ev unchanged
        self.assertEqual(e.top_tier, 1)
        e2 = auto_env(); e2.army.append(ep.make_attacker('h05I')); e2.army.append(ep.make_attacker('h05I')); e2._ensure_ids()
        self.assertEqual(e2.top_tier, 0)   # owning (even two of the same raw) is not Ev

    def test_king_blocked_after_choice(self):
        e = auto_env(); e.r = 20; e.step('navi:gPo:1'); give(e, KING_AB)
        self.assertNotIn(KING_AB, e.mask()['available_fuses']); s = snap(e)
        self.assertFalse(e.step(f'fuse:{KING_AB}')[3]['accepted']); self.assertEqual(snap(e), s)
        self.assertIn('A037', ep.recipes() and [r[0] for r in ep.recipes()])

    def test_bounty_cap_one(self):
        e = auto_env(); e.r = 20; e.step('navi:gPo:2'); give(e, KING_AB)
        self.assertIn(KING_AB, e.mask()['available_fuses']); e.step(f'fuse:{KING_AB}'); self.assertEqual(e.top_tier, 1)
        give(e, KING_AB); self.assertNotIn(KING_AB, e.mask()['available_fuses'])

    def test_royal_retro_and_future(self):
        e = auto_env(); old = ep.make_attacker('h05I'); plain = ep.make_attacker('h03T'); e.army += [old, plain]; e._ensure_ids()
        e.r = 20; st = e.rng.getstate(); e.step('navi:gPo:3')
        self.assertTrue(US.has_ability(old, 'A0IW') and US.has_ability(old, 'A0VQ'))   # gCo via lPo enum
        self.assertFalse(US.has_ability(plain, 'A0IW')); self.assertEqual(e.top_tier, 0); self.assertEqual(e.rng.getstate(), st)
        give(e, KING_AB); e.step(f'fuse:{KING_AB}')
        new = [a for a in e.army if a.raw == 'h05I' and a is not old][0]
        self.assertTrue(US.has_ability(new, 'A0VQ')); self.assertEqual(e.top_tier, 1)


class ExchangeCombat(unittest.TestCase):
    def test_exchange_needs_kompu_not_a_build_phase(self):
        e = auto_env(mode='event'); e.r = 20; e.step('navi:PPo:3'); e.kompu = 0
        self.assertTrue(e.step('advance')[3]['accepted']); self.assertIsNotNone(e._rc)
        for ab in ('A0CI', 'A0EZ', 'A0DB', 'A0IY', 'A0JR'):
            self.assertEqual(e.mask()[f'exchange:{ab}'], 'unavailable',
                             'these recipes need 콤푸 charges, which is why they are unavailable here')
        e.kompu = 9
        self.assertEqual(e.mask()['exchange:A0CI'], 'allowed',
                         'with charges the exchange is available regardless of the round phase')

    def test_a0iy_spawn_order_none_explicit(self):
        e = auto_env(); e.r = 20; e.step('navi:PPo:3'); e.kompu = 5; n = len(e.army); e.step('exchange:A0IY')
        e.observe(); p = e.world.position(e.army[n].uid); self.assertEqual((p['state'], p['order']), ('known_created', 'none'))   # pco :64499 issues no order


class Policy(unittest.TestCase):
    def test_supported_schema(self):
        for i in (1, 2, 3):
            self.assertTrue(lp.action_supported(f'navi:gPo:{i}'))
        self.assertFalse(lp.action_supported('navi:gPo:4'))
        self.assertEqual(lp.SCHEMA_VERSION, 28)  # step36 v20: designer thresholds deprecated + raw cap/fuses appended  # step35 v19: DPS slots deprecated + shown damage appended  # step 26 QUEST_SLOT_FEATURES (v18)  # step 25 QUEST_SWAP_FEATURES (v17)  # step 24 RECYCLE_FEATURES appended (v16)  # step 22 appended CPO_FEATURES after v14
        self.assertEqual(lp.FEATURE_SCHEMA_V13, lp.FEATURE_SCHEMA_V12 + list(lp.PPO3_FEATURES))
        self.assertEqual(lp.FEATURE_SCHEMA_V14, lp.FEATURE_SCHEMA_V13 + list(lp.GPO_FEATURES))
        self.assertEqual(lp.FEATURE_SCHEMA[:len(lp.FEATURE_SCHEMA_V14)], lp.FEATURE_SCHEMA_V14)

    def test_policy_legal_each(self):
        e = auto_env(); e.r = 20; legal = lp.policy_legal_actions(e.observe())
        for i in (1, 2, 3):
            self.assertIn(f'navi:gPo:{i}', legal)

    def test_label(self):
        c = nav.coverage()
        for i in (1, 2, 3):
            self.assertIn(f'navi:gPo:{i}', c['partial'])


if __name__ == '__main__':
    unittest.main()
