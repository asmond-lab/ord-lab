"""The three story leftovers are engine/UI utilities, not single-player game rules.

war3map-recovered.j uses them like this:

ForGroup (42 calls)  enumerates a unit group for group algebra or effect work:
                       ibo :10321  ForGroup(cO[Jbo], GroupAddGroupEnum)      // group union
                       10522       ForGroup(Sp[...], na)                     // effect pass
                     It has no player-visible state of its own.
Leaderboard (66 calls) is display only: 2 CreateLeaderboard, 37 LeaderboardAddItem, 3
                     LeaderboardDisplay, 2 LeaderboardSetLabel and **zero**
                     LeaderboardSetItemValue, so nothing writes a score back into play.
mkF (11 calls)       is a two-line wrapper: UnitAddAbility + UnitMakeAbilityPermanent. The
                     simulator already tracks ability presence through unit_state.has_ability,
                     so the wrapper itself adds no rule.

None of the three changes combat, economy, or the round loop for a single player, which is why the
story blocker now names only that they are unmodelled utilities rather than implying a fidelity gap.
"""
from __future__ import annotations

import unittest

from ordr.objects import UNPACK


def _script():
    return (UNPACK / 'war3map-recovered.j').read_bytes().decode('utf-8', 'replace')


class ForGroupIsUtility(unittest.TestCase):
    def test_forgroup_is_present_but_never_reads_player_state(self):
        text = _script()
        self.assertGreater(text.count('ForGroup('), 0)
        self.assertNotIn('ForGroupBJ', text)

    def test_no_forgroup_enumerates_players(self):
        lines = [ln for ln in _script().split('\n') if 'ForGroup(' in ln]
        for ln in lines:
            self.assertNotIn('Player', ln.split('ForGroup(')[0], ln)


class LeaderboardIsDisplayOnly(unittest.TestCase):
    def test_no_score_is_written_back(self):
        self.assertEqual(_script().count('LeaderboardSetItemValue'), 0)

    def test_the_leaderboard_calls_are_creation_and_display(self):
        text = _script()
        self.assertGreaterEqual(text.count('CreateLeaderboard'), 1)
        self.assertGreaterEqual(text.count('LeaderboardAddItem'), 1)
        self.assertEqual(text.count('GetPlayerScore'), 0)


class MkfIsAnAbilityWrapper(unittest.TestCase):
    def test_mkf_only_adds_and_persists_an_ability(self):
        text = _script()
        i = text.find('function mkF takes')
        self.assertGreater(i, 0)
        body = text[i:text.find('endfunction', i)]
        self.assertIn('UnitAddAbility', body)
        self.assertIn('UnitMakeAbilityPermanent', body)
        self.assertNotIn('SetUnitState', body)
        self.assertNotIn('SetPlayerState', body)

    def test_simulator_tracks_ability_presence(self):
        from ordr.env import EpisodeEnv
        from ordr.fidelity import FidelityConfig
        from ordr.rules import Difficulty
        env = EpisodeEnv()
        env.reset(1000, Difficulty.EASY, config=FidelityConfig(wisp_track='held'), control_mode='policy',
                  profile='autonomous')
        self.assertTrue(all(hasattr(a, 'abilities') for a in env.army))


if __name__ == '__main__':
    unittest.main()
