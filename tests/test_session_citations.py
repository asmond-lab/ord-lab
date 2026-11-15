"""Every citation added for the 2026-11-08 rule work, re-read from the map unpack.

This is the narrow verifier behind requirement (1): each simulator-used rule names a line in
war3map-recovered.j (or a string in war3map.wts), and this module re-reads those exact bytes so a
stale or paraphrased citation fails instead of silently drifting.

Groups are the work batches, not a taxonomy: shared LCG arithmetic, the draw sites converted to it,
the evolution wisp, quest rewards, the wildcard, the story grants, and the three late quests.
"""
from __future__ import annotations

import unittest

from ordr.objects import UNPACK

SCRIPT_CHECKS = {
    'rng.lcg_step': 'set OI=ModuloInteger($10dcd*OI+1,$7fffffff)',
    'rng.mto_def': 'function Mto takes integer gto,integer Zto returns integer',
    'wisp.open_guard': 'if GetUnitTypeId(GetTriggerUnit())!=$65304958 then',
    'wisp.mto_branch': 'if Mto(1,$2710)<=24 then',
    'quest.deal': 'function x5t takes player o5t,integer F5t returns nothing',
    'wood.attempt': 'set EJ[bcF]=EJ[bcF]+1',
    'wood.roll': 'if Mto(1,$64)>33 then',
    'rare.reroll': 'set wCF=Mto(0,41)',
    'gamble.dnf_fail': 'if Mto(1,$64)<=15 then',
    'evolution.unit': 'call CreateUnit(Player(qdt),tO[Mto(0,12)]',
    'evolution.target': 'if JQ[Vdt]==$8c then',
    'evolution.swap': 'if ig[ydt]==$64 then',
    'quest.q004': 'DUt(stQ,$65303139,2',
    'quest.q006': 'GetObjectName($65303139)',
    'wildcard.spend': 'call SetUnitAbilityLevel(hcF,$41303943,GcF-1)',
    'wildcard.grant': 'call SetUnitAbilityLevel(wW[oXo],$41303943',
    'story.e01a': 'call DUt(Player(h8F),$65303141,1',
    'story.h05y': 'call CreateUnit(CoQ,$68303559,poQ',
    'quest.q014': 'if Ev[FVo]>=4 then',
    'quest.q015': 'if Ev[SjF]>=3 then',
    'quest.q007': 'if Xv[CGo]>=4 then',
    'counter.ev': 'set Ev[Hco]=Ev[Hco]+1',
}

WTS_CHECKS = {
    'wildcard.name': '와일드카드-특별함',
    'wildcard.effect': "선택한 '특별' 유닛을 복제",
    'wisp.e019': '희귀위습',
    'wisp.e017': '안흔함위습',
    'wisp.e01A': '초월위습',
    'tech.r01o': '[스토리]',
    'tech.magic_sentry': '매직 센트리',
}


def _script():
    return (UNPACK / 'war3map-recovered.j').read_bytes().decode('utf-8', 'replace')


def _wts():
    return (UNPACK / 'war3map.wts').read_bytes().decode('utf-8', 'replace')


class ScriptCitations(unittest.TestCase):
    def test_every_cited_line_is_present_verbatim(self):
        text = _script()
        missing = {k: v for k, v in SCRIPT_CHECKS.items() if v not in text}
        self.assertEqual(missing, {})


class StringCitations(unittest.TestCase):
    def test_every_cited_string_is_present_verbatim(self):
        text = _wts()
        missing = {k: v for k, v in WTS_CHECKS.items() if v not in text}
        self.assertEqual(missing, {})


class CitationDiscipline(unittest.TestCase):
    def test_the_verifier_covers_every_group(self):
        groups = {k.split('.')[0] for k in SCRIPT_CHECKS}
        self.assertTrue({'rng', 'quest', 'wisp', 'wood', 'gamble', 'evolution', 'wildcard', 'story'} <= groups)

    def test_no_citation_is_a_bare_hex_without_context(self):
        bare = {k: v for k, v in SCRIPT_CHECKS.items() if v.strip('$0-9a-fA-F') == ''}
        self.assertEqual(bare, {})

    def test_short_citations_still_carry_a_call_or_assignment(self):
        for key, snippet in SCRIPT_CHECKS.items():
            if len(snippet) < 30:
                self.assertTrue(('(' in snippet) or ('=' in snippet), (key, snippet))


if __name__ == '__main__':
    unittest.main()
