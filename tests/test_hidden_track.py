"""hidden_track: the whole-army-absent-for-a-round hidden-quest model has no map citation.

Default 'off' excludes hidden quests entirely (no reward, no state/RNG change, action masked).
'legacy-full-army-absence' preserves the historical model unchanged, only by explicit choice.
"""
import copy
import unittest

from ordr import episode as ep
from ordr.env import EpisodeEnv
from ordr.fidelity import FidelityConfig, HIDDEN_TRACKS


def _flyer():
    for raw, f in ep._fields().items():
        if '\x00' not in raw and str(f.get('umvt', '')).strip() == 'fly':
            return raw
    raise AssertionError('no flyer')


def _snapshot(env):
    return (env.r, dict(env.res), [a.raw for a in env.army], dict(env.hidden_hp),
            set(env.hidden_done), env.rng.getstate(), getattr(env, 'select_wisps', None))


class HiddenTrackConfig(unittest.TestCase):
    def test_tracks_and_default(self):
        self.assertEqual(HIDDEN_TRACKS, ('off', 'legacy-full-army-absence', 'cited-air'))
        self.assertEqual(FidelityConfig().hidden_track, 'off')
        with self.assertRaises(ValueError):
            FidelityConfig(hidden_track='free')

    def test_provenance_records_track(self):
        p = FidelityConfig().provenance()
        self.assertEqual(p['hidden_track'], 'off')
        self.assertIn('hidden_status', p)


class HiddenOff(unittest.TestCase):
    def setUp(self):
        self.env = EpisodeEnv()
        self.env.reset(1000)
        self.env.army.append(ep.make_attacker(_flyer()))

    def test_all_hidden_masked(self):
        m = self.env.mask()
        for hid in ep.HIDDEN_TARGETS:
            self.assertEqual(m[f'hidden:{hid}'], 'unavailable', hid)

    def test_step_rejected_atomically(self):
        self.env.hidden_hp['creep1'] = 1.0
        before = _snapshot(self.env)
        obs, reward, term, info = self.env.step('hidden:creep1')
        self.assertFalse(info['accepted'])
        self.assertEqual(reward, 0)
        self.assertEqual(info['ledger'], [])
        self.assertEqual(_snapshot(self.env), before)

    def test_direct_call_is_noop(self):
        self.env.hidden_hp['creep1'] = 1.0
        before = _snapshot(self.env)
        self.env._hidden('creep1')
        self.assertEqual(_snapshot(self.env), before)


class HiddenLegacy(unittest.TestCase):
    def test_legacy_preserves_historical_model(self):
        env = EpisodeEnv()
        env.reset(1000, config=FidelityConfig(hidden_track='legacy-full-army-absence'))
        env.army.append(ep.make_attacker(_flyer()))
        self.assertEqual(env.mask()['hidden:creep1'], 'allowed')
        env.hidden_hp['creep1'] = 1.0
        r0 = env.r
        out = env.step('hidden:creep1')
        self.assertTrue(out[3]['accepted'])
        self.assertIn('creep1', env.hidden_done)
        self.assertEqual(env.r, r0 + 1)


if __name__ == '__main__':
    unittest.main()
