"""LINE_TECHS round-trips against the difficulty-tech calls in A5t, parsed from the map script.

The expectations are decoded from `war3map-recovered.j`, not copied from ordr/episode.py: changing either
the table or the script makes these tests fail. A5t's Lp chain (:5003-:5182) grants Player(5) and
Player(6) one tech set per difficulty; LINE_TECHS merges both players because the simulator has a single
line owner, so the merged parse is what gets compared.
"""
from __future__ import annotations

import re
import unittest

from ordr.objects import UNPACK

SCRIPT = (UNPACK / "war3map-recovered.j").read_bytes().decode("utf-8", "replace")

_LP_BRANCH = re.compile(r"^(?:else)?if Lp==(\d) then$")
_SET_OWNER = re.compile(r"^set W5t=Player\((\d+)\)$")
_TECH_CALL = re.compile(r"^call SetPlayerTechResearched\(W5t,\$([0-9a-fA-F]{8}),(\d+)\)$")


def _a5t_body() -> str:
    start = SCRIPT.index("function A5t takes nothing returns nothing")
    end = re.compile(r"\n\s*endfunction").search(SCRIPT, start)
    return SCRIPT[start:end.start()]


def _difficulty_grants() -> dict[int, list[tuple[int, str, int]]]:
    """Lp -> [(player, tech code, level)] for the Lp==1..6 chain at the end of A5t."""
    body = _a5t_body()
    pos = body.index("if Lp==1 then")
    depth = 0
    lp: int | None = None
    owner: int | None = None
    out: dict[int, list[tuple[int, str, int]]] = {}
    for line in body[pos:].splitlines():
        text = line.strip()
        branch = _LP_BRANCH.match(text)
        if branch:
            depth += 1
            lp = int(branch.group(1))
            continue
        if text == "endif":
            depth -= 1
            if depth == 0:
                break
            continue
        if text.startswith("if ") and text.endswith(" then"):
            depth += 1
            continue
        if text.startswith("elseif "):
            continue
        set_owner = _SET_OWNER.match(text)
        if set_owner:
            owner = int(set_owner.group(1))
            continue
        call = _TECH_CALL.match(text)
        if call:
            if lp is None or owner is None:
                raise AssertionError(f"tech call outside an Lp branch or before set W5t: {text}")
            code = bytes.fromhex(call.group(1)).decode("latin-1")
            out.setdefault(lp, []).append((owner, code, int(call.group(2))))
    return out


def _merged(lp: int) -> dict[str, int]:
    return {code: level for _owner, code, level in _difficulty_grants()[lp]}


def _owners(lp: int) -> dict[str, int]:
    return {code: owner for owner, code, _level in _difficulty_grants()[lp]}


def _tech_effect(code: str) -> str:
    from ordr.upgrades import read_w3q, wts

    _original, fields = read_w3q()[code]
    value = fields.get(("gef1", 0), "")
    match = re.match(r"TRIGSTR_(\d+)$", str(value))
    return wts()[int(match.group(1))] if match else str(value)


class LineTechsRoundTrip(unittest.TestCase):
    def test_the_parser_sees_all_six_difficulty_branches(self):
        self.assertEqual(sorted(_difficulty_grants()), [1, 2, 3, 4, 5, 6])

    def test_easy_set_matches_the_script(self):
        from ordr.episode import LINE_TECHS
        from ordr.rules import Difficulty

        self.assertEqual(_merged(1), LINE_TECHS[Difficulty.EASY])

    def test_normal_set_matches_the_script(self):
        from ordr.episode import LINE_TECHS
        from ordr.rules import Difficulty

        self.assertEqual(_merged(2), LINE_TECHS[Difficulty.NORMAL])


class TheFourEasyNormalExtrasBelongToPlayer5(unittest.TestCase):
    def test_easy_extras_are_player5(self):
        owners = _owners(1)
        self.assertEqual({code: owners[code] for code in ("R01D", "R00Y")}, {"R01D": 5, "R00Y": 5})

    def test_normal_extras_are_player5(self):
        owners = _owners(2)
        self.assertEqual({code: owners[code] for code in ("R01E", "R00Z")},
                         {"R01E": 5, "R00Z": 5})

    def test_the_line_techs_are_player6(self):
        easy, normal = _owners(1), _owners(2)
        self.assertEqual({code: easy[code] for code in ("R00O", "R00B")},
                         {"R00O": 6, "R00B": 6})
        self.assertEqual({code: normal[code] for code in ("R00O", "R00N", "R00A")},
                         {"R00O": 6, "R00N": 6, "R00A": 6})


class TheFourAreHpTechsThatNeverReachLineUnits(unittest.TestCase):
    def test_they_are_rhpo_upgrades(self):
        self.assertEqual({code: _tech_effect(code) for code in ("R01D", "R00Y", "R01E", "R00Z")},
                         {code: "rhpo" for code in ("R01D", "R00Y", "R01E", "R00Z")})

    def test_no_round_or_boss_unit_lists_them(self):
        from ordr.objects import read_boss_unit_ids, read_round_unit_ids, read_unit_fields

        script = (UNPACK / "war3map-recovered.j").read_bytes()
        units = read_unit_fields((UNPACK / "war3map.w3u").read_bytes())
        four = {"R01D", "R00Y", "R01E", "R00Z"}
        spawned = {**read_round_unit_ids(script), **read_boss_unit_ids(script)}
        for round_number, raw in spawned.items():
            listed = set(str(units[raw].get("upgr", "")).split(","))
            self.assertFalse(listed & four, f"round {round_number} {raw} lists {sorted(listed & four)}")

    def test_tech_mods_filters_them_out_while_a_listed_hp_tech_applies(self):
        from ordr.episode import _tech_mods
        from ordr.objects import read_round_unit_ids

        script = (UNPACK / "war3map-recovered.j").read_bytes()
        raw = read_round_unit_ids(script)[46]
        hp, armor = _tech_mods(raw, {"R01E": 1, "R00Z": 1, "R01D": 1, "R00Y": 1})
        self.assertEqual((hp, armor), (1.0, 0.0))
        hp, _armor = _tech_mods(raw, {"R00A": 1})
        self.assertAlmostEqual(hp, 1.1, places=5)


if __name__ == "__main__":
    unittest.main()
