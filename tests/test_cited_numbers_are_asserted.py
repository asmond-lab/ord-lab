"""Requirement (2): every number a CitedRule cites is ASSERTED by a test, not merely mentioned.

A CitedRule says "the map has this line"; that alone does not show the simulator USES the number.
This audit reads each CitedRule's snippet, extracts the numeric constants it contains, and checks that
some test file contains that value as an actual integer literal.

Matching is structural, not textual:

  * Snippets are JASS, where numbers are often written in hex (`$2710`, `$1194`). A hex literal is
    only evidence of its VALUE, so `$2710` is compared as 10000 - not as the digit string "2710",
    which no test ever writes. Object/rawcode hex (8 digits decoding to four printable ASCII bytes,
    e.g. `$68303630`) is identity data, not a rule number, and is dropped, as are `Rect(...)`
    world coordinates.
  * The test side is an AST walk over tests/test_*.py: every `ast.Constant` holding an int, plus the
    negative form `-N` parsed as `UnaryOp(USub, Constant)`. Comments, docstrings and digits buried
    inside a different number can no longer satisfy a citation. The old substring match accepted
    `-3200.0` for the cited 320 and `:13882` in a docstring for the cited 1388; neither passes now.

Two escape hatches stay explicit and countable:

  * ALLOWLIST - cited rules whose number is genuinely covered by another mechanism (an indirect
    assertion through a computed value, or a snippet that is object data rather than a JASS line).
    One line of reason per rule, and the list is kept small by an assertion below so it cannot grow
    into a dumping ground. Every allowlist entry is printed with its reason.
  * KNOWN_HOLES - cited numbers with NO test at all. These are NOT allowlisted: the primary test
    fails on them by design, so a hole stays visible instead of being silenced. If a hole is later
    covered, KNOWN_HOLES must shrink; a stale entry fails the documentation test.

Numbers 0, 1 and single digits generally are skipped: they occur in nearly every test file and prove
nothing (the original audit used the same 2+ digit floor).
"""
from __future__ import annotations

import ast
import importlib
import pkgutil
import re
import unittest
from pathlib import Path

import ordr

TESTS_DIR = Path(__file__).resolve().parent

HEX = re.compile(r'\$([0-9a-fA-F]+)')
COORD_RECT = re.compile(r'Rect\([^)]*\)')
DECIMAL = re.compile(r'(?<![0-9A-Za-z.])(\d{2,})(?![0-9A-Za-z.])')
SKIP_NUMBERS = {0, 1}

# Rule name -> one-line reason its cited number is legitimately absent as a literal.
# Empty today: every cited rule number that is not a JASS hex constant has a literal assertion.
ALLOWLIST: dict[str, str] = {}

# Genuine holes: cited numbers no test asserts. NOT allowlisted - the primary test fails on these.
# Both former entries are now closed by real assertions:
#   LCF_GOLD 75      - tests/test_q002_wood_quest.py pins `set DcF=75*Dk` (:58923) and the map's
#                      "현재 라운드 x 75" text tag (:68968), and exercises the 75*r payout.
#   HIGH_CAP 35000   - the same file decodes $88b8 from the citation and asserts ep.HIGH_CAP.
KNOWN_HOLES: set[tuple[str, int]] = set()


def _citations():
    found = []
    for info in pkgutil.iter_modules(ordr.__path__):
        try:
            module = importlib.import_module('ordr.' + info.name)
        except Exception:
            continue
        for attr, value in vars(module).items():
            if type(value).__name__ == 'CitedRule' and hasattr(value, 'snippet'):
                found.append((info.name, attr, value.snippet))
    return found


def _is_rawcode(digits):
    """8 hex digits that decode to four printable ASCII bytes name a Warcraft III object."""
    if len(digits) != 8:
        return False
    value = int(digits, 16)
    return all(0x20 <= (value >> (8 * i)) & 0xFF <= 0x7E for i in range(4))


def _cited_numbers(snippet):
    """The numeric values a JASS snippet states, hex decoded, rawcodes/coordinates removed."""
    found = set()

    def take_hex(match):
        digits = match.group(1)
        if not _is_rawcode(digits):
            found.add(int(digits, 16))
        return ' '

    text = HEX.sub(take_hex, COORD_RECT.sub('', snippet))
    found.update(int(digits) for digits in DECIMAL.findall(text))
    return {number for number in found if number not in SKIP_NUMBERS}


def _test_trees():
    for path in sorted(TESTS_DIR.glob('test_*.py')):
        # The audit must never satisfy itself: ALLOWLIST/KNOWN_HOLES name numbers in this very file,
        # and the spot checks below contain 21/41/50/65. Counting them would fake coverage.
        if path.resolve() == Path(__file__).resolve():
            continue
        # utf-8-sig: test_fidelity_citations.py starts with a BOM; plain utf-8 would fail to parse.
        yield path, ast.parse(path.read_text(encoding='utf-8-sig'))


def _literal_values(include_floats=False):
    """Integer (and optionally float) constants present anywhere in test code."""
    values = set()
    for _path, tree in _test_trees():
        for node in ast.walk(tree):
            if isinstance(node, ast.Constant):
                value = node.value
                if type(value) is int:            # type() is int, so bool is excluded
                    values.add(value)
                elif include_floats and type(value) is float:
                    values.add(value)
            elif (isinstance(node, ast.UnaryOp) and isinstance(node.op, ast.USub)
                  and isinstance(node.operand, ast.Constant)):
                value = node.operand.value
                if type(value) is int:
                    values.add(-value)
                elif include_floats and type(value) is float:
                    values.add(-value)
    return values


def _audit():
    literals = _literal_values()
    pairs, matched, allowlisted = set(), 0, 0
    holes = set()
    for _module, attr, snippet in sorted(_citations()):
        for number in sorted(_cited_numbers(snippet)):
            pairs.add((attr, number))
            if number in literals:
                matched += 1
            elif attr in ALLOWLIST:
                allowlisted += 1
            else:
                holes.add((attr, number))
    return {
        'cited': len(pairs),
        'matched': matched,
        'allowlisted': allowlisted,
        'holes': sorted(holes),
    }


class CitedNumbersAreAsserted(unittest.TestCase):
    def test_every_cited_number_is_asserted_as_an_integer_literal(self):
        audit = _audit()
        self.assertEqual(
            audit['holes'], [],
            f"{len(audit['holes'])} cited number(s) have no integer literal in any test "
            f"(of {audit['cited']} rule/number pairs: {audit['matched']} matched by AST, "
            f"{audit['allowlisted']} allowlisted, {len(ALLOWLIST)} allowlist rule(s)): "
            f"{audit['holes']}",
        )

    def test_the_unverified_set_is_exactly_the_documented_holes(self):
        holes = set(_audit()['holes'])
        self.assertEqual(
            holes, KNOWN_HOLES,
            'KNOWN_HOLES is out of date: '
            f'undocumented={sorted(holes - KNOWN_HOLES)} fixed={sorted(KNOWN_HOLES - holes)} '
            '(add a real assertion, or move a fixed pair out of KNOWN_HOLES)',
        )

    def test_the_audit_reports_its_coverage(self):
        audit = _audit()
        print(
            f"cited rule/number pairs={audit['cited']} ast-matched={audit['matched']} "
            f"allowlisted={audit['allowlisted']} allowlist-rules={len(ALLOWLIST)} "
            f"genuine-holes={len(audit['holes'])}"
        )
        for rule, reason in sorted(ALLOWLIST.items()):
            print(f'  allowlist {rule}: {reason}')
        self.assertGreater(audit['cited'], 0)
        self.assertLessEqual(len(ALLOWLIST), 5, 'allowlist grew too large to be a special case')
        for rule, reason in ALLOWLIST.items():
            self.assertTrue(reason.strip(), f'allowlist entry {rule} has no reason')

    def test_the_audit_has_numbers_to_check(self):
        total = sum(len(_cited_numbers(snippet)) for _, _, snippet in _citations())
        self.assertGreater(total, 0)


class SpotChecks(unittest.TestCase):
    """The headline numbers, now matched as AST literals rather than as substrings."""

    def test_the_clear_rounds_are_asserted(self):
        literals = _literal_values()
        for number in (41, 50):
            self.assertIn(number, literals)

    def test_the_damage_level_and_tick_are_asserted(self):
        numbers = _literal_values(include_floats=True)
        self.assertIn(21, numbers)
        self.assertIn(0.5, numbers)

    def test_the_snapshot_round_is_asserted(self):
        self.assertIn(65, _literal_values())


if __name__ == '__main__':
    unittest.main()
