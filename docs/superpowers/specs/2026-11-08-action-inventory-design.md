# Action inventory design (approved by EPIC t15u, 2026-11-08 KST)

Goal: every player-legal action in ORDR_S2_2.331[R] (SHA256 d79290d3...1976) is enumerated from the map,
linked to conditions/cost/timing/effects with byte citations, and mapped to the training env so that an
autonomous policy (0% teacher deferral / auto-plan in the evaluated path) can learn all of them.

Approved direction (parent design, EPIC t14u/t15u):
- Map shop/fusion/research/skill/item/chat actions all linked to evidence.
- Unit-set commands + in-combat decisions on a time/position stepper; native auto-attack stays native.
- Teacher fallback / auto-plan / hidden auto-spend removed from the learning & evaluation path.
- Native engine commands (move/attack/stop/hold/smart/patrol, selection) listed separately as
  ENGINE candidates; they are not "extracted from the map" and do not inflate map completeness.

Sub-project 1 (this milestone): entry-point extractor + canonical inventory + env coverage audit.
Status vocabulary: test / mapverified / partial / missing / unknown. candidate != executable-verified.
Unknown fields are explicit `"unknown"` values, never TODO text. Disabled env actions (hidden/story
tracks off) are counted as disabled, never implemented.

Later sub-projects (NOT in this milestone): time stepper, unit-set commands, chat/item actions in env,
removal of auto paths, autonomous RL.
