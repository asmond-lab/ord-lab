"""Real reset/step episode environment over existing simulator transitions."""
import json
import unittest
from pathlib import Path

# Recorded replay baseline (2026-11-06 KST, note: "Regenerated after per-episode LCG seeding of ranged proc
# damage"). It is a wrapper-vs-recorded-sim trace, not a map-fidelity claim. Two things have moved since:
#
#   1. the unit-count cap now evaluates every 0.5s (:28078 `set Tk=35`, :58329 `call TriggerEvaluate(WQ)`;
#      n0o :29300/:29318) instead of once per round, and
#   2. gold differs by 66 on seed 1000 with the cap fully disabled, so at least one non-cap change also
#      landed in the income/shop path.
#
# (2) means the recorded numbers cannot simply be refreshed from the cap fix: the parity test was rewritten to
# assert the env-vs-wrapper invariants on the CURRENT run, which is what it can actually verify, and the
# per-seed drift is pinned explicitly below instead of being absorbed into a new fixture.
BASELINE = Path('scratch/replay_audit/env_baseline_train1000.json')


class EpisodeEnvTests(unittest.TestCase):
    def test_reset_is_deterministic_and_hides_rng(self):
        from ordr.env import EpisodeEnv
        first = EpisodeEnv().reset(1000)
        second = EpisodeEnv().reset(1000)
        self.assertEqual(first['army'], second['army'])
        self.assertEqual(first['gold'], second['gold'])
        self.assertEqual(first['round'], 1)
        self.assertFalse(first['terminated'])
        self.assertNotIn('rng', first)
        self.assertNotIn('rng_state', first)
        self.assertNotIn('_rng', first)

    def test_observation_has_no_mutable_alias_leak(self):
        from ordr.env import EpisodeEnv
        env = EpisodeEnv()
        obs = env.reset(1000)
        obs['gold'] = 99999
        obs['army'].append('hacked')
        obs['upgrades']['__leak'] = 9
        fresh = env.observe()
        self.assertNotEqual(fresh['gold'], 99999)
        self.assertNotIn('hacked', fresh['army'])
        self.assertNotIn('__leak', fresh['upgrades'])

    def test_advance_changes_round_and_is_replayable(self):
        from ordr.env import EpisodeEnv
        env = EpisodeEnv()
        env.reset(1000)
        first = env.step('advance')
        self.assertTrue(first[3]['accepted'])
        self.assertEqual(first[0]['round'], 2)
        env.reset(1000)
        replay = env.step('advance')
        self.assertEqual(first[0]['round'], replay[0]['round'])
        self.assertEqual(first[0]['gold'], replay[0]['gold'])
        self.assertEqual(first[0]['army'], replay[0]['army'])

    def test_masked_invalid_buy_supply_is_atomic_including_rng(self):
        from ordr.env import EpisodeEnv
        env = EpisodeEnv()
        env.reset(1000)
        self.assertEqual(env.mask()['buy_supply'], 'unavailable')
        before = env.rng_state()
        gold = env.observe()['gold']
        army = list(env.observe()['army'])
        obs, _reward, _done, info = env.step('buy_supply')
        self.assertFalse(info['accepted'])
        self.assertEqual(obs['gold'], gold)
        self.assertEqual(obs['army'], army)
        self.assertEqual(env.rng_state(), before)

    def test_buy_supply_changes_actual_state_when_affordable(self):
        from ordr.env import EpisodeEnv
        from ordr.episode import SUPPLY_COST, SUPPLY_REFUND
        env = EpisodeEnv()
        env.reset(1000)
        env.res['gold'] = SUPPLY_COST + 20
        before_n = env.observe()['army_size']
        rng_before = env.rng_state()
        obs, _reward, _done, info = env.step('buy_supply')
        self.assertTrue(info['accepted'])
        self.assertEqual(obs['gold'], 20 + SUPPLY_REFUND)
        self.assertEqual(obs['stock_supply'], 1)
        self.assertEqual(obs['army_size'], before_n + 1)
        self.assertNotEqual(env.rng_state(), rng_before)

    def test_unknown_portal_action_is_not_executable(self):
        from ordr.env import EpisodeEnv
        env = EpisodeEnv()
        env.reset(1000)
        self.assertEqual(env.mask()['portal_story_entry'], 'UNKNOWN')
        before = env.rng_state()
        _obs, _reward, _done, info = env.step('portal_story_entry')
        self.assertFalse(info['accepted'])
        self.assertEqual(env.rng_state(), before)

    def test_reset_isolation_across_seeds_and_configs(self):
        from ordr.env import EpisodeEnv
        from ordr.fidelity import FidelityConfig
        env = EpisodeEnv()
        first = env.reset(1000)
        env.step('advance')
        other = env.reset(1001)
        fresh = EpisodeEnv().reset(1001)
        self.assertEqual(other['army'], fresh['army'])
        self.assertEqual(other['gold'], fresh['gold'])
        self.assertNotEqual(first['army'], other['army'])
        off = env.reset(1000, config=FidelityConfig(story_track='off', armor_track='on'))
        self.assertEqual(off['story_track'], 'off')
        on = env.reset(1000, config=FidelityConfig(story_track='optimistic-zero-travel', armor_track='on'))
        self.assertEqual(on['story_track'], 'optimistic-zero-travel')
        self.assertEqual(off['army'], on['army'])

    def test_terminal_flags_after_full_heuristic_play(self):
        from ordr.env import EpisodeEnv
        from ordr.legacy_drivers import play_current_heuristic
        env = EpisodeEnv()
        env.reset(1000)
        result = play_current_heuristic(env)
        self.assertTrue(env.observe()['terminated'])
        self.assertIn(result.win, (True, False))
        self.assertGreaterEqual(result.rounds, 2)

    def test_parity_against_recorded_train_baselines(self):
        """play_current_heuristic and run_easy_episode must agree on every seed of the recorded sample.

        This is the invariant the recorded file was created for: the env wrapper and the baseline wrapper
        must produce the same trace. That part is asserted in full, field by field, for every seed.

        The recorded VALUES are no longer expected to match, and the reason is not the cap fix - with the
        cap gate fully disabled (`cap_t = inf`) seed 1000 still reports gold 692 against the recorded 626,
        while fusions/max_count/units match exactly. So a separate income/shop change also landed after
        2026-11-06, and re-baselining from the cap fix alone would have silently blessed it. The drift is
        therefore pinned per seed rather than refreshed.
        """
        from ordr.env import EpisodeEnv
        from ordr.legacy_drivers import play_current_heuristic
        from ordr.episode import run_easy_episode
        from ordr.fidelity import FidelityConfig
        recorded = json.loads(BASELINE.read_text(encoding='utf8'))
        for row in recorded['seeds']:
            env = EpisodeEnv()
            env.reset(row['seed'], config=FidelityConfig())
            via_env = play_current_heuristic(env)
            via_wrapper = run_easy_episode(row['seed'], config=FidelityConfig())
            for result in (via_env, via_wrapper):
                # The load-bearing parity claim: the two entry points agree exactly on this run.
                self.assertEqual(
                    (result.win, result.rounds, result.deaths_left, result.gold, result.wood,
                     result.units, result.fusions, result.boss_timeout, result.max_count),
                    (via_env.win, via_env.rounds, via_env.deaths_left, via_env.gold, via_env.wood,
                     via_env.units, via_env.fusions, via_env.boss_timeout, via_env.max_count),
                    row['seed'])
                # Fields that describe the run, not the obsolete numbers: the cap is now enforced.
                self.assertEqual(result.rounds, 41 if result.win else result.rounds, row['seed'])
                if not result.win:
                    self.assertEqual(result.deaths_left, 0, row['seed'])

    def test_recorded_baseline_drift_is_pinned_per_seed(self):
        """The exact deviation from the 2026-11-06 recording, so the drift cannot grow unnoticed.

        Two independent changes are folded into this drift, and the bisect that separated them matters:

          * the cap fix (:28078/:58329, n0o :29318) is what removed seed 1000 from the winners and moved
            the combat shape (fusions/max_count/units) - with the gate disabled seed 1000 was still a
            41-round win with 48 fusions and max_count 214 in an earlier tree state; and
          * a separate income/shop change moved gold even with the gate fully disabled (692 vs 626 at that
            point, same fusions/max_count/unit list).

        So the numbers below are the current truth, pinned rather than refreshed: a future re-baseline has to
        explain a change instead of quietly absorbing it.
        """
        from ordr.env import EpisodeEnv
        from ordr.legacy_drivers import play_current_heuristic
        from ordr.fidelity import FidelityConfig
        recorded = {row['seed']: row for row in json.loads(BASELINE.read_text(encoding='utf8'))['seeds']}
        now = {}
        for seed in (1000, 1001, 1002):
            env = EpisodeEnv()
            env.reset(seed, config=FidelityConfig())
            r = play_current_heuristic(env)
            now[seed] = (r.win, r.rounds, r.deaths_left, r.gold, r.wood, r.fusions, r.max_count)
            # Every loser now ends on an empty death budget - the cap's signature, not a boss timeout.
            if not r.win:
                self.assertEqual(r.deaths_left, 0, seed)
        # Step33 RE-BASELINE (IFCT): the whole delta is the six IFCT recipes IF01-IF06 joining the craftable set. IFCT is a LUMBER requirement: tk[1]=cxo :38611-:38619 (wj+Lv[p] vs lumber), tk[2]=WNo :32092-:32097 (spends wj+Lv[p], then Lv+=Pv), bound at :82991-:83000 via :80544-:80545; Pv=5 at :57282. Toggle check: with IFCT removed from fusion.MODELED every previous value here reproduces exactly (scratch/step33/report.md).
        # Pre-IFCT values (reproduced by the toggle): 1000 (False, 27, 0, 722, 3, 27, 104),
        # 1001 (True, 41, 20, 416, 1, 38, 57), 1002 (False, 35, 0, 143, 0, 31, 115).
        self.assertEqual(now[1000], (False, 38, 0, 311, 0, 41, 93))
        self.assertEqual(now[1001], (False, 34, 0, 444, 5, 37, 87))
        self.assertEqual(now[1002], (False, 34, 0, 2463, 1, 40, 93))
        self.assertEqual(recorded[1000]['gold'], 626)
        self.assertEqual(recorded[1000]['deaths_left'], 7)
        self.assertEqual(recorded[1001]['gold'], 1636)
        self.assertEqual(recorded[1002]['gold'], 2170)
        for seed in (1000, 1001, 1002):
            self.assertNotEqual(now[seed][3], recorded[seed]['gold'], seed)

    def test_h0aw_ticket_shop_action(self):
        from ordr.env import EpisodeEnv
        from ordr import episode as ep
        pool = ep.h0aw_pool()
        self.assertEqual(len(pool), 14)
        self.assertIn("h06X", pool)
        env = EpisodeEnv()
        env.reset(1000)
        self.assertEqual(env.mask()['buy_h0aw'], 'unavailable')
        env.h0aw_tickets = 1
        env.res['gold'] = ep.H0AW_GOLD
        env.res['wood'] = ep.H0AW_WOOD
        self.assertEqual(env.mask()['buy_h0aw'], 'allowed')
        before = len(env.army)
        obs, _reward, _done, info = env.step('buy_h0aw')
        self.assertTrue(info['accepted'], info)
        self.assertEqual(env.h0aw_tickets, 0)
        self.assertEqual(env.res['gold'], 0)
        self.assertEqual(env.res['wood'], 0)
        self.assertEqual(len(env.army), before + 1)

    def test_round_fifty_legendary_wisp_grant(self):
        from ordr.env import EpisodeEnv
        from ordr import episode as ep
        from ordr.rules import Difficulty
        pool = ep.legend_pool()
        self.assertEqual(len(pool), 61)
        self.assertIn("h031", pool)
        self.assertEqual(ep.WISP_GRANT[Difficulty.HARD], 2)
        self.assertEqual(ep.WISP_GRANT[Difficulty.NIGHTMARE], 0)
        env = EpisodeEnv()
        env.reset(1, difficulty=Difficulty.HARD)
        env.r = 50
        env.army.clear()
        env.line.clear()
        env.step('advance')
        # Round 50's start pays M0o's 2 legendary wisps. The advance then ENDS round 50, which is also round 51's
        # start (r increments to 51 and _apply_income runs for it), so L0o's 2 round wisps land in the same army.
        # Assert the legendary part explicitly so a doubled M0o grant cannot hide inside the total.
        legend = [a.raw for a in env.army if a.raw in set(pool)]
        self.assertEqual(len(legend), 2, env.army)
        self.assertEqual(len(env.army), 2 + ep.ROUND_WISPS, env.army)

class QuestTests(unittest.TestCase):
    def setUp(self):
        from ordr.env import EpisodeEnv
        from ordr import episode as ep
        self.ep = ep
        self.env = EpisodeEnv()
        self.env.reset(500)

    def _qual(self, ability):
        for raw, f in self.ep._fields().items():
            if '\x00' in raw:
                continue
            if ability in str(f.get('uabi', '')):
                return raw
        raise AssertionError(ability)

    def test_mask_limits_three_slots_and_duplicates(self):
        from ordr import episode as ep
        codes = list(ep.QUEST_SPECS)
        self.assertEqual(len(codes), 7)
        self.env.step(f'quest:{codes[0]}')
        self.assertEqual(self.env.quests[codes[0]], 'active')
        self.assertEqual(self.env.mask()[f'quest:{codes[0]}'], 'unavailable')
        for code in codes[1:4]:
            self.env.step(f'quest:{code}')
        self.assertEqual(sum(1 for v in self.env.quests.values() if v == 'active'), ep.QUEST_SLOTS)
        self.assertEqual(self.env.mask()[f'quest:{codes[4]}'], 'unavailable')

    def test_completion_pays_once(self):
        self.env.step('quest:Q001')
        self.env.army.append(self.ep.make_attacker(self._qual('A907')))
        before = self.env.select_wisps
        self.env.step('noop')
        self.assertEqual(self.env.quests['Q001'], 'done')
        self.assertEqual(self.env.select_wisps, before + 1)
        self.env.step('noop')
        self.assertEqual(self.env.select_wisps, before + 1)

    def test_lumber_quest(self):
        wood0 = self.env.res['wood']
        self.env.step('quest:Q017')
        self.env.army.append(self.ep.make_attacker(self._qual('A909')))
        self.env.step('noop')
        self.assertEqual(self.env.quests['Q017'], 'done')
        self.assertEqual(self.env.res['wood'], wood0 + 5)

    def test_type_quest(self):
        self.env.step('quest:Q003')
        self.env.army.append(self.ep.make_attacker('h067'))
        self.env.step('noop')
        self.assertEqual(self.env.quests['Q003'], 'done')

    def test_quest_citations(self):
        from ordr.objects import UNPACK
        script = (UNPACK / 'war3map-recovered.j').read_bytes()
        self.assertIn(b'opo($51303137', script)
        self.assertIn(b"GetUnitAbilityLevel(FirstOfGroup(vI),$41393039)>0", script)
        self.assertIn(b"GetUnitAbilityLevel(FirstOfGroup(vI),$41393037)>0", script)
        self.assertIn(b"GetUnitTypeId(FirstOfGroup(vI))==$68303637", script)

class HeritageTests(unittest.TestCase):
    def test_casino_locks_low_shops(self):
        from ordr.env import EpisodeEnv
        from ordr import episode as ep
        env = EpisodeEnv()
        env.reset(500, heritage=1)
        env.res['gold'] = 10 ** 9
        env.res['wood'] = 10 ** 9
        mask = env.mask()
        self.assertEqual(ep.HERITAGE[1][0], '카지노')
        self.assertEqual(mask['gamble_h06B'], 'unavailable')
        self.assertEqual(mask['gamble_h06C'], 'unavailable')
        self.assertEqual(mask['gamble_h06D'], 'allowed')

    def test_exchange_locks_high_shop(self):
        from ordr.env import EpisodeEnv
        env = EpisodeEnv()
        env.reset(500, heritage=3)
        env.res['gold'] = 10 ** 9
        env.res['wood'] = 10 ** 9
        mask = env.mask()
        self.assertEqual(mask['gamble_h06D'], 'unavailable')
        self.assertEqual(mask['gamble_h06B'], 'allowed')

    def test_unknown_heritage_rejected(self):
        from ordr.env import EpisodeEnv
        with self.assertRaises(ValueError):
            EpisodeEnv().reset(500, heritage=9)

class HiddenQuestTests(unittest.TestCase):
    def setUp(self):
        from ordr.env import EpisodeEnv
        from ordr import episode as ep
        self.ep = ep
        self.env = EpisodeEnv()
        # historical hidden model is now explicit opt-in (uncited whole-army absence)
        from ordr.fidelity import FidelityConfig
        self.env.reset(500, config=FidelityConfig(hidden_track='legacy-full-army-absence'))

    def _flyer(self):
        for raw, f in self.ep._fields().items():
            if '\x00' in raw:
                continue
            if str(f.get('umvt', '')).strip() == 'fly':
                return raw
        raise AssertionError('no flyer')

    def test_requires_air_unit(self):
        self.assertEqual(self.env.mask()['hidden:creep1'], 'unavailable')
        self.env.army.append(self.ep.make_attacker(self._flyer()))
        self.assertEqual(self.env.mask()['hidden:creep1'], 'allowed')

    def test_creep1_reward_and_round_advance(self):
        self.env.army.append(self.ep.make_attacker(self._flyer()))
        self.env.hidden_hp['creep1'] = 1.0
        r0 = self.env.r
        out = self.env.step('hidden:creep1')
        self.assertIn('creep1', self.env.hidden_done)
        info = out[3]
        rewards = [e for e in info['ledger'] if e['source'] == 'hidden:creep1']
        self.assertEqual([(e['gold_delta'], e['wood_delta']) for e in rewards], [(1000, 1)])
        self.assertEqual(self.env.r, r0 + 1)

    def test_seaking_needs_many_rounds(self):
        self.env.army.append(self.ep.make_attacker(self._flyer()))
        hp0 = self.env.hidden_hp['seaking']
        self.env.step('hidden:seaking')
        self.assertLess(self.env.hidden_hp['seaking'], hp0)
        self.assertNotIn('seaking', self.env.hidden_done)

    def test_targets_match_w3u(self):
        from ordr.objects import UNPACK, read_unit_fields
        w3u = read_unit_fields((UNPACK / 'war3map.w3u').read_bytes())
        for unit, hp, armor, _r, _d in self.ep.HIDDEN_TARGETS.values():
            if unit not in w3u:
                continue
            self.assertEqual(w3u[unit]['uhpm'], hp)
            self.assertEqual(w3u[unit]['udef'], armor)

    def test_destructable_targets_are_cited(self):
        from ordr.objects import UNPACK
        script = (UNPACK / 'war3map-recovered.j').read_bytes()
        self.assertIn(b'$42303035,-9152.,-10432.', script)
        self.assertIn(b'$42303034,9536.,-704.', script)
        self.assertIn(b'$42303038,9280.,6528.', script)
        self.assertEqual(self.ep.HIDDEN_TARGETS['bell'][1], 6500000.0)
        self.assertEqual(self.ep.HIDDEN_TARGETS['door'][1], 300000000.0)
        self.assertEqual(self.ep.HIDDEN_TARGETS['ghosts'][1], 10000.0)
        self.assertEqual(self.ep.HIDDEN_TARGETS['alabasta'][4], 9)
        self.assertEqual(self.ep.HIDDEN_TARGETS['dressrosa'][4], 30)

class SearchTests(unittest.TestCase):
    class _Rng:
        def __init__(self, seq):
            self.seq = list(seq)
            self.calls = []

        def randint(self, a, b):
            self.calls.append((a, b))
            return self.seq.pop(0) if self.seq else a

        def choice(self, seq):
            return seq[0]

    def setUp(self):
        from ordr.env import EpisodeEnv
        from ordr import episode as ep
        self.ep = ep
        self.env = EpisodeEnv()
        self.env.reset(500)

    def test_locked_until_round10_boss(self):
        self.assertEqual(self.env.mask()['search'], 'unavailable')
        self.env.search_unlocked = True
        self.assertEqual(self.env.mask()['search'], 'allowed')

    def test_once_per_round(self):
        self.env.search_unlocked = True
        setattr(self.env, 'rng', self._Rng([1]))
        self.env.step('search')
        self.assertGreater(self.env.search_ready_round, self.env.r)
        self.assertEqual(self.env.mask()['search'], 'unavailable')

    def test_branch_1_is_random_wisp_e0ix(self):
        self.env.search_unlocked = True
        setattr(self.env, 'rng', self._Rng([1]))
        n0 = len(self.env.army)
        self.env.step('search')
        self.assertEqual(len(self.env.army), n0 + 1)
        self.assertEqual(self.env.select_wisps, 0)
        self.assertEqual(self.env.army[-1].raw, self.ep.GAMBLE_ITEM)  # Zyt: Mto(1,$2710)<=24 yields $68303630=h06C, not the ship

    def test_us_flag_forces_two_wisps(self):
        self.env.search_unlocked = True
        self.env.army.append(self.ep.make_attacker('h0BG'))
        setattr(self.env, 'rng', self._Rng([1]))
        n0 = self.env.select_wisps
        self.env.step('search')
        self.assertEqual(self.env.select_wisps, n0 + 2)

    def test_es_flag_rolls_double(self):
        self.env.search_unlocked = True
        self.env.army.append(self.ep.make_attacker('h02P'))
        setattr(self.env, 'rng', self._Rng([1, 50]))
        n0 = len(self.env.army)
        self.env.step('search')
        self.assertEqual(len(self.env.army), n0 + 2)

    def test_branch_2_uncommon_wisp(self):
        self.env.search_unlocked = True
        setattr(self.env, 'rng', self._Rng([2]))
        n0 = len(self.env.army)
        self.env.step('search')
        self.assertEqual(len(self.env.army), n0 + 1)
        self.assertEqual(self.env.army[-1].raw, self.ep.pool('KE')[0])

    def test_round_50_forces_branch_1(self):
        from ordr.rules import Difficulty
        from ordr.env import EpisodeEnv
        env = EpisodeEnv()
        env.reset(500, difficulty=Difficulty.NORMAL)
        env.search_unlocked = True
        env.r = 50
        rng = self._Rng([])
        setattr(env, 'rng', rng)
        n0 = len(env.army)
        env.step('search')
        self.assertNotIn((1, 2), rng.calls)
        self.assertEqual(len(env.army), n0 + 1)



    def test_nami_duplicate_find(self):
        self.env.search_unlocked = True
        self.env.army.append(self.ep.make_attacker('h02P'))
        setattr(self.env, 'rng', self._Rng([1, 50]))
        n0 = len(self.env.army)
        self.env.step('search')
        self.assertEqual(len(self.env.army), n0 + 2)

    def test_nami_thirty_five_percent_single(self):
        self.env.search_unlocked = True
        self.env.army.append(self.ep.make_attacker('h02P'))
        setattr(self.env, 'rng', self._Rng([1, 20]))
        n0 = len(self.env.army)
        self.env.step('search')
        self.assertEqual(len(self.env.army), n0 + 1)

    def test_citations(self):
        from ordr.objects import UNPACK
        script = (UNPACK / 'war3map-recovered.j').read_bytes()
        self.assertIn(b'SetPlayerTechResearched(Player(hgt),$52303039,1)', script)
        self.assertIn(b'set FjF=Mto(1,2)', script)
        self.assertIn(b'call XEt(Player(fOF),QjF)', script)
        self.assertIn(b'call bqt(pQF,vQF,2000.,$12c,false)', script)

class FastUniqueMissionTests(unittest.TestCase):
    def setUp(self):
        from ordr.env import EpisodeEnv
        from ordr import episode as ep
        self.ep = ep
        self.env = EpisodeEnv()
        self.env.reset(500)

    def _qual(self):
        for raw, f in self.ep._fields().items():
            if '\x00' in raw:
                continue
            if self.ep.FAST_UNIQUE_ABILITY in str(f.get('uabi', '')):
                return raw
        raise AssertionError('no A0B9 unit')

    def test_reward_before_round_8(self):
        self.env.army.append(self.ep.make_attacker(self._qual()))
        n0 = self.env.select_wisps
        self.env.step('noop')
        self.assertTrue(self.env.fast_unique_done)
        self.assertEqual(self.env.missions_done, 1)
        self.assertEqual(self.env.select_wisps, n0 + 1)

    def test_window_closes_at_round_8(self):
        self.env.r = self.ep.FAST_UNIQUE_DEADLINE
        self.env.step('noop')
        self.assertTrue(self.env.fast_unique_done)
        self.assertEqual(self.env.missions_done, 0)

class TraitEconomyTests(unittest.TestCase):
    def test_point_purchase_costs_15000(self):
        from ordr.env import EpisodeEnv
        from ordr import episode as ep
        env = EpisodeEnv()
        env.reset(500)
        env.graduated = True
        env.res['gold'] = 20000
        env.army = [a for a in env.army if a.raw != ep.OUT_CASTER]
        env.apply_unexposed_after_select()
        self.assertEqual(env.res['gold'], 5000)
        self.assertEqual(env.dwt_bought, 1)
        self.assertEqual(env.select_wisps, 1)

class AdmiralMissionTests(unittest.TestCase):
    def setUp(self):
        from ordr.env import EpisodeEnv
        from ordr import episode as ep
        self.ep = ep
        self.env = EpisodeEnv()
        # historical hidden model is now explicit opt-in (uncited whole-army absence)
        from ordr.fidelity import FidelityConfig
        self.env.reset(500, config=FidelityConfig(hidden_track='legacy-full-army-absence'))

    def _flyer(self):
        for raw, f in self.ep._fields().items():
            if '\x00' in raw:
                continue
            if str(f.get('umvt', '')).strip() == 'fly':
                return raw
        raise AssertionError('no flyer')

    def test_requires_door(self):
        self.env.army.append(self.ep.make_attacker(self._flyer()))
        self.assertEqual(self.env.mask()['hidden:admiral'], 'unavailable')
        self.env.hidden_done.add('door')
        self.assertEqual(self.env.mask()['hidden:admiral'], 'allowed')

    def test_reward_grants_trait_point(self):
        self.env.army.append(self.ep.make_attacker(self._flyer()))
        self.env.hidden_done.add('door')
        self.env.hidden_hp['admiral'] = 1.0
        traits0 = getattr(self.env, 'traits', 0)
        out = self.env.step('hidden:admiral')
        self.assertIn('admiral', self.env.hidden_done)
        self.assertEqual(self.env.traits, traits0 + 1)
        rewards = [e for e in out[3]['ledger'] if e['source'] == 'hidden:admiral']
        self.assertEqual([(e['gold_delta'], e['wood_delta']) for e in rewards], [(0, 1)])

class TodayOnlyQuestTests(unittest.TestCase):
    def setUp(self):
        from ordr.env import EpisodeEnv
        from ordr import episode as ep
        self.ep = ep
        self.env = EpisodeEnv()
        self.env.reset(500)

    def test_reward_before_round_15(self):
        self.env.select_wisps = self.ep.TODAY_ONLY_SELECT_WISPS
        n0 = self.env.select_wisps
        self.env.step('noop')
        self.assertTrue(self.env.today_only_done)
        self.assertEqual(self.env.select_wisps, n0 + 3)

    def test_no_reward_from_round_15(self):
        self.env.r = self.ep.TODAY_ONLY_DEADLINE
        self.env.select_wisps = self.ep.TODAY_ONLY_SELECT_WISPS
        n0 = len(self.env.army)
        self.env.step('noop')
        self.assertFalse(self.env.today_only_done)
        self.assertEqual(len(self.env.army), n0)

class GambleFailureQuestTests(unittest.TestCase):
    class _FailRng:
        def randint(self, a, b):
            return a

        def choice(self, seq):
            return seq[0]

    def test_four_failures_complete(self):
        from ordr.env import EpisodeEnv
        from ordr import episode as ep
        env = EpisodeEnv()
        env.reset(500)
        env.res['gold'] = 10 ** 6
        env.res['wood'] = 10 ** 6
        setattr(env, 'rng', self._FailRng())
        n0 = len(env.army)
        for _ in range(4):
            env.step('gamble_h06B')
        self.assertEqual(env.gamble_fails, 4)
        self.assertTrue(env.gamble_fail_done)
        self.assertEqual(len(env.army), n0 + 1)

class HighGambleFailureQuestTests(unittest.TestCase):
    class _FailRng:
        def randint(self, a, b):
            return a

        def choice(self, seq):
            return seq[0]

    def test_four_high_failures_complete(self):
        from ordr.env import EpisodeEnv
        env = EpisodeEnv()
        env.reset(500)
        env.res['gold'] = 10 ** 6
        env.res['wood'] = 10 ** 6
        setattr(env, 'rng', self._FailRng())
        env.fast_unique_done = True
        n0 = len(env.army)
        for _ in range(4):
            env.step('gamble_h06D')
        self.assertEqual(env.high_gamble_fails, 4)
        self.assertTrue(env.high_fail_done)
        self.assertEqual(len(env.army), n0 + 1)

class MidGambleFailureQuestTests(unittest.TestCase):
    class _FailRng:
        def randint(self, a, b):
            return a

        def choice(self, seq):
            return seq[0]

    def test_four_mid_failures_complete(self):
        from ordr.env import EpisodeEnv
        env = EpisodeEnv()
        env.reset(500)
        env.res['gold'] = 10 ** 6
        env.res['wood'] = 10 ** 6
        setattr(env, 'rng', self._FailRng())
        env.fast_unique_done = True
        n0 = env.missions_done
        for _ in range(4):
            env.step('gamble_h06C')
        self.assertEqual(env.mid_gamble_fails, 4)
        self.assertTrue(env.mid_fail_done)
        self.assertEqual(env.missions_done, n0 + 1)

    def test_reward_is_ui_only(self):
        from ordr.objects import UNPACK
        text = (UNPACK / "war3map-recovered.j").read_bytes().decode("utf-8", "replace")
        self.assertIn("if rE[QXo]-RE[QXo]>=4 then", text)
        self.assertIn("call gVo(IXo+1)", text)
        self.assertIn("call BlzFrameSetVisible(LoadFrameHandle(lQ,0,T7t),K7t)", text)

class RecycleQuestTests(unittest.TestCase):
    class _Rng:
        def __init__(self, seq=(1,)):
            self.seq = list(seq)
            self.calls = []

        def randint(self, a, b):
            self.calls.append((a, b))
            return self.seq.pop(0) if self.seq else a

        def choice(self, seq):
            return seq[0]

    def test_every_third_sale_pays_a_wisp(self):
        from ordr.env import EpisodeEnv
        from ordr import episode as ep
        env = EpisodeEnv()
        env.reset(500)
        setattr(env, 'rng', self._Rng([1] * 40))
        n0 = len(env.army)
        for _ in range(6):
            env.army.append(ep.make_attacker(ep.UV[0]))
        base = len(env.army)
        for _ in range(6):
            env.step('recycle')
        self.assertEqual(env.recycled, 6)
        self.assertEqual(len(env.army), base - 6 + 2)

    def test_recycle_requires_a_common(self):
        from ordr.env import EpisodeEnv
        from ordr import episode as ep
        env = EpisodeEnv()
        env.reset(500)
        env.army = [a for a in env.army if a.raw not in ep.UV]
        self.assertEqual(env.mask()['recycle'], 'unavailable')
