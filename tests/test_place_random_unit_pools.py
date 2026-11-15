"""PlaceRandomUnit pools, cited from the map's own pool definitions.

Every pool is built in war3map-recovered.j with
    call UnitPoolAddUnitType(<pool>,$<rawcode>,1.)
and the weights are uniform: all 382 additions across the 14 pools use weight 1.0. That makes the
pool contents and their probability structure source data, not an engine detail, so `ep.pool()`
reading the rawcodes from the script is correct.

What stays engine-dependent is only how the engine samples a uniform pool (the draw itself), which is
the same class of dependency as GetRandomInt. This module pins the part the map does define: membership
and the fact that every member is equally weighted.
"""
from __future__ import annotations

import re
import unittest

from ordr.objects import UNPACK

POOL_ADD = re.compile(r'UnitPoolAddUnitType\(\s*(\w+)\s*,\s*\$([0-9a-fA-F]{8})\s*,\s*([0-9.]+)\s*\)')


def _script():
    return (UNPACK / 'war3map-recovered.j').read_bytes().decode('utf-8', 'replace')


class PoolWeights(unittest.TestCase):
    def test_every_addition_uses_weight_one(self):
        rows = POOL_ADD.findall(_script())
        self.assertGreater(len(rows), 0)
        weights = {w for _, _, w in rows}
        self.assertEqual(weights, {'1.'}, weights)

    def test_there_are_fourteen_distinct_pools(self):
        rows = POOL_ADD.findall(_script())
        self.assertEqual(len({p for p, _, _ in rows}), 14)


class PoolContentsAreSourceData(unittest.TestCase):
    def test_pool_members_are_read_from_the_script(self):
        from ordr import episode as ep
        from ordr.objects import jass_rawcode
        text = _script()
        for name in ('UU', 'JU'):
            expected = [jass_rawcode(int(h, 16)) for h in
                        re.findall(r'UnitPoolAddUnitType\(' + name + r',\$(\w{8}),1\.\)', text)]
            self.assertEqual(ep.pool(name), expected, name)
            self.assertGreater(len(expected), 0)

    def test_all_fourteen_pools_parse(self):
        from ordr import episode as ep
        names = {p for p, _, _ in POOL_ADD.findall(_script())}
        self.assertEqual(len(names), 14)
        for name in sorted(names):
            self.assertGreater(len(ep.pool(name)), 0, name)


if __name__ == '__main__':
    unittest.main()
