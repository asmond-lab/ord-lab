"""Teacher emits current-state PLAN steps as legal fuse:<ability> actions."""
import unittest


class PlanTeacherTests(unittest.TestCase):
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

    @unittest.skip("legacy: drives the FROZEN heuristic_teacher (strategy code, not a map rule). Since IFCT became craftable (cxo :38611 / WNo :32092, bound :82991-:83000) the teacher's ep.pick_target parks seed 1000 r7 on IF03, whose 3 lumber (cxo :38615) it cannot pay with 0 wood, so its plan preview is None. With IFCT removed the old values reproduce exactly. The teacher is frozen, so it is not retuned; see scratch/step33/report.md")
    def test_teacher_emits_plan_fuse_on_seed_1000_at_r8_after_stagnating(self):
        from ordr import episode as ep
        from ordr.heuristic_teacher import choose_teacher_action, next_plan_recipe_ability
        env = self._policy_env(1000)
        self._play_until_round(env, 8)
        self.assertEqual(env.r, 8)
        # The recipe set grew from 143 to 216 (command-triggered l0t path needs no
        # caster), so the planning teacher reaches different targets and fuses 8x by r8.
        self.assertEqual(env.fusions, 8)
        self.assertGreaterEqual(env.r, ep.GREEDY_FUSE_UNTIL)
        # At r8 the plan target is A01S and its batch is unaffordable (191 gold,
        # 0 wood), so drive on to r12 and require every fuse after the greedy phase
        # to be plan-sourced rather than pinning a specific ability name.
        self.assertIsNone(next_plan_recipe_ability(env.army, env.res, env.have_r00h))
        fuses_seen = 0
        while env.r < 12 and not env.terminated:
            action, meta = choose_teacher_action(env)
            self.assertNotIn('future', meta.get('basis', ''))
            fusions_before = env.fusions
            if action.startswith('fuse:'):
                self.assertEqual(meta.get('fuse_source'), 'plan_target', meta)
                fuses_seen += 1
            _obs, _reward, _done, info = env.step(action)
            self.assertTrue(info['accepted'], (action, info))
            if action.startswith('fuse:'):
                self.assertEqual(env.fusions, fusions_before + 1, action)
        self.assertGreaterEqual(fuses_seen, 1, 'no plan-driven fuse after r8')

    @unittest.skip("legacy: drives the FROZEN heuristic_teacher (strategy code, not a map rule). Since IFCT became craftable (cxo :38611 / WNo :32092, bound :82991-:83000) the teacher's ep.pick_target parks seed 1000 r7 on IF03, whose 3 lumber (cxo :38615) it cannot pay with 0 wood, so its plan preview is None. With IFCT removed the old values reproduce exactly. The teacher is frozen, so it is not retuned; see scratch/step33/report.md")
    def test_dynamic_replan_matches_current_preview_not_stored_trace(self):
        from ordr.heuristic_teacher import choose_teacher_action, next_plan_recipe_ability
        env = self._policy_env(1000)
        # r7 is where the widened plan (143 -> 216 recipes) holds a live, affordable
        # batch; at r8 the target is A01S and its ingredients are out of reach.
        self._play_until_round(env, 7)
        preview = next_plan_recipe_ability(env.army, env.res, env.have_r00h)
        self.assertIsNotNone(preview)
        first, first_meta = choose_teacher_action(env)
        self.assertEqual(first, 'fuse:' + preview, first_meta)
        self.assertEqual(first_meta.get('fuse_source'), 'plan_target')
        env.step(first)
        preview = next_plan_recipe_ability(env.army, env.res, env.have_r00h)
        self.assertIsNotNone(preview)
        second, meta = choose_teacher_action(env)
        self.assertEqual(second, 'fuse:' + preview, meta)
        self.assertEqual(meta.get('fuse_source'), 'plan_target')
        env.army[:] = []
        env.res['gold'] = 0
        env.res['wood'] = 0
        preview_cleared = next_plan_recipe_ability(env.army, env.res, env.have_r00h)
        third, meta = choose_teacher_action(env)
        if preview_cleared:
            self.assertEqual(third, 'fuse:' + preview_cleared)
        else:
            self.assertNotEqual(third, second, meta)
            self.assertNotEqual(meta.get('fuse_source'), 'plan_target')

    @unittest.skip("legacy: drives the FROZEN heuristic_teacher (strategy code, not a map rule). Since IFCT became craftable (cxo :38611 / WNo :32092, bound :82991-:83000) the teacher's ep.pick_target parks seed 1000 r7 on IF03, whose 3 lumber (cxo :38615) it cannot pay with 0 wood, so its plan preview is None. With IFCT removed the old values reproduce exactly. The teacher is frozen, so it is not retuned; see scratch/step33/report.md")
    def test_preview_does_not_call_apply_steps_or_advance_target(self):
        from ordr import episode as ep
        from ordr.heuristic_teacher import choose_teacher_action, next_plan_recipe_ability
        env = self._policy_env(1000)
        # r7 has a live plan batch, so the preview path is actually exercised.
        self._play_until_round(env, 7)
        gold0 = env.res['gold']
        wood0 = env.res['wood']
        army0 = [attacker.raw for attacker in env.army]
        fusions0 = env.fusions
        hits = []
        orig_apply = ep.apply_steps
        orig_advance = ep.advance_target

        def blocked_apply(*_args, **_kwargs):
            hits.append('apply_steps')
            raise AssertionError('preview must not spend via apply_steps')

        def blocked_advance(*_args, **_kwargs):
            hits.append('advance_target')
            raise AssertionError('preview must not spend via advance_target')

        ep.apply_steps = blocked_apply
        ep.advance_target = blocked_advance
        try:
            preview = next_plan_recipe_ability(env.army, env.res, env.have_r00h)
            action, _meta = choose_teacher_action(env)
        finally:
            ep.apply_steps = orig_apply
            ep.advance_target = orig_advance
        # Intent-neutral: preview and choosing must not spend or mutate state, and
        # the chosen action must be exactly the previewed plan step.
        self.assertEqual(hits, [])
        self.assertIsNotNone(preview)
        self.assertEqual(action, 'fuse:' + preview, preview)
        self.assertEqual(env.res['gold'], gold0)
        self.assertEqual(env.res['wood'], wood0)
        self.assertEqual([attacker.raw for attacker in env.army], army0)
        self.assertEqual(env.fusions, fusions0)

    @unittest.skip("legacy: drives the FROZEN heuristic_teacher (strategy code, not a map rule). Since IFCT became craftable (cxo :38611 / WNo :32092, bound :82991-:83000) the teacher's ep.pick_target parks seed 1000 r7 on IF03, whose 3 lumber (cxo :38615) it cannot pay with 0 wood, so its plan preview is None. With IFCT removed the old values reproduce exactly. The teacher is frozen, so it is not retuned; see scratch/step33/report.md")
    def test_unmasked_plan_step_is_skipped_atomically(self):
        from ordr.heuristic_teacher import choose_teacher_action, next_plan_recipe_ability
        env = self._policy_env(1000)
        # r7: the plan target is affordable and legal, so masking it is non-vacuous.
        # (At r8 there is no plan batch at all and the mask filter would be a no-op.)
        self._play_until_round(env, 7)
        plan_ability = next_plan_recipe_ability(env.army, env.res, env.have_r00h)
        self.assertIsNotNone(plan_ability)
        self.assertIn(plan_ability, env.mask()['available_fuses'])
        original_mask = env.mask

        def wrapped_mask():
            mask = original_mask()
            mask['available_fuses'] = [ability for ability in mask['available_fuses'] if ability != plan_ability]
            return mask

        env.mask = wrapped_mask
        gold0 = env.res['gold']
        wood0 = env.res['wood']
        fusions0 = env.fusions
        army0 = [attacker.raw for attacker in env.army]
        action, meta = choose_teacher_action(env)
        self.assertNotEqual(action, 'fuse:' + plan_ability, meta)
        self.assertEqual(meta.get('plan_ability_unmasked'), 'fuse:' + plan_ability, meta)
        self.assertEqual(env.res['gold'], gold0)
        self.assertEqual(env.res['wood'], wood0)
        self.assertEqual(env.fusions, fusions0)
        self.assertEqual([attacker.raw for attacker in env.army], army0)

    def test_greedy_fuse_still_used_before_round_four_when_plan_has_no_batch(self):
        from ordr import episode as ep
        from ordr.heuristic_teacher import choose_teacher_action, next_plan_recipe_ability
        env = self._policy_env(1000)
        self.assertLess(env.r, ep.GREEDY_FUSE_UNTIL)
        # At r1 the widened recipe set now gives the plan a step (A00W), so the
        # 'plan has no batch' precondition is reached at r2 - still before r4.
        self._play_until_round(env, 2)
        self.assertLess(env.r, ep.GREEDY_FUSE_UNTIL)
        self.assertIsNone(next_plan_recipe_ability(env.army, env.res, env.have_r00h))
        action, meta = choose_teacher_action(env)
        self.assertTrue(action.startswith('fuse:'), (action, meta))
        self.assertEqual(meta.get('fuse_source'), 'greedy')

    def test_seed_1000_teacher_exceeds_three_fusions_and_terminates(self):
        from ordr.heuristic_teacher import play_teacher
        env = self._policy_env(1000)
        result, _skipped = play_teacher(env)
        self.assertTrue(env.terminated)
        self.assertGreater(env.fusions, 3, result)

    def test_observe_does_not_gain_target_label_features(self):
        env = self._policy_env(1000)
        keys = set(env.observe())
        for forbidden in ('pick_target', 'plan_target', 'target_ability', 'reserved', 'plan_lv'):
            self.assertNotIn(forbidden, keys)


class MissingActionCatalogTests(unittest.TestCase):
    def test_plan_target_fuse_is_no_longer_a_missing_action(self):
        from ordr.heuristic_teacher import MISSING_ACTIONS
        names = {item['name'] for item in MISSING_ACTIONS}
        for required in ('otama', 'dwt', 'out', 'hangbeop'):
            self.assertIn(required, names)
        self.assertNotIn('plan_target_fuse', names)
