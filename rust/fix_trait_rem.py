import io

path = "crates/or-ordr-core/src/audit.rs"
lines = io.open(path, encoding="utf-8").read().split("\n")

r1 = (
    '            "out-of-episode (:62346-:62399 `o3o` is a `GX[as]` phase machine whose per-tick '
    "cadence is engine-side - `apply_a11y_entry` dispatches one entry at a time and the 0.05/0.15 s "
    "spacing is registered as engine-external in `notes/trait.md` under "
    '`engine-external:a11y-o3o-timer-cadence`; pinned by '
    "traits::a11y_pulse_is_the_o3o_phase_machine): the `A11Y` spell-effect body IS modelled - "
    "`U6o` (:29489-:29512) runs `TriggerExecute(tn)` before its own writes, the action is `o3o` "
    "(:82242/:82244 with `U5=function o3o` at :80189), both effect phases enumerate 875 under "
    "`Condition(PH)` = `F3o` (:11173, enemy, `A04M` level 41+, turn speed != .49), phase 1 "
    "(`N3o` :20994-:21014) adds `A11Z`, `UnitRemoveBuffs` and a `berserk` order, every tenth entry "
    "adds the yaw draw plus the `y6o` blast group at 350000 CHAOS/NORMAL, and phase 2 (`A3o` "
    ':4629-:4639) firebolts `B07S` carriers and locks turn speed",'
)

r2 = (
    '            "out-of-episode (:35311-:35328 `aCo` is transcribed as `traits::aco_grants` and '
    "pinned by traits::aco_grants_match_the_body; the `AEme` morphs only call "
    "`UnitMakeAbilityPermanent`, and the `A0RU` `ModifyHeroStat` +10 STR/AGI/INT at hero 20 is hero "
    "attribute state the `Attacker` does not carry, registered as engine-external): all 24 granted "
    "abilities are classified 4 (a) / 4 (b) / 16 (c) in `notes/trait.md` and machine-checked by "
    "traits::every_grant_carries_an_a_b_c_verdict, which asserts each row's snippet occurs on its "
    "cited line of the recovered script; the (a) rows are `A0D6`, `A0PQ`, `A0S7` and `A0S8`, "
    "pinned by traits::a0s7_dot_decodes_the_ability_row, "
    "traits::a0pq_and_a0d6_decode_their_rows and "
    'traits::a0s8_rider_matches_the_map_arithmetic",'
)

r3 = (
    '            "out-of-episode (:27634 the `$30d40 + (A04M level - 1) * $2710` rider is kept signed '
    "because `GetUnitAbilityLevel` reads 0 when absent, so the absent-`A0S8` case really produces "
    "190000; pinned by traits::a0s8_rider_matches_the_map_arithmetic): the 34 state_only rows' "
    "grants/increments/summons all execute through `MapData::traits` -> `TraitBook::apply_use` plus "
    "`env::use_trait`'s create/replace branch, and the four decodable effects above now change "
    'modelled numbers instead of only granting state",'
)

r4 = (
    '            "out-of-episode (:64272 the 14.25% roll is `if Mto(1,$190)<=57 then` inside `pSo`, '
    "registered on the unit by `OcF($68304149,Q4)` at :81793 rather than through `Kdt(12)`, and "
    ":64339 sits in the `else` of `if dCo then` where `dCo=false` at :64276 is the ABSENT-`A0S8` "
    "case; pinned by traits::the_a0s8_attack_proc_is_the_h0ai_unit_rule_not_the_trait): the seven "
    "TRAIT_SKILLS rows carry their decoded numbers and no new proc follows from them, because "
    "`trait_procs` reads only the chance/damage/radius/hits keys and none of those rows has a "
    'chance key",'
)

for index, new_text in ((826, r1), (827, r2), (828, r3), (829, r4)):
    lines[index] = new_text

io.open(path, "w", encoding="utf-8", newline="").write("\n".join(lines))
print("rewrote 4 trait residuals")
