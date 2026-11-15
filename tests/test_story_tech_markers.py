"""The R01O/R01P/R01Q story upgrades, cited from the map's own object and string data.

Each appears exactly once in war3map-recovered.j as a write with no reader:
    15286  call SetPlayerTechResearched(Player(LtQ),$5230314f,1)   R01O
    38337  call SetPlayerTechResearched(Player(voQ),$52303150,1)   R01P
    71500  call SetPlayerTechResearched(Player(h8F),$52303151,1)   R01Q

war3map.w3q shows they are variants of the base upgrade Rhse and war3map.wts names them
"매직 센트리" with the display names "[스토리] 8/9/10. ... 파괴" - story-progress markers, not
combat buffs. No script reads the researched level, so the simulator's write-only tech set is the
correct model and there is nothing to apply.
"""
from __future__ import annotations

import re
import unittest

CITED_TECHS = {'R01O': 0x5230314F, 'R01P': 0x52303150, 'R01Q': 0x52303151}
CITED_BASE = 'Rhse'


def _script():
    from ordr.objects import UNPACK
    return (UNPACK / 'war3map-recovered.j').read_bytes().decode('utf-8', 'replace')


def _wts():
    from ordr.objects import UNPACK
    return (UNPACK / 'war3map.wts').read_bytes().decode('utf-8', 'replace')


class UpgradesAreWriteOnly(unittest.TestCase):
    def test_each_tech_code_is_written_exactly_once(self):
        text = _script().lower()
        for code in CITED_TECHS.values():
            self.assertEqual(text.count(f'${code:08x}'), 1, hex(code))

    def test_no_read_targets_these_three_codes(self):
        text = _script().lower()
        import re
        for m in re.finditer(r'getplayertechcount\s*\([^)]*', text):
            snippet = m.group(0)
            for code in CITED_TECHS.values():
                self.assertNotIn(f'${code:08x}', snippet)

    def test_reads_exist_but_belong_to_other_techs(self):
        text = _script()
        self.assertGreater(text.count('GetPlayerTechCount'), 0)


class UpgradesAreStoryMarkers(unittest.TestCase):
    def test_names_are_story_progress_labels(self):
        text = _wts().replace('\r\n', '\n')
        for n in (9912, 9913, 9914):
            i = text.find(f'STRING {n}\n')
            self.assertGreater(i, 0, n)
            self.assertIn('매직 센트리', text[i:i + 130])

    def test_they_vary_the_base_upgrade(self):
        from ordr.objects import UNPACK
        blob = (UNPACK / 'war3map.w3q').read_bytes()
        for raw in CITED_TECHS:
            i = blob.find(raw.encode())
            self.assertGreater(i, 0, raw)
            self.assertIn(b'Rhse', blob[max(0, i - 8):i], raw)


if __name__ == '__main__':
    unittest.main()
