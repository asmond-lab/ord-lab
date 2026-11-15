"""Behavioural cloning was removed from this environment.

Behavioural cloning needs a label source, and the only label source in this project was
`ordr.heuristic_teacher`, which encodes a hand-written winning strategy. The environment-engineering
contract for this repo bans strategy injection in action selection, learning data (including BC),
reward, evaluation and baseline performance. A teacher is a labeler; a labeler is a strategy. No
substitute labeler here is not itself a strategy (a greedy DPS bot or a scripted opener would be the
same violation), so the technique itself is unavailable in this repo.

What replaced it: `ordr.learn_smoke` (REINFORCE over `EpisodeEnv` policy mode) and
`ordr.linear_policy.LinearSoftmaxPolicy`, whose only learning signal is the map's terminal win/loss
outcome; and `ordr.policy_driver.play_autonomous` for teacher-free rollouts.

`ordr/heuristic_teacher.py` stays on disk as frozen evidence of what must not be used, imported by no
production path, enforced by `tests/test_no_teacher_in_production.py`. This module carries no behaviour:
it exists so an old import fails with this reason instead of a bare ImportError.
"""


def __getattr__(name):
    raise RuntimeError(f'ordr.bc.{name} is unavailable: behavioural cloning needs teacher labels, '
                       'and teacher labels are a banned strategy injection')
