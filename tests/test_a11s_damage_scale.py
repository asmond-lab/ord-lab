"""A11S line-damage level: the map's `(.79+.01*A11S)` multiplier must reach episode combat.

Map chain (waves/ordr-2331-rules/unpack/war3map-recovered.j):
  :57269  set lp[Aoo]=21            per-player A11S level starts at 21 -> scale 1.0
  :52244  set X0o=lp[m0o]           every line unit is stamped with that level at spawn
  :52245  call SetUnitAbilityLevel(r0o,$41313153,X0o)
  :6871, :8756, :13051, :13065      scripted hits multiply by (.79+.01*I2R(level))
  growth :14691, :15221, :22012, :28808, :28810, :51648, :51659, :62573 (NOT wired in the sim yet)

ordr.combat.damage_scale had no call site in ordr/episode.py before this change, so the multiplier was
absent from episode damage. The test below is load-bearing: it fails if the multiplier is not applied.
"""
from __future__ import annotations

import unittest

from ordr import episode as ep
from ordr.combat import STARTING_A11S_LEVEL, damage_scale
from ordr.env import EpisodeEnv
from ordr.fidelity import FidelityConfig
from ordr.objects import UNPACK
from ordr.rules import Difficulty

SCRIPT = UNPACK / 'war3map-recovered.j'
TANK_HP = 1e6  # absorbs a whole round (damage is ~1e3) while keeping every HP write exact in float64


class _Row(list):
    """A line row that books every damage write, so totals are exact instead of a 1e12-scale subtraction."""

    def __init__(self, data, meter):
        super().__init__(data)
        self.meter = meter

    def __setitem__(self, index, value):
        if index == 0 and self[0] > value:
            self.meter[0] += self[0] - value
        super().__setitem__(index, value)


def _script_lines():
    return SCRIPT.read_bytes().decode('utf-8', 'replace').splitlines()


def _line_numbers(needle):
    return [i + 1 for i, text in enumerate(_script_lines()) if text.strip() == needle]


def _round_damage(level):
    """Total damage one round deals to a single indestructible line unit; levels are the only difference."""
    env = EpisodeEnv()
    env.reset(1000, Difficulty.EASY, config=FidelityConfig(), control_mode='policy')
    meter = [0.0]
    env.line = [_Row([TANK_HP, 0.0, 300, 0.0], meter)]
    env.a11s_level = level
    rc = ep.RoundCombat(env)
    rc.spawns.clear()  # keep the line at the one tank: no kill events, so both runs draw the same RNG
    rc.advance_to(float('inf'))
    rc.finish()
    return meter[0]


class DamageScaleFormula(unittest.TestCase):
    def test_the_multiplier_values(self):
        self.assertEqual(damage_scale(21), 1.0)
        self.assertAlmostEqual(damage_scale(41), 1.2, places=12)
        self.assertAlmostEqual(damage_scale(51), 1.3, places=12)

    def test_the_starting_level_is_twenty_one(self):
        self.assertEqual(STARTING_A11S_LEVEL, 21)


class MapChainIsPresent(unittest.TestCase):
    def test_the_level_is_initialised_per_player(self):
        self.assertEqual(_line_numbers('set lp[Aoo]=21'), [57269])

    def test_spawn_stamps_the_level_on_line_units(self):
        self.assertEqual(_line_numbers('set X0o=lp[m0o]'), [52244, 52271])

    def test_the_growth_sites_exist(self):
        growth = {14691: 'set lp[DVt]=lp[DVt]+20', 15221: 'set lp[mvo]=lp[mvo]+5',
                  22012: 'set lp[Qmo]=lp[Qmo]+10', 28808: 'set lp[ueo]=lp[ueo]+7',
                  28810: 'set lp[ueo]=lp[ueo]+3', 51648: 'set lp[aNo]=lp[aNo]+10',
                  51659: 'set lp[aNo]=lp[aNo]+10', 62573: 'set lp[H5o]=lp[H5o]+10'}
        lines = _script_lines()
        found = {n: (lines[n - 1].strip() if n <= len(lines) else '') for n in growth}
        self.assertEqual(found, growth)
        self.assertGreaterEqual(len(growth), 3)

    def test_the_multiplier_sites_are_in_the_script(self):
        text = SCRIPT.read_bytes().decode('utf-8', 'replace')
        self.assertIn('900000.*(.79+.01*I2R(GetUnitAbilityLevel(', text)
        self.assertIn('300000.*(.79+.01*I2R(GetUnitAbilityLevel(', text)


class EnvExposesTheLevel(unittest.TestCase):
    def test_default_level_is_the_starting_level(self):
        env = EpisodeEnv()
        env.reset(1000, Difficulty.EASY, config=FidelityConfig(), control_mode='policy')
        self.assertEqual(env.a11s_level, 21)


class MultiplierIsApplied(unittest.TestCase):
    def test_level_31_damage_is_exactly_1_1x_level_21(self):
        base = _round_damage(21)
        boosted = _round_damage(31)
        self.assertGreater(base, 0.0)
        self.assertGreater(boosted, base)  # fails outright if the multiplier is not wired in
        self.assertAlmostEqual(boosted / base, 1.1, places=9)


if __name__ == '__main__':
    unittest.main()
