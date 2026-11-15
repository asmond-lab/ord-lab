"""Requirement (1) at full scope: every CitedRule in the package re-reads from the map unpack.

`ordr.rules.CitedRule` is how the simulator records "this rule comes from this map line". A citation
that no longer appears in the unpack is a broken claim, so this module walks every module in the
package, collects every CitedRule instance, and looks the snippet up in war3map-recovered.j or
war3map.wts.

Two things are checked that a hand-maintained list cannot:
  * coverage - the walk is dynamic, so a new CitedRule added anywhere is audited without editing this
    file;
  * non-vacuity - the collected count must be substantial, so a refactor that stops exposing the
    constants fails here instead of silently shrinking the audit to nothing.
"""
from __future__ import annotations

import importlib
import pkgutil
import unittest

import ordr
from ordr.objects import UNPACK
from ordr.rules import CitedRule

MIN_EXPECTED_CITATIONS = 200


def _corpus():
    script = (UNPACK / 'war3map-recovered.j').read_bytes().decode('utf-8', 'replace')
    strings = (UNPACK / 'war3map.wts').read_bytes().decode('utf-8', 'replace')
    return script, strings


def _all_citations():
    found = []
    for info in pkgutil.iter_modules(ordr.__path__):
        try:
            module = importlib.import_module('ordr.' + info.name)
        except Exception:
            continue
        for attr, value in vars(module).items():
            if isinstance(value, CitedRule):
                found.append((info.name, attr, value.snippet))
    return found


class EveryCitationIsInTheMap(unittest.TestCase):
    def test_all_cited_rules_resolve(self):
        script, strings = _corpus()
        missing = [(m, a, s) for m, a, s in _all_citations() if s not in script and s not in strings]
        self.assertEqual(missing, [], f'{len(missing)} citations not found in the unpack')

    def test_the_audit_covers_a_substantial_number_of_rules(self):
        self.assertGreaterEqual(len(_all_citations()), MIN_EXPECTED_CITATIONS)

    def test_the_walk_reaches_more_than_one_module(self):
        modules = {m for m, _, _ in _all_citations()}
        self.assertGreater(len(modules), 1)


class CitationHygiene(unittest.TestCase):
    def test_no_citation_is_blank(self):
        blanks = [(m, a) for m, a, s in _all_citations() if not s.strip()]
        self.assertEqual(blanks, [])

    def test_every_citation_carries_a_note(self):
        notes = []
        for info in pkgutil.iter_modules(ordr.__path__):
            try:
                module = importlib.import_module('ordr.' + info.name)
            except Exception:
                continue
            for attr, value in vars(module).items():
                if isinstance(value, CitedRule) and not str(value.note).strip():
                    notes.append((info.name, attr))
        self.assertEqual(notes, [])


if __name__ == '__main__':
    unittest.main()
