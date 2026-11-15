import io

path = "crates/or-ordr-core/src/audit.rs"
lines = io.open(path, encoding="utf-8").read().split("\n")

start = next(i for i, l in enumerate(lines) if "one of the One Piece branch's four" in l)
second = next(i for i, l in enumerate(lines) if "cross-family note (the counter itself is" in l)

r1 = (
    '            "out-of-episode (:57268 `Iv` starts 26 and every one of its seven reads feeds '
    '`H9F` :8456-:8461, which only adds and levels `$41303451` = `A0VN`; the port\'s own '
    '`war3map.w3a` decode shows `A0VN` is base `Aimp` with exactly seven UI/name fields and no data '
    'field, and the whole script holds only 2 `UnitAddAbility`, 16 `SetUnitAbilityLevel` and 2 '
    '`==0` guards for that raw with no level consumer; pinned by '
    'berry::iv_reaches_only_the_data_free_aimp_row_a0vn): the `Iv` write at :62574 cannot change a '
    'modelled number, so no magic-resistance input was invented",'
)

r2 = (
    '            "out-of-episode (:23214-:23244 the `uyo` 꾸러미상자 body IS a real map rule and is '
    'now transcribed as `berry::bundle_box_open` - the ten `A14A..A14J` casts map to '
    '`AI02/AI00/AI01/AI03/AI18/AI21/AI17/AI19/AI16/AI20` via `berry::bundle_box_item`, the claim '
    'finds the raw in `pN`/`AN` at :23221 and swap-removes it at :23223, `hv+1` lands at :23239 and '
    '4 lumber at :23276, and the `-1` refusal at :23228 returns `None`; pinned by '
    'berry::the_bundle_box_casts_match_the_a149_spellbook_and_the_unique_pool and '
    'berry::tests::the_bundle_box_grants_only_a_live_unique_pool_entry). The remaining step is '
    '`env` wiring: it needs `entity::H0BR_RAW` (the only `A149` carrier per `war3map.w3u`) plus an '
    '`ActionKind::OpenBundle` / `open_bundle:<cast>` token, neither of which exists yet, and both '
    'live in files this catalog change does not own",'
)

lines[start] = r1
lines[second] = r2

io.open(path, "w", encoding="utf-8", newline="").write("\n".join(lines))
print("patched", start + 1, second + 1)
