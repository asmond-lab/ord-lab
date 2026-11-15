"""The six difficulty labels are the map's own, not a guess.

A5t assigns the difficulty display string once per Lp branch (`set mp="|c........<name>|r"`), and the
in-game picker is six neutral units u000-u005 named `난이도 - <name>` in war3map.wts. This module parses
both and round-trips them against ordr.rules.KOREAN_NAME, so a five-vs-six drift in the enum mapping,
the script, or the picker string table fails here instead of passing silently.

The two `exactly six` tests are shape/drift guards on the script only; they say nothing about the
spellings. Every name is pinned by `test_labels_round_trip_against_the_enum_mapping` (per Lp position),
`test_labels_are_the_map_spellings_in_lp_order` (script spelling) and the two picker tests (order and
names). No test here compares a constant to itself.
"""
from __future__ import annotations

import re
import unittest

from ordr.objects import UNPACK

SCRIPT = (UNPACK / "war3map-recovered.j").read_bytes().decode("utf-8", "replace")
WTS = (UNPACK / "war3map.wts").read_bytes().decode("utf-8", "replace")

_LP_BRANCH = re.compile(r"^(?:else)?if Lp==(\d) then$")
_MP_SET = re.compile(r'^set mp="(.+)"$')
_COLOUR = re.compile(r"\|c[0-9a-fA-F]{8}")
_RESET = re.compile(r"\|r")
_STRING_BLOCK = re.compile(
    r"STRING (\d+)\r?\n"
    r"// 유닛: (u00[0-5]) \(난이도 - ([^)\r\n]+)\), Name[^\r\n]*\r?\n"
    r"\{\r?\n([^\r\n]*)\r?\n\}"
)


def _a5t_body() -> str:
    start = SCRIPT.index("function A5t takes nothing returns nothing")
    end = re.compile(r"\n\s*endfunction").search(SCRIPT, start)
    return SCRIPT[start:end.start()]


def _mp_by_lp() -> dict[int, str]:
    """Lp -> plain Korean label, parsed from the `set mp=` inside that Lp branch."""
    out: dict[int, str] = {}
    lp: int | None = None
    for line in _a5t_body().splitlines():
        text = line.strip()
        branch = _LP_BRANCH.match(text)
        if branch:
            lp = int(branch.group(1))
            continue
        assign = _MP_SET.match(text)
        if assign:
            if lp is None:
                raise AssertionError(f"set mp outside an Lp branch: {text}")
            if lp in out:
                raise AssertionError(f"two set mp assignments for Lp=={lp}")
            out[lp] = _RESET.sub("", _COLOUR.sub("", assign.group(1)))
    return out


def _picker_units() -> dict[str, tuple[str, str]]:
    """u00N -> (name from the comment, Name field value)."""
    return {raw: (comment, value) for _sid, raw, comment, value in _STRING_BLOCK.findall(WTS)}


def _picker_names_in_unit_order() -> list[str]:
    units = _picker_units()
    return [units[f"u00{i}"][0] for i in range(6)]


class LabelsRoundTripAgainstTheEnum(unittest.TestCase):
    # Drift guard only: the number of `set mp=` assignments. It earns its place because a gained or
    # lost Lp branch is a real map change, but it cannot detect a wrong name.
    def test_the_script_has_exactly_six_mp_assignments(self):
        self.assertEqual(len(re.findall(r'^set mp="', SCRIPT, re.MULTILINE)), 6)

    # Drift guard only: the six picker clicks assign Lp=1..6. Same contract as the test above.
    def test_the_script_has_exactly_six_lp_assignments(self):
        self.assertEqual(len(re.findall(r"^set Lp=[1-6]$", SCRIPT, re.MULTILINE)), 6)

    def test_each_lp_branch_sets_one_label(self):
        parsed = _mp_by_lp()
        # A missing, duplicated or renumbered branch fails here rather than silently shrinking the map.
        # _mp_by_lp itself rejects a second `set mp` for one Lp and a `set mp` outside any branch.
        self.assertEqual(sorted(parsed), [1, 2, 3, 4, 5, 6])

    def test_labels_round_trip_against_the_enum_mapping(self):
        from ordr.rules import KOREAN_NAME, Difficulty

        parsed = _mp_by_lp()
        self.assertEqual([parsed[i] for i in range(1, 7)],
                         [KOREAN_NAME[Difficulty(i)] for i in range(1, 7)])

    def test_labels_are_the_map_spellings_in_lp_order(self):
        # Compares the parsed script values to the map's literal spellings (not to a constant that
        # equals itself): an edit to any `set mp=` string fails this even if KOREAN_NAME were changed
        # to match it, because both sides are pinned independently.
        parsed = _mp_by_lp()
        self.assertEqual([parsed[i] for i in range(1, 7)],
                         ["쉬움", "보통", "어려움", "지옥", "신", "악몽"])

    def test_the_enum_mapping_covers_exactly_the_six_members(self):
        from ordr.rules import KOREAN_NAME, Difficulty

        self.assertEqual(len(Difficulty), 6)
        # Values are the Lp numbers the script and picker use by position; renumbering the enum would
        # silently misalign every Lp lookup.
        self.assertEqual([member.value for member in Difficulty], [1, 2, 3, 4, 5, 6])
        self.assertEqual(set(KOREAN_NAME), set(Difficulty))
        # IntEnum hashes like its int, so an int key would satisfy the set comparison above; require
        # the mapping to be keyed by the enum itself.
        self.assertTrue(all(isinstance(key, Difficulty) for key in KOREAN_NAME))
        self.assertEqual(len(set(KOREAN_NAME.values())), 6)


class ThePickerHasSixButtons(unittest.TestCase):
    def test_every_unit_u000_to_u005_is_a_difficulty_labelled_button(self):
        self.assertEqual(sorted(_picker_units()), [f"u00{i}" for i in range(6)])

    def test_the_buttons_carry_the_same_six_names(self):
        from ordr.rules import KOREAN_NAME

        names = {comment for comment, _value in _picker_units().values()}
        self.assertEqual(names, set(KOREAN_NAME.values()))

    def test_the_buttons_follow_the_lp_order(self):
        # Links the two independent sources directly: picker unit u00N must carry the same name as the
        # A5t branch for Lp==N+1, so a swapped pair of buttons fails here even though the set of names
        # is unchanged.
        parsed = _mp_by_lp()
        self.assertEqual(_picker_names_in_unit_order(),
                         [parsed[i] for i in range(1, 7)])

    def test_each_button_name_field_is_the_enum_label_for_its_lp(self):
        # The Name field is the text the picker displays; check it against KOREAN_NAME by Lp position,
        # not against its own comment. A wrong displayed label fails even if the comment is right.
        from ordr.rules import KOREAN_NAME, Difficulty

        units = _picker_units()
        self.assertEqual(
            [units[f"u00{i}"][1] for i in range(6)],
            [f"난이도 - {KOREAN_NAME[Difficulty(i + 1)]}" for i in range(6)],
        )


if __name__ == "__main__":
    unittest.main()
