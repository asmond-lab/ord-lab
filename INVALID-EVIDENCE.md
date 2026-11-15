# INVALID EVIDENCE - 2026-11-10

Rule this file records: training and promotion are allowed only at a difficulty whose map rules are
fully implemented. `--allow-gaps` violated that rule, so it has been removed from the CLI. Nothing
listed below is promotion evidence. No file listed here was deleted; each is marked invalid in place.

## 1. Artifacts from the removed `--allow-gaps` hatch (`C:\Users\123\AppData\Local\Temp\`, bash `/tmp`)

Policy checkpoints (`train` output, weights only; produced by ordr-backend runs that could only start
through the removed hatch):

- `/tmp/diag_before.json` - NOT promotion evidence (allow-gaps policy checkpoint).
- `/tmp/diag_before2.json` - NOT promotion evidence (allow-gaps policy checkpoint).
- `/tmp/diag_after.json` - NOT promotion evidence (allow-gaps policy checkpoint).
- `/tmp/diag_inst.json` - NOT promotion evidence (allow-gaps policy checkpoint).
- `/tmp/nosell-before.json` - NOT promotion evidence (allow-gaps policy checkpoint).
- `/tmp/nosell.json` - NOT promotion evidence (allow-gaps policy checkpoint).
- `/tmp/final_before.json` - NOT promotion evidence (allow-gaps policy checkpoint).
- `/tmp/final_after.json` - NOT promotion evidence (allow-gaps policy checkpoint).
- `/tmp/rb.json` - NOT promotion evidence (allow-gaps policy checkpoint).
- `/tmp/o1.json` - NOT promotion evidence (allow-gaps policy checkpoint).
- `/tmp/o2.json` - NOT promotion evidence (allow-gaps policy checkpoint).
- `/tmp/o3.json` - NOT promotion evidence (allow-gaps policy checkpoint).
- `/tmp/d5.json` - NOT promotion evidence (allow-gaps policy checkpoint).
- `/tmp/b2.json` - NOT promotion evidence (allow-gaps policy checkpoint).
- `/tmp/b3.json` - NOT promotion evidence (allow-gaps policy checkpoint).
- `/tmp/probe1.json` - NOT promotion evidence (allow-gaps policy checkpoint).
- `/tmp/probe2.json` - NOT promotion evidence (allow-gaps policy checkpoint).

Eval logs (`eval` output, JSONL):

- `/tmp/eval_before.jsonl` - NOT promotion evidence (allow-gaps eval; 40 episodes from seed 500, so it
  also ran holdout-adjacent seeds 520-539).
- `/tmp/eval_after.jsonl` - NOT promotion evidence (allow-gaps eval; 40 episodes from seed 500).
- `/tmp/eval_zero.jsonl` - NOT promotion evidence (allow-gaps eval; 40 episodes from seed 500).
- `/tmp/b2.jsonl` - NOT promotion evidence (allow-gaps eval log; same run family as `b2.json`).

Hatch and verification logs matching `diag_*`, `final_*`, `f2*`, `f3*`:

- `/tmp/diag_before.log` - NOT promotion evidence; the log itself prints the hatch warning
  (`WARNING: --allow-gaps skipped the action-family gate`).
- `/tmp/final_curve.log` - NOT promotion evidence; training curve whose header prints the same hatch
  warning.
- `/tmp/f2.log` - NOT promotion evidence; hatch warning plus the 10 open Easy families.
- `/tmp/f3.log` - NOT promotion evidence; hatch warning plus the 10 open Easy families.
- `/tmp/final_audit.log` - diagnostic citation audit; NOT promotion evidence.
- `/tmp/final_cites.log` - diagnostic citation audit; NOT promotion evidence.
- `/tmp/final_ga.log` - golden layer-4 replay diagnostic; NOT promotion evidence.
- `/tmp/final_ge.log` - golden layer-3 replay diagnostic; NOT promotion evidence.
- `/tmp/final_state.log` - mixed test-suite console output; NOT promotion evidence.
- `/tmp/final_build.log` - cargo build log; NOT promotion evidence.
- `/tmp/final_clippy.log` - cargo clippy log; NOT promotion evidence.
- `/tmp/final_fmt.log` - cargo fmt log (empty); NOT promotion evidence.
- `/tmp/final_test.log` - cargo test log; NOT promotion evidence.
- `/tmp/f35c434e-9413-439c-8440-ad5da120fa5e.tmp` - empty unrelated temp file that only matches the
  literal `f3*` prefix; not an evidence artifact.

Files named in the instruction that do not exist in the temp dir: `rb2.json`, `rb3.json`,
`rb4.json`, `f1.json`.

## 2. Python contamination (strategy injection and income injection)

Planner/teacher runs (`scratch/planner_rollout.py`): the script hardcodes
`ht.DEEP_CHAIN_TARGET = 'h03M'` (a reserved 42-leaf, 21-recipe build tree applied bottom-up) and, for
the `p5` set, grants a counterfactual `picks=5` select-wisp budget at reset. Both inject strategy or
resources the map did not provide, so these are invalid under the environment-only principle.

- `scratch/planner_runs/p5_1.json`, `p5_2.json`, `p5_3.json`, `p5_4.json`, `p5_5.json`, `p5_6.json`,
  `p5_7.json` - INVALID (planner strategy + counterfactual wisp grant).
- `scratch/planner_runs/p5_1.log` .. `p5_7.log` - INVALID (same runs).
- `scratch/planner_runs/p0_0.log` .. `p0_7.log` - INVALID (same planner script with `--picks 0`;
  the hardcoded `h03M` chain strategy is still injected). No `p0_*.json` files exist.

Income-injected eval JSONs (their contents include `income_injected_gold`, i.e. the eval modified
income rather than measuring the environment):

- `eval_easy_story_income_100.json` - INVALID (income injected).
- `eval_easy_story_income_full_100.json` - INVALID (income injected).
- `eval_easy_story_off_100.json` - INVALID (income injected).
- `eval_easy_story_on_100.json` - INVALID (income injected).
- `scratch/audit_E2/eval_easy_story_income_100.json` - INVALID (copy of an income-injected log).
- `scratch/audit_E2/eval_easy_story_income_full_100.json` - INVALID (copy).
- `scratch/audit_E2/eval_easy_story_off_100.json` - INVALID (copy).
- `scratch/audit_E2/eval_easy_story_on_100.json` - INVALID (copy).
- `scratch/step43/E/sandbox/eval_easy_story_income_100.json` - INVALID (copy).
- `scratch/step43/E/sandbox/eval_easy_story_income_full_100.json` - INVALID (copy).
- `scratch/step43/E/sandbox/eval_easy_story_off_100.json` - INVALID (copy).
- `scratch/step43/E/sandbox/eval_easy_story_on_100.json` - INVALID (copy).

(`tests/test_easy_story_track_logs.py` and the `scratch/step*/backup/tests/` copies also contain the
string `income_injected_gold`; they are test code asserting the field, not eval artifacts.)

## 3. Holdout contamination: seeds 500-519

The whole 500-599 block is contaminated, not only 512-519. `scratch/run_planner_100.sh` runs the
planner over the chunks `500-511`, `512-524`, `525-537`, `538-550`, `551-563`, `564-576`, `577-588`,
`589-599`, with both `--picks 0` (p0) and `--picks 5` (p5), so every seed 500-599 was consumed by a
strategy-injecting run:

- 500, 501, 502, 503, 504, 505, 506, 507, 508, 509, 510, 511 - CONTAMINATED (p0 run, seeds 500-511).
- 512, 513, 514, 515, 516, 517, 518, 519 - CONTAMINATED (p0 and p5 runs, seeds 512-524).
- 520-599 - CONTAMINATED (p0 and p5 runs over the remaining chunks).

The income-injected evals used seeds 1000-1099 and did not touch 500-519, but those seeds carry a
second, independent reason to be invalid (income injection, section 2).

## 4. Holdout band: lead RULED 600..=619 (done)

The lead ruled on 2026-11-10: the holdout moves to **600..=619** (20 seeds). The decision accepted
the finding that the entire 500-599 planner block is unusable, so the former 500..=519 holdout is
gone in full.

Implemented:

- `HOLDOUT_START = 600`, `HOLDOUT_END_EXCLUSIVE = 620`, `HOLDOUT_SEEDS` = 600..=619 (20 seeds).
- `VALIDATION_SPLIT` narrowed from `500..1000` to `600..1000`: 500-599 is contaminated, so keeping it
  in the validation band would let contaminated seeds be scored. The narrowed band is disjoint from
  `TRAIN_SPLIT = 2000..10000` and from the contaminated block.
- CLI defaults: `eval --seed-start 600 --episodes 20`; `train --seed-start 2000`.
- Refused bands unchanged: `0..300` and `10000..10300`.
- `train_and_holdout_ranges_are_disjoint` also asserts the holdout is disjoint from the contaminated
  `500..600` block.

Reason the band is clean: the planner used 500-599; the income evals used 1000-1099; the learner's
training starts at 2000; the allow-gaps eval logs used 500-539. Seeds 600-619 were used by none of
them, and the band passes `validate_eval_seeds` (outside the refused `0..300` and `10000..10300`).

## 5. FOUNDATION 2026-11-15: every ORDR Easy/Normal/Hard result to date is INVALID

Ruling applied in code on 2026-11-15 (`rust/notes/FOUNDATION_20261115.md`): reward is win/loss only,
training starts from zero, the ordering gate cannot be skipped, train seeds are `2000..=2999`, model
selection `4000..=4019`, final holdout `3000..=3019`; `0..300`, `500..700` and `10000..10300` are refused.
The results below were produced in breach of at least one of those rules and are not evidence of
anything. They are kept on disk (not deleted) for diagnosis only.

Reasons used below:

- **S** - trained with `--shaping` (potential-based reward shaping) and/or the shaped CEM fitness
  `cem_score_shaped` (boss damage, rounds, shaped return mixed into selection).
- **H** - trained from a hand-written / encoded initial policy (`--init-policy`, e.g.
  `notes/ck_probe_encoded.json`, built by `scratch/tools/init_policy.py` / `examples/priority_encode.rs`),
  or a checkpoint descended from one.
- **R** - `--replay-prior` order-frequency prior (imitation prior).
- **Q** - judged and/or selected on seeds `600..=699`, which were evaluated repeatedly and used to choose
  between checkpoints (selection-on-test). The whole `600..700` block is now refused.
- **U** - `unordered: true` (ordering gate skipped with `--allow-unordered`).
- **B** - CEM candidate selection on the fixed train-band `2400..=2419` (`VALIDATION_BAND` before
  2026-11-15) with the boss-progress tie-break; not a holdout number in any case.

Easy "100%" (difficulty_id 1, `600..=699`, 100 episodes, argmax, `passes_threshold: true`) - INVALID:

- `rust/notes/ev_easy_v4_100.jsonl`, `rust/logs/ev_easy_v4_100.jsonl` - S, H, Q. Policy
  `notes/ck_easy_v4.json` = `train --algorithm cem --shaping ... --init-policy notes/ck_probe_encoded.json`
  (`rust/notes/learning_breakthrough_20261114.md:42-43`).
- `rust/logs/final_easy_100.jsonl` - Q, and S/H by lineage (Easy v4 family).
- `logs/base_easy_100_after_dice.jsonl` - Q, and S/H by lineage.
- `logs/regress_easy_check.jsonl` - Q, and S/H by lineage.
- `logs/easy_ck_norm16.jsonl` - Q, and S/H by lineage (Normal n16 checkpoint run on Easy).
- `notes/ck_probe_encoded.json` itself (Easy 100/100 per `learning_breakthrough_20261114.md:65`) - H:
  a hand-encoded priority policy, not a learned one.

Normal (difficulty_id 2, all at or below 5%, none passing) - INVALID as evidence either way (Q, plus S/H
where trained by the CEM `--shaping --init-policy` chain):

- `rust/logs/ev_normal_100.jsonl`, `rust/logs/ev_norm_fortune.jsonl`, `rust/logs/probe1.jsonl`,
  `rust/logs/ev_norm_vocab.jsonl`, `rust/logs/final_norm_100.jsonl`, `rust/logs/diag_split30.jsonl`,
  `rust/logs/diag_split30b.jsonl`, `rust/logs/norm_split100.jsonl`, `rust/logs/probe1_40.jsonl`,
  `rust/logs/norm_bossfix100.jsonl`, `rust/logs/norm_verify100.jsonl`
- `logs/norm_after_dice_100.jsonl`, `logs/norm_n14_100.jsonl`, `logs/norm_pre_heldfrac_100.jsonl`,
  `logs/norm_n15_100.jsonl`, `logs/norm_n16_100.jsonl` (1/100), `logs/norm_n17_100.jsonl`,
  `logs/tmp_timing.jsonl`, `logs/norm_revert_check.jsonl` (1/100), `logs/norm_obj_gate.jsonl` (1/100),
  `logs/norm_pad20.jsonl` (1/20)
- `logs/val_band_20.jsonl`, `logs/norm_band2400.jsonl`, `logs/timing_probe.jsonl` - B (train-band
  selection runs, seeds 2400+); never promotion evidence.

Hard (difficulty_id 3):

- `logs/hard_base20.jsonl` - U, Q (`unordered: true`, seeds 600..=619).

Earlier Easy logs on seeds 500-599 (`scratch/eval_ordr_smoke*.jsonl`, `logs/eval_smoke_bandit_100*.jsonl`,
`scratch/tmp_trained_eval.jsonl`, `scratch/tmp_control_untrained_now.jsonl`, `scratch/after_fix_eval.jsonl`,
`logs/fresh/eval_untrained_500_599.jsonl` (U), `logs/eval_easy_untrained_100_seed500.jsonl` (U)) were
already invalid under section 3; `rust/scratch/train/holdout_gen1.jsonl` (600..=619) is Q.

Training artifacts that carry H/S/R and must not seed any future run (the CLI flags no longer exist):
`notes/ck_probe_encoded.json`, `notes/ck_easy_v4.json` and every checkpoint trained with `--init-policy`
from them (the OmO normal run started 2026-11-15 08:11 KST used `--init-policy`; the Normal `n14..n17` checkpoints have no recorded train command in the notes and are treated as H until shown otherwise),
`scratch/tools/init_policy.py`, `scratch/tools/wire_prior.py`, `scratch/tools/evolve*.sh`,
`scratch/tools/human_pipeline.sh`, `scratch/train/run_b..run_e/run.sh`.

Valid going forward: only a from-zero, win/loss-reward run on train seeds `2000..=2999`, selected on
`4000..=4019`, then judged once on `3000..=3019` through the ordering gate.

## 6. FOUNDATION 2026-11-15 (cp19): 시드 규칙이 CLI에 없던 시기의 실행

이 절은 삭제하지 않는다. 아래 범위로 실행된 산출물은 이후 코드에서 재현 자체가 거부된다.

cp19 이전에는 `curriculum::validate_seeds`가 라이브러리에만 존재했고 `or-ordr-cli`의 `train`과
`eval`은 `--seed-start`를 검증 없이 그대로 사용했다. 따라서 오염 범위(0..300, 500..700,
10000..10300)나 학습/평가 밴드 밖 시드로 만들어진 모든 산출물은, 그 파일이 우연히 밴드 안
시드만 담고 있더라도 실행 경로가 계약을 보장하지 않았으므로 승격 근거가 될 수 없다.

cp19 이후 실제 거부가 확인된 예:
- `train --seed-start 0` → "contaminated range 0..300, 500..700 or 10000..10300"
- `train --seed-start 3000` → "outside 2000..3000"
- `eval --seed-start 0` → "contaminated range ..."
- `eval --seed-start 2995` → "outside 3000..3020"
- `eval --seed-start 3019 --episodes 2` → seed 3020에서 "outside 3000..3020"

즉 유효한 밴드는 학습이 `2000..=2999`, 선택이 `4000..=4019`, 판정이 `3000..=3019`뿐이며,
이 범위 밖에서 만들어진 기존 로그는 전부 이 절에 해당한다. 앞으로 유효한 증거는 from-zero,
win/loss 보상, 위 세 밴드만 사용한 실행뿐이다.
