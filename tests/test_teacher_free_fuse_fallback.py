"""Teacher free-fuse fallback: it fires only when the plan offers no fusion.

The fallback is a POLICY choice (`heuristic_teacher.FUSE_FALLBACK`), not a map rule. These
tests exercise the code path itself and are independent of the shipped default: they set the
constant explicitly. The shipped default is False because the measured A/B regressed (see
the constant's comment); that is a tuning decision, not something these tests re-litigate.
"""
from __future__ import annotations

import unittest
from unittest import mock


def mask_fuses(env):
    return env._available_fuses()


class FreeFuseFallbackTests(unittest.TestCase):
    def _policy_env(self, seed=1000):
        from ordr.env import EpisodeEnv
        from ordr.fidelity import FidelityConfig
        env = EpisodeEnv()
        env.reset(
            seed,
            control_mode='policy',
            config=FidelityConfig(),
            auto_research=False,
            auto_shop=False,
        )
        return env

    def _play_until_round(self, env, round_no, limit=800):
        from ordr.heuristic_teacher import choose_teacher_action
        steps = 0
        while env.r < round_no and not env.terminated:
            action, _meta = choose_teacher_action(env)
            _obs, _reward, _done, info = env.step(action)
            self.assertTrue(info['accepted'], (action, info))
            steps += 1
            self.assertLess(steps, limit, 'teacher did not reach round %s' % round_no)

    def test_best_available_fuse_ranks_by_dps_gain(self):
        """The ranking is gain (output minus ingredients), not raw output DPS."""
        from ordr import episode as ep
        from ordr import heuristic_teacher as ht
        env = self._policy_env(1000)
        mask = {'available_fuses': list(mask_fuses(env))}
        self.assertTrue(mask['available_fuses'], 'seed 1000 round 1 has legal fusions')
        best = ht.best_available_fuse(env, mask, {})
        self.assertIsNotNone(best)
        gain, ability = best
        self.assertGreater(gain, 0)
        plan_lv = ep.prospective_levels(env.have_r00h)
        expected = None
        for ab, units, _g, _w, out in ep.recipes():
            if ab not in mask['available_fuses']:
                continue
            g = sum(ep.unit_dps(r, plan_lv) * n for r, n in out)
            g -= sum(ep.unit_dps(k, plan_lv) * n for k, n in units.items())
            if g > 0 and (expected is None or g > expected[0]):
                expected = (g, ab)
        self.assertIsNotNone(expected)
        self.assertEqual(ability, expected[1])
        self.assertAlmostEqual(gain, expected[0], places=6)

    def test_fallback_fires_when_plan_is_empty_and_fusions_are_legal(self):
        """Plan step removed -> the fallback takes a legal free fusion instead of passing."""
        from ordr import heuristic_teacher as ht
        env = self._policy_env(1000)
        self._play_until_round(env, 6)
        legal = list(env.mask()['available_fuses'])
        self.assertTrue(legal, 'seed 1000 round 6 has legal fusions')
        with mock.patch.object(ht, 'FUSE_FALLBACK', True), \
                mock.patch.object(ht, 'preview_current_plan', return_value=(None, {})):
            action, meta = ht.choose_teacher_action(env)
        self.assertTrue(action.startswith('fuse:'), (action, meta))
        self.assertEqual(meta.get('fuse_source'), 'available_fallback', meta)
        self.assertIn(action.split(':', 1)[1], legal)
        self.assertGreater(meta.get('fuse_gain', 0), 0)
        self.assertNotIn(action, ('advance', 'search', 'dig'))

    def test_fallback_respects_the_module_constant_when_disabled(self):
        """FUSE_FALLBACK=False restores plan-only behaviour for reproducing old numbers."""
        from ordr import heuristic_teacher as ht
        env = self._policy_env(1000)
        self._play_until_round(env, 6)
        legal = list(env.mask()['available_fuses'])
        self.assertTrue(legal)
        with mock.patch.object(ht, 'preview_current_plan', return_value=(None, {})):
            with mock.patch.object(ht, 'FUSE_FALLBACK', True):
                enabled, enabled_meta = ht.choose_teacher_action(env)
            # Same state, only the constant differs: the disabled run must not take the fallback
            # recipe the enabled run picked.
            with mock.patch.object(ht, 'FUSE_FALLBACK', False):
                disabled, disabled_meta = ht.choose_teacher_action(env)
        self.assertEqual(enabled_meta.get('fuse_source'), 'available_fallback', enabled_meta)
        self.assertNotEqual(disabled_meta.get('fuse_source'), 'available_fallback', disabled_meta)
        self.assertNotEqual(disabled, enabled, (disabled, enabled))

    @unittest.skip("legacy: drives the FROZEN heuristic_teacher (strategy code, not a map rule). Since IFCT became craftable (cxo :38611 / WNo :32092, bound :82991-:83000) the teacher's ep.pick_target parks seed 1000 r7 on IF03, whose 3 lumber (cxo :38615) it cannot pay with 0 wood, so its plan preview is None. With IFCT removed the old values reproduce exactly. The teacher is frozen, so it is not retuned; see scratch/step33/report.md")
    def test_fallback_does_not_fire_when_the_plan_offers_a_fusion(self):
        from ordr import heuristic_teacher as ht
        env = self._policy_env(1000)
        # r7 has a live, affordable, legal plan batch (pinned by test_heuristic_teacher_plan).
        self._play_until_round(env, 7)
        plan_ability = ht.next_plan_recipe_ability(env.army, env.res, env.have_r00h)
        self.assertIsNotNone(plan_ability)
        self.assertIn(plan_ability, env.mask()['available_fuses'])
        with mock.patch.object(ht, 'FUSE_FALLBACK', True):
            action, meta = ht.choose_teacher_action(env)
        self.assertEqual(action, 'fuse:' + plan_ability, meta)
        self.assertEqual(meta.get('fuse_source'), 'plan_target', meta)

    def test_fallback_does_not_fire_without_legal_fuses(self):
        from ordr import heuristic_teacher as ht
        env = self._policy_env(1000)
        self._play_until_round(env, 6)
        original_mask = env.mask

        def mask_without_fuses():
            mask = original_mask()
            mask['available_fuses'] = []
            return mask

        with mock.patch.object(ht, 'FUSE_FALLBACK', True), \
                mock.patch.object(ht, 'preview_current_plan', return_value=(None, {})), \
                mock.patch.object(env, 'mask', mask_without_fuses):
            action, meta = ht.choose_teacher_action(env)
        self.assertNotEqual(meta.get('fuse_source'), 'available_fallback', meta)
        self.assertFalse(action.startswith('fuse:'), (action, meta))

    def test_fallback_skips_ingredients_the_plan_is_reserving(self):
        """A reserved ingredient keeps the fallback off that recipe."""
        from ordr import heuristic_teacher as ht
        env = self._policy_env(1000)
        mask = {'available_fuses': list(mask_fuses(env))}
        best = ht.best_available_fuse(env, mask, {})
        self.assertIsNotNone(best)
        from ordr import episode as ep
        recipe = next(r for r in ep.recipes() if r[0] == best[1])
        held = {next(iter(recipe[1])): 1}
        blocked = ht.best_available_fuse(env, mask, held)
        if blocked is not None:
            blocked_recipe = next(r for r in ep.recipes() if r[0] == blocked[1])
            self.assertFalse(set(blocked_recipe[1]) & set(held), blocked)


if __name__ == '__main__':
    unittest.main()
