"""BLOCKER 2's wording must describe the source, not a conflation of two functions.

The original entry said "Q005 wildcard duplicates a special unit per charge at the player start location
(:26724 LcF/mcF)". Reading the script shows that sentence merges two separate handlers:

  Q005 (`sXo` :69781) pays a CHARGE by calling `FXo` (:69773), which raises the A09C ability level on `wW[p]`
  by one (or adds the ability at level 1). Its own reward text at :69789 says "1개 획득" - one obtained.

  `RcF` (:26723) is the wildcard's USE handler. It is the one that calls `CreateUnit` at
  `GetStartLocationX/Y` (:26724) and consumes a charge (`GcF-1`).

Both are modelled, so the entry must stop implying Q005 duplicates units. What genuinely remains is the
Player(7) target SOURCE: `RcF`'s ownership guard is `!= Player(7) and != ccF`, so Player(7) targets are legal,
but that board only exists inside the dx(이세계) mode (`ISF` :15993), so the path cannot arise on easy/normal.
"""
import unittest
from pathlib import Path

from ordr import eval_preflight as EP

SCRIPT = Path(__file__).resolve().parent.parent / 'waves' / 'ordr-2331-rules' / 'unpack' / 'war3map-recovered.j'


def _blocker():
    return [b for b in EP.FIDELITY_BLOCKERS if b.startswith('quest:')][0]


class BlockerTwoWording(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.lines = SCRIPT.read_text(encoding='utf-8', errors='replace').splitlines()

    def _region(self, lo, hi):
        return '\n'.join(self.lines[lo - 1:hi])

    def test_q005_pays_a_charge_not_a_unit(self):
        fxo = self._region(69773, 69780)
        self.assertIn('SetUnitAbilityLevel(wW[oXo],$41303943', fxo)
        self.assertNotIn('CreateUnit', fxo,
                         'FXo must not create a unit; the duplicate belongs to RcF')
        caller = self._region(69781, 69796)
        self.assertIn('call FXo(QXo)', caller)
        self.assertIn('1\uac1c \ud68d\ub4dd', caller, 'Q005 reward text says one wildcard is obtained')

    def test_rcf_is_the_one_that_clones_at_the_start_location(self):
        rcf = self._region(26723, 26755)
        self.assertIn('GetStartLocationX', rcf)
        self.assertIn('CreateUnit(Player(PcF),GetUnitTypeId(icF),LcF,mcF,bj_UNIT_FACING)', rcf)
        self.assertIn('"holdposition"', rcf)

    def test_player_seven_targets_are_legal_per_the_ownership_guard(self):
        rcf = self._region(26723, 26755)
        self.assertIn('GetOwningPlayer(icF)!=Player(7)', rcf)
        self.assertIn('GetOwningPlayer(icF)!=ccF', rcf)
        self.assertIn('and', rcf.split('GetOwningPlayer(icF)!=Player(7)', 1)[1].split('\n', 1)[0],
                      'the two ownership tests must be joined by AND, which is what makes Player(7) legal')

    def test_the_special_rawcodes_match_the_model_constant(self):
        from ordr import episode as ep
        self.assertEqual(bytes.fromhex('68303143').decode('latin1'), ep.WILDCARD_SPECIAL_UNITS[0])
        self.assertEqual(bytes.fromhex('68303135').decode('latin1'), ep.WILDCARD_SPECIAL_UNITS[1])

    def test_the_blocker_no_longer_claims_duplication(self):
        b = _blocker()
        self.assertNotIn('duplicates a special unit per charge', b,
                         'the Q005/RcF conflation must not come back')
        self.assertIn('69773', b, 'the charge payment site must be cited')
        self.assertIn('26723', b, 'the use handler must be cited')
        self.assertIn('Player(7)', b)
        self.assertIn('15993', b, 'the dx-only board source must be cited')

    def test_the_engine_stream_blocker_is_untouched(self):
        # Step34: kept verbatim as the 'was' text of the resolved entry.
        rng = [r['was'] for r in EP.RESOLVED_BLOCKERS if r['id'] == 'rng'][0]
        self.assertIn('unobservable', rng)
        self.assertIn('0 SetRandomSeed', rng)
        self.assertIn('weight 1.0', rng)


if __name__ == '__main__':
    unittest.main()
