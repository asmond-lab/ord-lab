"""Unit count 0 is a POST-CLEAR BONUS in ORDR 2.331, not a victory condition.

The map clears the game first and only then reports the count. Three script sites, quoted from
war3map-recovered.j:

    :62327  if ffo==65 then
    :62332      set qp[t0o]=iv[t0o]
    :62333      set ffo=(Xp-qp[t0o])*50
                "[클리어점수] 마지막 라운드 유닛 점수 : ...점"    <- a score line, after the run

    :71648  if CO[ZBt] and qp[ZBt]==0 and ... ==PLAYER_SLOT_STATE_PLAYING ... then
                "축하합니다. <name> 님이 유닛 카운트 0 을 달성하셨습니다!"   <- printed by uBt, the
                                                                              ending trigger, after
                                                                              "클리어하셨습니다"

    :56385  if Lp==6 and qp[O9o]==0 then   (nightmare only, Lp==6)
                set gE[O9o]=gE[O9o]+1
                "[클리어 보상] 최종 유닛 카운트 0을 달성하여 1 베리 추가 획득!"   <- an EXTRA berry

The victory conditions are separate announcements:

    :5004   Lp==1 (easy)    "41라운드 진입시 클리어합니다."
    :5017   Lp==2 (normal)  "50라운드 센고쿠 처치시 클리어합니다."
    hard+   the round-35 story deadline (:62253) plus later story checks.

qp is assigned only inside `if ffo==65 then`, so on easy (ends entering 41) and normal (ends
entering 51) qp keeps its reset default 0 and `qp==0` is true for every player who finishes. The
bonus is unreachable there and the check is vacuous, not a measurement.

So `ucz_map` (qp==0 at the win) is the map-literal check and `ucz_strict` (line count 0 at the win)
is the only reading that measures anything below round 65. These tests pin each site by its literal
source text, so the bonus cannot be mistaken for the win condition again.
"""
from __future__ import annotations

import unittest

from ordr.objects import UNPACK

SCRIPT = UNPACK / 'war3map-recovered.j'


def _script() -> str:
    return SCRIPT.read_bytes().decode('utf-8', 'replace')


def _block(text: str, start: str, end: str) -> str:
    """Slice from the first `start` to the first `end` after it."""
    begin = text.index(start)
    return text[begin:text.index(end, begin)]


class MapSites(unittest.TestCase):
    def test_snapshot_guard_is_the_only_qp_assignment(self):
        text = _script()
        self.assertEqual(text.count('if ffo==65 then'), 1)
        self.assertEqual(text.count('set qp[t0o]=iv[t0o]'), 1)
        self.assertEqual(text.count('set qp['), 1, 'qp is assigned at exactly one site')
        window = _block(text, 'if ffo==65 then', 'endfunction')
        self.assertLess(window.index('set qp[t0o]=iv[t0o]'),
                        window.index('set ffo=(Xp-qp[t0o])*50'),
                        'qp is written before the score line it feeds')
        self.assertIn('마지막 라운드 유닛 점수', window)

    def test_congratulation_is_printed_by_the_ending_after_the_clear(self):
        text = _script()
        self.assertEqual(text.count('function uBt takes nothing returns nothing'), 1)
        body = _block(text, 'function uBt takes nothing returns nothing', 'endfunction')
        for needle in ('qp[ZBt]==0', 'GetPlayerSlotState(Player(ZBt))==PLAYER_SLOT_STATE_PLAYING',
                       '축하합니다.', '유닛 카운트 0', '달성하셨습니다!'):
            self.assertIn(needle, body)
        self.assertLess(body.index('클리어하셨습니다'), body.index('qp[ZBt]==0'),
                        'the unit-count-0 congratulation runs after the clear message')

    def test_nightmare_bonus_grants_one_extra_berry(self):
        text = _script()
        self.assertEqual(text.count('if Lp==6 and qp[O9o]==0 then'), 1)
        block = _block(text, 'if Lp==6 and qp[O9o]==0 then', 'endif')
        self.assertIn('set gE[O9o]=gE[O9o]+1', block)
        self.assertIn('[클리어 보상]', block)
        self.assertIn('최종 유닛 카운트 0을 달성하여', block)
        self.assertIn('1 베리', block)


class VictoryText(unittest.TestCase):
    def test_easy_victory_is_entering_round_41(self):
        from ordr.rules import EASY_CLEAR
        text = _script()
        start = text.index('if Lp==1 then')
        self.assertLess(start, text.index('elseif Lp==2 then'))
        block = text[start:text.index('elseif Lp==2 then')]
        self.assertIn('41라운드', block)
        self.assertIn('진입시 클리어합니다.', block)
        self.assertIn('DisplayTimedTextToForce', block)
        self.assertIn(EASY_CLEAR.snippet, text, 'the CitedRule must still quote the map')

    def test_normal_victory_is_killing_sengoku_on_round_50(self):
        from ordr.rules import NORMAL_CLEAR
        text = _script()
        start = text.index('elseif Lp==2 then')
        self.assertLess(start, text.index('elseif Lp==3 then'))
        block = text[start:text.index('elseif Lp==3 then')]
        self.assertIn('50라운드', block)
        self.assertIn('센고쿠', block)
        self.assertIn('처치시 클리어합니다.', block)
        self.assertIn('DisplayTimedTextToForce', block)
        self.assertIn(NORMAL_CLEAR.snippet, text, 'the CitedRule must still quote the map')


class SimulatorConstants(unittest.TestCase):
    def test_snapshot_round_constant_matches_the_map_guard(self):
        from ordr.env import UCZ_SNAPSHOT_DK as ENV_SNAPSHOT_DK
        from ordr.rules import UCZ_SNAPSHOT_DK
        self.assertEqual(UCZ_SNAPSHOT_DK, 65)
        self.assertEqual(ENV_SNAPSHOT_DK, UCZ_SNAPSHOT_DK, 'the env must snapshot on that round')
        self.assertIn(f'if ffo=={UCZ_SNAPSHOT_DK} then', _script())

    def test_easy_and_normal_clear_before_the_snapshot_round(self):
        """The load-bearing claim: the bonus cannot be earned below round 65."""
        from ordr.episode import END_ROUND
        from ordr.rules import LATE_ROUND, UCZ_SNAPSHOT_DK, Difficulty
        text = _script()
        self.assertEqual(END_ROUND[Difficulty.EASY], LATE_ROUND)
        self.assertLess(END_ROUND[Difficulty.EASY], UCZ_SNAPSHOT_DK)
        self.assertLess(END_ROUND[Difficulty.NORMAL], UCZ_SNAPSHOT_DK)
        easy = text[text.index('if Lp==1 then'):text.index('elseif Lp==2 then')]
        normal = text[text.index('elseif Lp==2 then'):text.index('elseif Lp==3 then')]
        self.assertIn(f'{END_ROUND[Difficulty.EASY]}라운드', easy,
                      'the easy end round and the map announcement must agree')
        self.assertIn(f'{END_ROUND[Difficulty.NORMAL] - 1}라운드', normal,
                      'normal clears on completing round 50, i.e. entering 51')

    def test_easy_ucz_map_true_is_only_because_it_won(self):
        """ucz_map is vacuous on easy - still true, but pin it on a seed that actually clears.

        RE-BASELINED for the 0.5s unit-count cap (:28078 `set Tk=35`, :58329 `call TriggerEvaluate(WQ)`;
        n0o :29300/:29318). Seed 1000 used to clear easy; under the faithful cadence the line crosses the
        cap of 100 and the run dies in round 27 with the budget at zero, so the win premise is gone. Seed
        1001 clears at round 41 under the same cadence and keeps the claim honest: ucz_map is True only
        because the run won, and it carries no information (qp is never written below round 65).
        """
        from ordr.episode import run_easy_episode
        from ordr.fidelity import FidelityConfig
        # Step33 RE-BASELINE (IFCT): the whole delta is the six IFCT recipes IF01-IF06 joining the craftable set. IFCT is a LUMBER requirement: tk[1]=cxo :38611-:38619 (wj+Lv[p] vs lumber), tk[2]=WNo :32092-:32097 (spends wj+Lv[p], then Lv+=Pv), bound at :82991-:83000 via :80544-:80545; Pv=5 at :57282. Toggle check: with IFCT removed from fusion.MODELED every previous value here reproduces exactly (scratch/step33/report.md).
        # 1001 no longer clears; 1013 is a compat winner that still keeps a line standing (29 units).
        result = run_easy_episode(1013, config=FidelityConfig())
        self.assertTrue(result.win)
        self.assertEqual(result.rounds, 41)
        self.assertEqual(result.final_count, 29)
        self.assertTrue(result.ucz_map, 'qp stayed at its default 0 - vacuous, not measured')
        self.assertFalse(result.ucz_strict, 'the line is not empty at the win')

    def test_the_cap_removed_seed_1000_from_the_easy_winners(self):
        """The re-baseline's other half: seed 1000 is no longer a clear, and the loss is the cap.

        Without this, moving the assertions to a different seed would look like cherry-picking. The loss
        is pinned to the round it happens, the empty budget that ends it (:29318) and a line at the cap.
        """
        from ordr.episode import run_easy_episode
        from ordr.fidelity import FidelityConfig
        from ordr.rules import BASE_LIMIT, Difficulty
        # Step33 IFCT re-baseline (cxo :38611 / WNo :32092): pre-IFCT this loss was round 27 at exactly 100.
        result = run_easy_episode(1000, config=FidelityConfig())
        self.assertFalse(result.win)
        self.assertEqual(result.rounds, 38)
        self.assertEqual(result.deaths_left, 0)
        self.assertEqual(result.final_count, 107)
        self.assertGreaterEqual(result.final_count, BASE_LIMIT[Difficulty.EASY])
        self.assertFalse(result.ucz_map, 'ucz_map is win-gated, so a loss cannot claim it')
        self.assertFalse(result.ucz_strict)


if __name__ == '__main__':
    unittest.main()
