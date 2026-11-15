"""Policy-controlled EpisodeEnv: no hidden advance spending, expanded economy actions."""
import json
import unittest
from pathlib import Path

from ordr.env import EpisodeEnv
from ordr.legacy_drivers import play_current_heuristic

REWARD_CLEAR = 1
REWARD_DEFEAT = -1
from ordr import episode as ep
from ordr.fidelity import FidelityConfig


class PolicyControlTests(unittest.TestCase):
    def test_policy_advance_does_not_auto_spend(self):
        legacy = EpisodeEnv()
        legacy.reset(1000, control_mode='legacy')
        policy = EpisodeEnv()
        policy.reset(1000, control_mode='policy')
        self.assertEqual(policy.observe()['control_mode'], 'policy')
        self.assertEqual(policy.observe()['in_combat_shop_purchases'], 'disabled')
        self.assertEqual(legacy.observe()['in_combat_shop_purchases'], 'legacy_auto')
        legacy.res['gold'] = 20000
        policy.res['gold'] = 20000
        legacy.step('advance')
        policy.step('advance')
        self.assertEqual(policy.researched, 0)
        self.assertEqual(policy.high_won, 0)
        self.assertTrue(legacy.researched > 0 or legacy.high_won > 0)
        self.assertFalse(any(entry['kind'] == 'legacy_auto' for entry in policy.ledger))
        self.assertFalse(any(entry['kind'] == 'voluntary' for entry in policy.ledger))

    def test_research_action_cited_cost_and_invalid_atomic(self):
        env = EpisodeEnv()
        env.reset(1000, control_mode='policy')
        env.res['gold'] = 50000
        env.res['wood'] = 50
        available = env.mask()['available_research']
        self.assertTrue(available)
        uid = available[0]
        gold0, wood0 = env.res['gold'], env.res['wood']
        cost_g, cost_w = ep.UP.next_cost(uid, env.levels.get(uid, 0))
        level0 = env.levels.get(uid, 0)
        rng0 = env.rng_state()
        obs, reward, _done, info = env.step('research:' + uid)
        self.assertTrue(info['accepted'])
        self.assertEqual(info['effective_action'], 'research:' + uid)
        self.assertEqual(obs['gold'], gold0 - cost_g)
        self.assertEqual(obs['wood'], wood0 - cost_w)
        self.assertEqual(env.levels[uid], level0 + 1)
        self.assertEqual(reward, 0)
        self.assertEqual(env.rng_state(), rng0)
        before = env.rng_state()
        gold = env.res['gold']
        _obs, _reward, _done, info = env.step('research:NOTREAL')
        self.assertFalse(info['accepted'])
        self.assertEqual(env.res['gold'], gold)
        self.assertEqual(env.rng_state(), before)

    def test_named_gambles_unambiguous_and_atomic(self):
        env = EpisodeEnv()
        env.reset(1000, control_mode='policy')
        self.assertEqual(env.mask()['gamble_h06C'], 'unavailable')
        rng0 = env.rng_state()
        gold0 = env.res['gold']
        _obs, _reward, _done, info = env.step('gamble_h06C')
        self.assertFalse(info['accepted'])
        self.assertEqual(env.res['gold'], gold0)
        self.assertEqual(env.rng_state(), rng0)
        env.res['gold'] = ep.MID_GOLD
        env.res['wood'] = ep.MID_WOOD
        rng1 = env.rng_state()
        obs, _reward, _done, info = env.step('gamble_h06C')
        self.assertTrue(info['accepted'])
        self.assertEqual(info['effective_action'], 'gamble_h06C')
        self.assertEqual(obs['gold'], 0)
        self.assertEqual(obs['wood'], 0)
        self.assertNotEqual(env.rng_state(), rng1)
        voluntary = [e for e in info['ledger'] if e['kind'] == 'voluntary']
        self.assertEqual(voluntary[0]['source'], 'gamble_h06C')
        self.assertEqual(voluntary[0]['gold_delta'], -ep.MID_GOLD)
        self.assertEqual(voluntary[0]['wood_delta'], -ep.MID_WOOD)

    def test_recipe_specific_fuse_not_choose_best(self):
        env = EpisodeEnv()
        env.reset(1000, control_mode='policy')
        env.army = [ep.make_attacker('h003'), ep.make_attacker('h009'),
                    ep.make_attacker('h004'), ep.make_attacker('h005')]
        env.reserved = {}
        available = env.mask()['available_fuses']
        self.assertIn('A00D', available)
        self.assertEqual(env.mask()['fuse'], 'unavailable')
        _obs, _reward, _done, info = env.step('fuse')
        self.assertFalse(info['accepted'])
        rng0 = env.rng_state()
        _obs, _reward, _done, info = env.step('fuse:A00D')
        self.assertTrue(info['accepted'])
        self.assertEqual(info['effective_action'], 'fuse:A00D')
        army = env.observe()['army']
        self.assertIn('h00K', army)
        self.assertNotIn('h003', army)
        self.assertNotIn('h009', army)
        self.assertIn('h004', army)
        self.assertIn('h005', army)
        self.assertEqual(env.rng_state(), rng0)
        before = env.rng_state()
        snapshot = list(env.observe()['army'])
        _obs, _reward, _done, info = env.step('fuse:NOTARECIPE')
        self.assertFalse(info['accepted'])
        self.assertEqual(env.observe()['army'], snapshot)
        self.assertEqual(env.rng_state(), before)

    def test_sell_ship_and_buy_wood_real_transitions(self):
        env = EpisodeEnv()
        env.reset(1000, control_mode='policy')
        self.assertEqual(env.mask()['sell_ship'], 'unavailable')
        self.assertEqual(env.mask()['buy_wood'], 'unavailable')
        env.army.append(ep.make_attacker(ep.SHIP))
        wood0 = env.res['wood']
        sw0 = env.select_wisps
        obs, _reward, _done, info = env.step('sell_ship')
        self.assertTrue(info['accepted'])
        self.assertEqual(obs['wood'], wood0 + 1)
        self.assertEqual(env.select_wisps, sw0 + 1)
        self.assertNotIn(ep.SHIP, obs['army'])
        env.graduated = True
        env.wood_stock = 2
        env.res['gold'] = ep.WOOD_BUY_COST
        wood1 = env.res['wood']
        obs, _reward, _done, info = env.step('buy_wood')
        self.assertTrue(info['accepted'])
        self.assertEqual(obs['gold'], 0)
        self.assertEqual(obs['wood'], wood1 + 1)
        self.assertEqual(obs['wood_stock'], 1)

    def test_terminal_reward_emitted_once_and_truncation_is_external(self):
        env = EpisodeEnv()
        env.reset(1000, control_mode='policy')
        env.end_round = 2
        obs, reward, done, info = env.step('advance')
        self.assertTrue(info['accepted'])
        if env.lost:
            self.assertEqual(reward, REWARD_DEFEAT)
        else:
            self.assertTrue(done)
            self.assertEqual(obs['round'], 2)
            self.assertEqual(reward, REWARD_CLEAR)
        obs2, reward2, _done2, info2 = env.step('advance')
        self.assertFalse(info2['accepted'])
        self.assertEqual(reward2, 0)

        tracked = []
        env2 = EpisodeEnv()
        env2.reset(1000, control_mode='legacy')

        def wrapped(action, _self_step=EpisodeEnv.step):
            result = _self_step(env2, action)
            tracked.append(result[1])
            return result

        env2.step = wrapped
        result = play_current_heuristic(env2)
        expected_terminal = REWARD_CLEAR if result.win else REWARD_DEFEAT
        nonzero = [value for value in tracked if value != 0]
        self.assertEqual(nonzero, [expected_terminal])

        env3 = EpisodeEnv()
        env3.reset(1000, control_mode='policy')
        rewards = []
        for _ in range(8):
            _obs, value, done, info = env3.step('noop')
            rewards.append(value)
            self.assertTrue(info['accepted'])
            self.assertFalse(done)
        self.assertEqual(rewards, [0] * 8)
        self.assertFalse(env3.terminated)

    def test_ledger_separates_voluntary_and_mandatory(self):
        env = EpisodeEnv()
        env.reset(1000, control_mode='policy')
        env.res['gold'] = ep.SUPPLY_COST + 5
        _obs, _reward, _done, info = env.step('buy_supply')
        kinds = {entry['kind'] for entry in info['ledger']}
        self.assertEqual(kinds, {'voluntary'})
        self.assertEqual(info['ledger'][0]['source'], 'buy_supply')
        env.step('advance')
        mandatory = [entry for entry in env.ledger if entry['kind'] == 'mandatory']
        voluntary_after = [entry for entry in env.ledger if entry['kind'] == 'voluntary']
        self.assertEqual(len(voluntary_after), 1)
        self.assertTrue(all(entry['source'] in ('combat_rewards', 'income') for entry in mandatory) or not mandatory)

    def test_story_actions_remain_unknown_defaults(self):
        env = EpisodeEnv()
        obs = env.reset(1000, control_mode='policy')
        self.assertEqual(obs['story_track'], 'off')
        self.assertEqual(obs['armor_track'], 'on')
        self.assertEqual(obs['mask']['portal_story_entry'], 'UNKNOWN')
        self.assertEqual(obs['mask']['portal_story_return'], 'UNKNOWN')
        self.assertEqual(obs['mask']['story_attack'], 'forbidden')
        before = env.rng_state()
        _obs, _reward, _done, info = env.step('portal_story_entry')
        self.assertFalse(info['accepted'])
        self.assertEqual(env.rng_state(), before)


class RandomLegalSmokeTests(unittest.TestCase):
    def test_random_legal_smoke_train_1000_1004(self):
        from ordr.env_smoke import run_random_legal_smoke
        out = Path('scratch/replay_audit/policy_smoke_train1000_1004.json')
        report = run_random_legal_smoke(
            seeds=(1000, 1001, 1002, 1003, 1004),
            policy_seed=7,
            max_steps=200,
            path=out,
        )
        self.assertEqual(len(report['seeds']), 5)
        self.assertEqual(report['policy_seed'], 7)
        self.assertFalse(report.get('parity_claimed', False))
        self.assertTrue(report['notes'])
        for row in report['seeds']:
            self.assertIn(row['seed'], (1000, 1001, 1002, 1003, 1004))
            self.assertIn('heuristic', row)
            self.assertIn('random_legal', row)
            rl = row['random_legal']
            self.assertIn('action_counts', rl)
            self.assertIn('gold', rl)
            self.assertIn('wood', rl)
            self.assertIn('terminated', rl)
            self.assertIn('truncated', rl)
            self.assertIn('lost', rl)
            self.assertNotEqual(rl.get('policy_rng_seed', 7), 'env')
            if rl['truncated']:
                self.assertFalse(rl['truncated_marked_as_loss'])
            if rl['terminated'] and not rl['truncated']:
                self.assertTrue(rl['lost'] or rl['win'])
            self.assertLessEqual(rl['n_steps'], 200)
        self.assertTrue(out.is_file())
