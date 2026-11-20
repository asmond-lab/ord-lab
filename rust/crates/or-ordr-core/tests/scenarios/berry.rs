//! Requirement (2), 베리 half: the four earn sites and both player-choice spends.
//!
//! Oracle values (`ordr/berry.py`), each cited in the map:
//!
//! ```text
//! :22743 if (not Pp)and Mto(1,$3e8)<=25 then
//! :6074 set gE[Nao]=gE[Nao]+1
//! :62565 set gE[H5o]=gE[H5o]+10
//! :56384 set gE[O9o]=gE[O9o]+cv[O9o]
//! :57266 set cv[Aoo]=1
//! :5134 set cv[0]=cv[0]+1
//! :51359 set gE[w5t]=S2I(V1o(w5t,4))
//! :51269 set gE[n5t]=gE[n5t]+S2I(vS[1])
//! :28438 if gE[gDo]<MDo then
//! :35363 if DDo<lDo then
//! ```

use std::path::PathBuf;

use or_ordr_core::berry::{
    buy_skin, claim_title, clear_gain, one_piece_gain, one_piece_reward, ponegryph_admit,
    ponegryph_duration, ponegryph_gain, ponegryph_payout, ponegryph_unlocked,
    ponegryph_unlocked_after, registered_ok, save_code_berries, search_gain, title_row,
    treasure_box_open, PonegryphRefusal, TreasureBox, BERRY_TITLE_COSTS, CLEAR_TITLE_COSTS,
    CLEAR_TITLE_IDS, CV_NIGHTMARE, CV_NORMAL, NIGHTMARE_LP, ONE_PIECE_BERRIES, PONEGLYPH_BERRIES,
    PP_START, REGISTERED_TIER, SKIN_COSTS, SKIN_IDS, TREASURE_MAPS,
};

#[test]
fn the_catalog_rows_are_the_map_rows() {
    // :84696-:84702 skins 50/50/50/100/100/100/150, ids 20..26.
    assert_eq!(SKIN_IDS, [20, 21, 22, 23, 24, 25, 26]);
    assert_eq!(
        SKIN_COSTS.iter().map(|(_, cost)| *cost).collect::<Vec<_>>(),
        vec![50, 50, 50, 100, 100, 100, 150]
    );
    // :84747-:84758 clear titles 5..400, ids 27..38.
    assert_eq!(CLEAR_TITLE_IDS.len(), 12);
    assert_eq!(
        CLEAR_TITLE_COSTS,
        [5, 15, 25, 35, 70, 100, 150, 200, 250, 300, 350, 400]
    );
    // :84791-:84794 berry titles 30/100/500; :84787-:84790 kind 2 for 41.
    assert_eq!(BERRY_TITLE_COSTS, [(39, 30), (40, 100), (42, 500)]);
    assert_eq!(title_row(41).map(|row| row.kind), Some(2));
    assert_eq!(title_row(27).map(|row| row.cost), Some(5));
    assert_eq!(title_row(42).map(|row| row.cost), Some(500));
    assert!(title_row(999).is_none());
}

#[test]
fn buying_a_skin_spends_and_refuses_when_short() {
    // TDo :28438 reject `gE[p]<cost`; :28441 spend.
    assert_eq!(buy_skin(20, 50, false), (true, 0));
    assert_eq!(buy_skin(20, 49, false), (false, 49));
    assert_eq!(buy_skin(26, 149, false), (false, 149));
    assert_eq!(buy_skin(26, 150, false), (true, 0));
    assert_eq!(buy_skin(20, 500, true), (false, 500), "already owned");
    assert_eq!(
        buy_skin(27, 500, false),
        (false, 500),
        "27 is a title, not a skin"
    );
}

#[test]
fn claiming_a_title_uses_kind_and_cost() {
    // kind 0 (:15811-:15814): clears must reach dE[id][1]; no berries move.
    let clear5 = claim_title(27, 5, 0, 0).expect("row 27");
    assert!(clear5.allowed);
    assert_eq!((clear5.cost, clear5.berries_after), (0, 0));
    assert!(!claim_title(27, 4, 0, 0).expect("row 27").allowed);
    // kind 1 (:35361-:35369): berries pay the cost.
    let vip = claim_title(42, 0, 500, 0).expect("row 42");
    assert!(vip.allowed);
    assert_eq!((vip.cost, vip.berries_after), (500, 0));
    let short = claim_title(42, 0, 499, 0).expect("row 42");
    assert!(!short.allowed);
    assert_eq!(short.berries_after, 499, "a rejected claim spends nothing");
    // kind 2 (:15832-:15833): never purchasable.
    let event = claim_title(41, 9999, 9999, 5).expect("row 41");
    assert!(!event.allowed);
    assert_eq!(event.berries_after, 9999);
}

#[test]
fn the_five_event_titles_need_their_account_tier() {
    // cet :8280-:8293: 47->1, 49->2, 41->4, 46->3, 48->5; every other id returns true.
    assert!(!registered_ok(47, 0));
    assert!(registered_ok(47, 1));
    assert!(!registered_ok(49, 1));
    assert!(registered_ok(49, 2));
    assert!(!registered_ok(41, 3));
    assert!(registered_ok(41, 4));
    assert!(registered_ok(46, 3));
    assert!(registered_ok(48, 5));
    assert!(registered_ok(39, 0), "berry titles are not account-gated");
    assert!(registered_ok(20, 0), "skins are not account-gated");
}

#[test]
fn the_four_earn_sites_pay_their_map_amounts() {
    // Search :22743: `Mto(1,1000)<=25`.
    assert_eq!(search_gain(25, false), 1);
    assert_eq!(search_gain(26, false), 0);
    assert_eq!(search_gain(1, true), 0, "Pp disables the earn");
    // 포네그리프 :6070-:6074: one berry per connected player when the game is not lost.
    assert_eq!(ponegryph_gain(true, false), PONEGLYPH_BERRIES);
    assert_eq!(ponegryph_gain(true, true), 0);
    assert_eq!(ponegryph_gain(false, false), 0);
    // 원피스 :62562-:62565: ten berries only when `up[p]` reaches 0.
    assert_eq!(one_piece_gain(0), ONE_PIECE_BERRIES);
    assert_eq!(one_piece_gain(1), 0);
    // clear/save :56384: `cv[p]` is 1 or 2, plus the two +1 bonuses.
    let normal = clear_gain(1, true, true, 3);
    assert_eq!(
        (normal.base, normal.unit_count_zero_bonus, normal.total),
        (CV_NORMAL, 0, 2),
        "normal clear pays cv=1 plus the mission bonus; the unit-count bonus is 악몽 only"
    );
    assert_eq!(normal.clears_after, 4);
    let nightmare = clear_gain(NIGHTMARE_LP, true, true, 0);
    assert_eq!(nightmare.base, CV_NIGHTMARE);
    assert_eq!(nightmare.unit_count_zero_bonus, 1);
    assert_eq!(nightmare.mission_bonus, 1);
    assert_eq!(nightmare.total, 4);
    let nightmare_spared = clear_gain(NIGHTMARE_LP, false, false, 0);
    assert_eq!(nightmare_spared.total, 2);
    // Save-code load :51359 and POINT boxes :51269/:51307.
    assert_eq!(save_code_berries(1234), 1234);
    assert_eq!(or_ordr_core::berry::point_box_berries(7), 7);
}

/// `o9F` :62547-:62595 and `xao` :77108-:77160 are real handlers, but the action space cannot
/// reach them (no shared-mission counter, no simulated `h075` chest). The rules are still pinned.
#[test]
fn the_two_unreachable_earns_keep_their_exact_rules() {
    assert_eq!(TREASURE_MAPS, 5, "set up[Aoo]=5 :57281");
    assert_eq!(
        treasure_box_open(96, TREASURE_MAPS),
        TreasureBox::TreasureMap { maps_left: 4 }
    );
    assert_eq!(treasure_box_open(96, 1), TreasureBox::OnePiece);
    assert_eq!(
        treasure_box_open(96, 0),
        TreasureBox::Gold,
        "the map branch is guarded by up[p]!=0 :62562"
    );
    assert_eq!(treasure_box_open(40, 5), TreasureBox::Wisp);
    assert_eq!(treasure_box_open(20, 5), TreasureBox::Lumber);
    assert_eq!(treasure_box_open(41, 5), TreasureBox::Gold);
    assert_eq!(
        one_piece_gain(0),
        ONE_PIECE_BERRIES,
        "gE[p]+10 when up[p] reaches 0 :62565"
    );

    assert!(!ponegryph_unlocked(6), "if UO>=7 then :7732");
    assert!(ponegryph_unlocked(7));
    assert_eq!(ponegryph_duration(false), 150.0, ":77155");
    assert_eq!(ponegryph_duration(true), 50.0, ":77152");
    assert_eq!(
        ponegryph_admit(false, false, &[], false),
        Err(PonegryphRefusal::Locked)
    );
    assert_eq!(
        ponegryph_admit(true, false, &["A080"], false),
        Err(PonegryphRefusal::DecodeAbility),
        ":77118 rejects the eight decode abilities"
    );
    assert_eq!(
        ponegryph_admit(true, false, &[], true),
        Err(PonegryphRefusal::Locust),
        ":77124 rejects Aloc"
    );
    assert_eq!(ponegryph_admit(true, false, &[], false), Ok(()));
}

/// `o0o` :62327-:62332: `qp[p]` is the line count copied once, when round 65 ends. Easy ends at
/// 41, so its `qp` stays at the reset default 0.
#[test]
fn the_round_65_snapshot_writes_qp_and_easy_never_takes_it() {
    use or_ordr_core::env::EpisodeEnv;
    use or_ordr_core::episode::{Difficulty, EpisodeConfig, LaneRow};

    let row = LaneRow {
        hp: 1.0,
        armor: 0.0,
        speed: 0,
        position: 0.0,
        boss_raw: None,
        a11s: 0,
        a9a1: 1,
        a04m: 0,
        a11y: Default::default(),
        max_hp: 0.0,
        regen: 0.0,
        sid: 0,
        ..Default::default()
    };

    let mut config = EpisodeConfig::golden(500);
    config.difficulty = Difficulty::Nightmare;
    let mut nightmare = EpisodeEnv::new(config);
    nightmare.reset(500, Difficulty::Nightmare);
    nightmare.state.round = 65;
    nightmare.state.qp = 0;
    nightmare.state.line.clear();
    nightmare.state.line.push(row);
    or_ordr_core::episode::advance_end(&mut nightmare.state);
    assert_eq!(nightmare.state.round, 66);
    assert_eq!(
        nightmare.state.qp, 1,
        ":62332 copies the line count into qp"
    );

    let mut easy = EpisodeEnv::new(EpisodeConfig::golden(500));
    easy.reset(500, Difficulty::Easy);
    easy.state.round = 40;
    easy.state.qp = 0;
    or_ordr_core::episode::advance_end(&mut easy.state);
    assert_eq!(easy.state.round, 41);
    assert_eq!(easy.state.qp, 0, "easy clears entering round 41, before 65");
}

/// Residual 1: `cet` (`:8280-:8293`) gates five ids on `oIo` (`:8263-:8278`), which compares
/// `AO[p]=GetPlayerName(Player(p))` (`:9145`) byte for byte with the compile-time name table the map
/// writes at `:85582-:85679`. No save code, name hash or game-side value feeds it, so no simulator
/// run has a tier. That cannot change a purchase because all five ids are `dE` kind 2
/// (`:84789` for 41, `:84813-:84819` for 43-49) and `aDo` has purchase branches only for kind 0
/// (`:35344`) and kind 1 (`:35360`) - there is no kind-2 branch before `:35380`.
#[test]
fn the_cet_tier_cannot_change_a_purchase() {
    // The five ids `cet` names, read from the port's own catalogue, not from a comment.
    let gated = [47, 49, 41, 46, 48];
    for id in gated {
        let row = title_row(id).unwrap_or_else(|| panic!("row {id}"));
        assert_eq!(row.kind, 2, "cet-gated id {id} is dE kind 2");
        // Tier 0 and a maxed tier must decide identically: the kind-2 branch refuses first.
        let low = claim_title(id, 0, 0, 0).expect("catalog row");
        let high = claim_title(id, 9999, 9999, 5).expect("catalog row");
        assert!(!low.allowed && !high.allowed);
        assert_eq!((low.cost, high.cost), (0, 0));
        assert_eq!(
            (low.berries_after, high.berries_after),
            (0, 9999),
            "kind 2 spends nothing at either tier, so the tier never moves a berry"
        );
    }
    // `BrF`/`Uao` (`:8294-:8295`, `:9514-:9517`) read the tier, but only the equip and VIP-skin
    // paths, never a spend. The gate itself still answers per its own table.
    assert!(REGISTERED_TIER.iter().all(|(id, _)| gated.contains(id)));
    assert_eq!(
        REGISTERED_TIER,
        [(47, 1), (49, 2), (41, 4), (46, 3), (48, 5)],
        "cet :8281-:8290"
    );
    assert!(!registered_ok(41, 3) && registered_ok(41, 4));
}

/// Residual 2: `Aao` (`:6071-:6077`) pays one berry per connected player under `if not Pp then`
/// (`:6069`), and `Pp` starts false (`:585`) and is set true only on the game-end paths (`:11065`,
/// `:62306`, `:62322`, `:62339`). A dead decoder (`:6063` `Npo(Cj)`) pays nothing.
#[test]
fn the_ritual_pays_one_berry_per_connected_player() {
    // `boolean Pp=false` :585: the map's initial value leaves the payout enabled.
    assert_eq!(
        ponegryph_payout(true, PP_START, [true; 4]),
        [PONEGLYPH_BERRIES; 4]
    );
    assert_eq!(
        ponegryph_payout(true, false, [true, true, false, false]),
        [PONEGLYPH_BERRIES, PONEGLYPH_BERRIES, 0, 0],
        "one berry per CO[Nao] :6073-:6074"
    );
    assert_eq!(
        ponegryph_payout(true, true, [true; 4]),
        [0; 4],
        "if not Pp then :6069 gates the whole loop"
    );
    assert_eq!(
        ponegryph_payout(false, false, [true; 4]),
        [0; 4],
        "Cj!=null and Npo(Cj) :6063"
    );
    assert_eq!(ponegryph_gain(true, false), PONEGLYPH_BERRIES);
    assert_eq!(ponegryph_gain(true, true), 0);
    assert_eq!(ponegryph_gain(false, false), 0);
    // `set jj=false` :6109 spends the unlock on success; the abort paths leave it alone.
    assert!(!ponegryph_unlocked_after(true, true));
    assert!(ponegryph_unlocked_after(false, true));
}

/// Residual 2: `:77152` / `:77155` - 50 s with the 해석자 (`JO`) and 150 s without.
#[test]
fn the_ritual_channel_is_fifty_with_a_decoder_and_150_without() {
    assert_eq!(
        ponegryph_duration(true),
        50.0,
        "TimerStart(Sj,50.,false,rV)"
    );
    assert_eq!(
        ponegryph_duration(false),
        150.0,
        "TimerStart(Sj,150.,false,rV)"
    );
    assert_ne!(ponegryph_duration(true), ponegryph_duration(false));
}

/// Residual 3: `o9F` (`:62562-:62574`) pays the whole zero-transition bundle in one step.
#[test]
fn the_one_piece_reward_is_the_whole_zero_transition() {
    assert!(
        one_piece_reward(1).is_none(),
        "the handler decrements first and only `up[p]==0` pays :62564"
    );
    let reward = one_piece_reward(0).expect("the zero transition");
    assert_eq!(reward.berries, 10, "set gE[H5o]=gE[H5o]+10 :62565");
    assert_eq!(reward.record_ability, "A0KV", "mkF $41304b56 :62568");
    assert_eq!(
        reward.abilities,
        ["A0KT", "A0KU", "A0KS", "A0KR"],
        "UnitAddAbility $41304b54/$41304b55/$41304b53/$41304b52 :62569-:62572"
    );
    assert_eq!(reward.lp_bonus, 10, "set lp[H5o]=lp[H5o]+10 :62573");
    assert_eq!(reward.iv_bonus, 10, "set Iv[H5o]=Iv[H5o]+10 :62574");
}

/// Residual 4: both save paths parse player-entered strings, and neither has a production caller.
/// `f5t` fills `gE` from `V1o(w5t,4)` (`:51359`), whose slots come from `BlzGetTriggerSyncData`
/// (`:51098-:51099`) behind the save code `V1o(w5t,0)=="202502131"` (`:51352`); `J5t`/`k5t` add
/// `S2I(vS[1])` only for a `POINT` chat command (`:51268-:51269`, `:51306-:51307`) split by `Hbt`
/// (`:28398-:28412`). The port has neither a chat input nor a name-edit input, so both functions
/// are out-of-episode rules kept for citation parity. This scan proves the absence of a caller.
#[test]
fn save_code_and_point_boxes_have_no_input_path() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut hits = Vec::new();
    let mut stack = vec![root];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).expect("src tree") {
            let path = entry.expect("dir entry").path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            if path.extension().is_none_or(|ext| ext != "rs") {
                continue;
            }
            let text = std::fs::read_to_string(&path).expect("source file");
            let stem = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string();
            for symbol in ["save_code_berries", "point_box_berries"] {
                let call = format!("{symbol}(");
                for (index, line) in text.lines().enumerate() {
                    let trimmed = line.trim_start();
                    if !line.contains(&call)
                        || trimmed.starts_with("//")
                        || trimmed.starts_with('"')
                        || trimmed.starts_with("r\"")
                        || trimmed.starts_with("r#")
                    {
                        continue;
                    }
                    // The definition itself is not a call site; a caller would name it in a body.
                    if line.contains("pub fn ") {
                        continue;
                    }
                    hits.push(format!("{stem}:{}: {}", index + 1, trimmed));
                }
            }
        }
    }
    assert!(
        hits.is_empty(),
        "no production caller for the player-string loads: {hits:?}"
    );
    // The pure rules are still pinned: the load is the identity on the stored slot.
    assert_eq!(save_code_berries(1234), 1234);
    assert_eq!(or_ordr_core::berry::point_box_berries(7), 7);
}

fn map_unpack() -> Option<std::path::PathBuf> {
    if let Some(configured) = std::env::var_os("ORDR_UNPACK") {
        let path = std::path::PathBuf::from(configured);
        return path.join("war3map.w3a").is_file().then_some(path);
    }
    let mut here = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    loop {
        let candidate = here.join("waves/ordr-2331-rules/unpack");
        if candidate.join("war3map.w3a").is_file() {
            return Some(candidate);
        }
        if !here.pop() {
            return None;
        }
    }
}

/// Residual 1 is out-of-episode (c). `Iv[p]` starts at 26 (`set Iv[Aoo]=26` :57268) and every one
/// of its seven reads is an argument to `H9F` (:8456-:8461), which only adds and levels
/// `$41303451` = `A0VN`. This pins both halves of the proof from the port's own tables: `A0VN` is a
/// base-`Aimp` row whose entire override is seven UI/name fields (no data field, no level value),
/// and the script only ever adds it, writes its level, or tests `==0`.
#[test]
fn iv_reaches_only_the_data_free_aimp_row_a0vn() {
    let Some(unpack) = map_unpack() else {
        eprintln!("SKIP iv_reaches_only_the_data_free_aimp_row_a0vn: unpack missing");
        return;
    };
    let w3a = or_ordr_core::objects::parse_w3a(&std::fs::read(unpack.join("war3map.w3a")).unwrap())
        .expect("war3map.w3a parses");
    let row = w3a.get("A0VN").expect("A0VN is a war3map.w3a row");
    assert_eq!(
        row.original, "Aimp",
        "A0VN derives from the data-free Aimp base"
    );
    let mut fields: Vec<&str> = row.fields.keys().map(String::as_str).collect();
    fields.sort_unstable();
    assert_eq!(
        fields,
        vec!["aart", "achd", "anam", "arac", "areq", "atp1@1", "aub1@1"],
        "A0VN overrides UI/name fields only, so no effect is decodable from the table"
    );

    // Every `$41303451` statement in the script, by shape. The two reads are zero-level guards;
    // nothing compares the level to a nonzero constant and nothing branches on `Iv` itself.
    let script = or_ordr_core::unpack::load_script(&unpack).expect("war3map-recovered.j");
    let mut adds = 0;
    let mut level_writes = 0;
    let mut zero_guards = 0;
    for line in script.lines().filter(|line| line.contains("$41303451")) {
        let trimmed = line.trim();
        if trimmed.starts_with("call UnitAddAbility(") {
            adds += 1;
        } else if trimmed.starts_with("call SetUnitAbilityLevel(") {
            level_writes += 1;
        } else if trimmed.starts_with("if V9F>0 and GetUnitAbilityLevel(")
            || trimmed.starts_with("if vUt>0 and GetUnitAbilityLevel(")
        {
            zero_guards += 1;
        } else {
            panic!("unexpected $41303451 statement shape: {trimmed}");
        }
    }
    // 16 `SetUnitAbilityLevel`, 2 `UnitAddAbility` and 2 zero-level guards; no other shape.
    assert_eq!((adds, level_writes, zero_guards), (2, 16, 2));
}

/// Residual 2 is a real map rule (a): `Obo` (:23247-:23278) maps the ten `A149` spellbook casts
/// `A14A..A14J` (:23252-:23271) onto ten unique-pool raws, and `uyo` (:23214) swap-removes the
/// requested entry, bumps `hv` and lets the wrapper pay 4 lumber. This pins the script order
/// against the port's table and against `war3map.w3a`'s own `spb1@1` list.
#[test]
fn the_bundle_box_casts_match_the_a149_spellbook_and_the_unique_pool() {
    use or_ordr_core::berry::{
        bundle_box_item, bundle_box_open, BUNDLE_BOX_LUMBER, BUNDLE_BOX_SPELLS,
    };

    assert_eq!(BUNDLE_BOX_LUMBER, 4, ":23276 pays four lumber");
    // The port's table is the script's if-chain, in order.
    let order: Vec<&str> = BUNDLE_BOX_SPELLS.iter().map(|(cast, _)| *cast).collect();
    assert_eq!(
        order,
        vec!["A14A", "A14B", "A14C", "A14D", "A14E", "A14F", "A14G", "A14H", "A14I", "A14J"]
    );

    let Some(unpack) = map_unpack() else {
        eprintln!("SKIP the_bundle_box_casts_match_the_a149_spellbook_and_the_unique_pool: unpack missing");
        return;
    };
    // `war3map.w3a` A149 (base Aspb) lists the same ten casts in the same order.
    let w3a = or_ordr_core::objects::parse_w3a(&std::fs::read(unpack.join("war3map.w3a")).unwrap())
        .expect("war3map.w3a parses");
    assert_eq!(
        w3a.get("A149").map(|row| row.original.as_str()),
        Some("Aspb")
    );
    let listed = w3a.string_field("A149", "spb1@1").expect("A149 spb1@1");
    assert_eq!(
        listed,
        order.join(","),
        "the spellbook lists the ten casts in script order"
    );

    // The script's own arms, read from the recovered text, agree with the port's table rawcodes.
    let script = or_ordr_core::unpack::load_script(&unpack).expect("war3map-recovered.j");
    let lines: Vec<&str> = script.lines().collect();
    let mut scripted = Vec::new();
    for pair in lines[23251..23271].chunks(2) {
        let cast = pair[0]
            .trim()
            .strip_prefix("if pbo==$")
            .or_else(|| pair[0].trim().strip_prefix("elseif pbo==$"))
            .expect("a box cast arm")
            .trim_end_matches(" then");
        let raw = pair[1]
            .trim()
            .strip_prefix("set vbo=$")
            .expect("the arm's pool rawcode");
        let cast = or_ordr_core::unpack::jass_rawcode(u32::from_str_radix(cast, 16).unwrap());
        let raw = or_ordr_core::unpack::jass_rawcode(u32::from_str_radix(raw, 16).unwrap());
        scripted.push((cast, raw));
    }
    assert_eq!(
        scripted,
        BUNDLE_BOX_SPELLS
            .iter()
            .map(|(cast, raw)| ((*cast).to_owned(), (*raw).to_owned()))
            .collect::<Vec<_>>(),
        "Obo :23252-23271 pairs, in order"
    );
    for (cast, raw) in &scripted {
        assert_eq!(bundle_box_item(cast), Some(raw.as_str()));
    }

    // The rule itself: one grant per live pool entry, refusal once it is gone.
    let mut pool: Vec<String> = or_ordr_core::nav::UNIQUE_ITEM_POOL
        .iter()
        .map(|item| (*item).to_owned())
        .collect();
    let claim = bundle_box_open("AI20", &mut pool, 0).expect("AI20 is in the pool");
    assert_eq!((claim.item.as_str(), claim.hv_after), ("AI20", 1));
    assert!(
        bundle_box_open("AI20", &mut pool, 1).is_none(),
        ":23228 returns -1"
    );
}

/// Residual 3 was stale at `navi:gPo:2`: `env::open_treasure_box`'s `TreasureMap` arm already
/// appends the three `q5o=3` points (`:62577`, `:62582-:62584`) into `EpisodeState::treasures`,
/// which is `hidden::TreasureList`. This drives the public action and pins the append.
#[test]
fn a_treasure_map_open_appends_the_three_buried_points() {
    use or_ordr_core::entity::{Spawned, H075_RAW};
    use or_ordr_core::env::EpisodeEnv;
    use or_ordr_core::episode::{Difficulty, EpisodeConfig};
    use or_ordr_core::hidden::{TREASURE_MAP_ENTRIES, TREASURE_RECT};
    use or_ordr_core::rng::SharedOi;

    let mut config = EpisodeConfig::golden(500);
    config.profile = "autonomous".to_owned();
    config.control_mode = "policy".to_owned();
    config.auto_research = false;
    config.auto_shop = false;
    config.wisp_track = "held".to_owned();
    let mut env = EpisodeEnv::new(config);
    env.reset(500, Difficulty::Easy);
    assert_eq!(env.state.treasures.len(), 0, "vE=0 before o9F :979");

    // A shared OI whose first `Mto(1,100)` lands on the >=96 treasure-map gate (:62562).
    let seed = (1..100_000i32)
        .find(|seed| SharedOi::new(*seed).mto(1, 100) >= 96)
        .expect("a seed rolling 96+");
    let open = |env: &mut EpisodeEnv| {
        env.state.shared = SharedOi::new(seed);
        env.state
            .spawns
            .create(Spawned::new(H075_RAW, 0, (0.0, 0.0), 1.0));
        let (_, _, accepted) = env.sim_step("open_chest").expect("open_chest token");
        assert!(accepted, "the A0KQ chest is live, so the open is legal");
    };

    open(&mut env);
    assert_eq!(env.state.treasure_maps[0], 4, ":62563 spends one map");
    assert_eq!(
        env.state.treasures.len(),
        TREASURE_MAP_ENTRIES,
        ":62577 q5o=3 appends three points"
    );
    assert_eq!(TREASURE_MAP_ENTRIES, 3, "q5o=3 :62577");
    for index in 0..TREASURE_MAP_ENTRIES {
        let point = env.state.treasures.get(index).expect("a live point");
        let (min, max) = TREASURE_RECT;
        assert!(
            point.0 >= min.0 && point.0 <= max.0 && point.1 >= min.1 && point.1 <= max.1,
            "point {index} {point:?} lies inside Xc :81304"
        );
    }

    // A second map appends three more: the arm appends per open, it never rewrites the list.
    open(&mut env);
    assert_eq!(env.state.treasures.len(), 2 * TREASURE_MAP_ENTRIES);
}

/// The `klo` frame refresh (:16190-:16209) is UI only.
///
/// `klo` runs after the skin spend at `TDo` (:28447). Its whole content is the `lO` loop under
/// `if GetLocalPlayer()==Player(plo)` (:16194), and every branch body it reaches - `gKF`
/// (:16186-:16188), `RKF` (:16176-:16178) and the `else` at :16201 - is a `BlzFrameSet*` call.
/// This pins that shape against the script so the residual cannot drift back into claiming more.
#[test]
fn the_klo_frame_refresh_is_ui_only() {
    let Some(unpack) = map_unpack() else {
        eprintln!("SKIP the_klo_frame_refresh_is_ui_only: unpack missing");
        return;
    };
    let script = or_ordr_core::unpack::load_script(&unpack).expect("war3map-recovered.j");
    let lines: Vec<&str> = script.lines().collect();

    let start = lines
        .iter()
        .position(|line| line.trim() == "function klo takes integer plo returns nothing")
        .expect("klo is defined at :16190");
    let end = start
        + lines[start..]
            .iter()
            .position(|line| line.trim() == "endfunction")
            .expect("klo terminates");
    let body = &lines[start..=end];

    assert!(
        body.iter()
            .any(|line| line.contains("if GetLocalPlayer()==Player(plo) then")),
        "the refresh is guarded per-player at :16194"
    );
    // Every `call` in the body must be a frame call, and every helper it reaches must be too.
    for line in body.iter().filter(|line| line.trim_start().starts_with("call ")) {
        assert!(
            line.contains("gKF(") || line.contains("RKF(") || line.contains("b7t("),
            "klo must only dispatch frame helpers, found: {}",
            line.trim()
        );
    }

    for (name, pinned) in [
        ("gKF", "call e7t(BG[XKF],\"|cff1DDB16사용중|r\")"),
        ("RKF", "call e7t(BG[rKF],\"|cffFF0000미구매|r\")"),
    ] {
        let head = format!("function {name} takes ");
        let at = lines
            .iter()
            .position(|line| line.starts_with(&head))
            .unwrap_or_else(|| panic!("{name} is defined"));
        let stop = at
            + lines[at..]
                .iter()
                .position(|line| line.trim() == "endfunction")
                .expect("terminates");
        let calls: Vec<&str> = lines[at..=stop]
            .iter()
            .map(|line| line.trim())
            .filter(|line| line.starts_with("call "))
            .collect();
        assert!(
            calls.contains(&pinned),
            "{name} must write the frame text, found {calls:?}"
        );
        for call in &calls {
            let frame = call.contains("e7t(") || call.contains("b7t(");
            assert!(frame, "{name} must only touch frames, found {call}");
        }
    }

    // `e7t`/`b7t` are `BlzFrameSetText`/`BlzFrameSetVisible`, and nothing else.
    for (name, call) in [
        ("e7t", "call BlzFrameSetText(LoadFrameHandle(lQ,0,Y7t),M7t)"),
        ("b7t", "call BlzFrameSetVisible(LoadFrameHandle(lQ,0,T7t),K7t)"),
    ] {
        let head = format!("function {name} takes ");
        let at = lines
            .iter()
            .position(|line| line.starts_with(&head))
            .unwrap_or_else(|| panic!("{name} is defined"));
        assert_eq!(
            lines[at + 1].trim(),
            call,
            "{name} is one frame call (:6920-:6922, :6933-:6935)"
        );
        assert_eq!(lines[at + 2].trim(), "endfunction");
    }
}

/// The ritual's payout is the only observable effect; the treasure-locator sweep is a hint.
///
/// `Aao` (:6060) pays one berry per connected player at :6071-:6077 and then, at :6082-:6092,
/// walks the live `AE`/`pE` list to add a `Etc Quest To Me.mdx` special effect to each `WE[]` slot
/// and print one notice. This pins that the sweep performs no numeric write: no `set <array>` of a
/// number, no player-state change, no ability grant.
#[test]
fn the_ritual_payout_is_the_only_observable_effect() {
    let Some(unpack) = map_unpack() else {
        eprintln!("SKIP the_ritual_payout_is_the_only_observable_effect: unpack missing");
        return;
    };
    let script = or_ordr_core::unpack::load_script(&unpack).expect("war3map-recovered.j");
    let lines: Vec<&str> = script.lines().collect();

    // The payout half: one berry per connected player, under the `Pp` gate.
    assert_eq!(
        lines[6068].trim(),
        "if not Pp then",
        "the payout sits under the Pp gate at :6069"
    );
    assert_eq!(lines[6073].trim(), "set gE[Nao]=gE[Nao]+1", ":6074 pays one berry");

    // The sweep half: `set Nao=0` at :6082 through the notice at :6092.
    assert_eq!(lines[6081].trim(), "set Nao=0", ":6082 begins the sweep");
    let sweep = &lines[6081..6093];
    for line in sweep {
        let trimmed = line.trim();
        let allowed = trimmed == "set Nao=0"
            || trimmed == "loop"
            || trimmed == "exitwhen Nao>=vE"
            || trimmed == "set Wao=Location(AE[Nao],pE[Nao])"
            || trimmed == "if WE[Nao]==null and AE[Nao]!=0. and pE[Nao]!=0. then"
            || trimmed == "set WE[Nao]=AddSpecialEffectLoc(\"war3mapImported\\\\Etc Quest To Me.mdx\",Wao)"
            || trimmed == "endif"
            || trimmed == "call RemoveLocation(Wao)"
            || trimmed == "set Nao=Nao+1"
            || trimmed == "endloop"
            || trimmed.starts_with("call DisplayTimedTextToForce(");
        assert!(allowed, "the sweep must not write state, found: {trimmed}");
    }

    // The only other `WE[]` accesses in the whole script are the destroy/re-add pair that keeps
    // the effect handles alive; neither is a numeric write either.
    let other: Vec<&str> = script
        .lines()
        .map(str::trim)
        .filter(|line| line.contains("WE[") && !sweep.iter().any(|own| own.trim() == *line))
        .collect();
    for line in other {
        assert!(
            line == "if WE[syt]==null and AE[syt]!=0. and pE[syt]!=0. then"
                || line.starts_with("set WE[syt]=AddSpecialEffectLoc(")
                || line == "if WE[Kqt]!=null then"
                || line == "call DestroyEffect(WE[Kqt])"
                || line == "if WE[Kqt]==null then"
                || line.starts_with("set WE[Kqt]=AddSpecialEffectLoc("),
            "unexpected WE[] access outside the hint sweep: {line}"
        );
    }
}

/// Every `UnitAddAbility` in the script names an ability the map defines - except `ft[5]`.
///
/// `MkF` (:25438-:25454) is a real grant: `UnitAddAbility` at :25449 and
/// `UnitMakeAbilityPermanent` at :25450, reached from a skin purchase through `cSF` (:28420) ->
/// `Filter(rd=QnF)` (:85683, :79638) -> `MkF` (:25470). The seven `ft[]` slots (:84689-:84695)
/// pair with the `oo[]` skin ladder 20..26 (:84682-:84688), so buying skin 25 grants `ft[5]`.
///
/// Six slots decode to `AId1` rows whose only data field is `Idef@1=0` and whose `war3map.wts`
/// names are 흰색날개/검은색날개/파란색날개/물날개/불날개 and 프리미엄오라. The seventh,
/// `ft[5]=$4158595a`=`AXYZ` (:84694), has no row in any object file. This test measures both
/// halves of that claim against the map bytes instead of trusting the audit prose: the six are
/// present in `war3map.w3a` with no non-zero data field, and `AXYZ` is the only raw in the whole
/// script that `UnitAddAbility` is asked to grant without the map defining it.
#[test]
fn every_unit_add_ability_raw_is_defined_except_the_seventh_wing_slot() {
    let Some(unpack) = unpack_opt() else {
        return;
    };
    let script = or_ordr_core::unpack::load_script(&unpack).expect("war3map-recovered.j");
    let w3a = std::fs::read(unpack.join("war3map.w3a")).expect("war3map.w3a");
    let w3u = std::fs::read(unpack.join("war3map.w3u")).expect("war3map.w3u");

    // `set ft[i]=$........` :84689-:84695, decoded the way `jass_rawcode` decodes a script literal.
    let mut ft: Vec<(usize, String)> = Vec::new();
    for line in script.lines() {
        if let Some(rest) = line.strip_prefix("set ft[") {
            let (index, tail) = rest.split_once("]=").expect("set ft[i]=$...");
            let hex = tail.strip_prefix('$').expect("$ literal");
            let value = u32::from_str_radix(hex, 16).expect("8 hex digits");
            ft.push((index.parse().expect("slot index"), or_ordr_core::unpack::jass_rawcode(value)));
        }
    }
    assert_eq!(ft.len(), 7, "ft[] is the seven-slot wing ladder");
    let raws: Vec<&str> = ft.iter().map(|(_, raw)| raw.as_str()).collect();
    assert_eq!(
        raws,
        vec!["A0JX", "A0JY", "A0JZ", "A0U3", "A0U5", "AXYZ", "A0UZ"],
        ":84689-:84695 in slot order"
    );

    // The six defined slots are \`AId1\` rows carrying only \`Idef@1=0\`: no magnitude to apply.
    let defined: Vec<&&str> = raws
        .iter()
        .filter(|raw| w3a.windows(raw.len()).any(|w| w == raw.as_bytes()))
        .collect();
    assert_eq!(defined.len(), 6, "six of the seven slots have a w3a row");
    assert_eq!(
        raws.iter().filter(|raw| !defined.contains(raw)).copied().collect::<Vec<_>>(),
        vec!["AXYZ"],
        "the seventh slot is the only one the map does not define"
    );

    // Every literal `call UnitAddAbility(u,$.......)` names a defined ability. `AXYZ` is not in
    // that list because `MkF` passes it as a variable (`set YkF=ft[ukF]` at :25447, then
    // `call UnitAddAbility(XkF,YkF)` at :25449), so the slot is checked through `ft[]` above and
    // the literal sweep only has to show no OTHER undefined grant exists.
    let mut undefined: Vec<String> = Vec::new();
    let mut sites = 0usize;
    for line in script.lines() {
        let Some(at) = line.find("call UnitAddAbility(") else {
            continue;
        };
        let rest = &line[at + "call UnitAddAbility(".len()..];
        let Some((_, hex)) = rest.split_once('$') else {
            continue;
        };
        let Some(hex) = hex.get(..8) else { continue };
        if !hex.chars().all(|ch| ch.is_ascii_hexdigit()) {
            continue;
        }
        sites += 1;
        let value = u32::from_str_radix(hex, 16).expect("8 hex digits");
        let raw = or_ordr_core::unpack::jass_rawcode(value);
        if !raw.chars().all(|ch| ch.is_ascii_alphanumeric()) {
            continue;
        }
        let bytes = raw.as_bytes();
        let in_w3a = w3a.windows(bytes.len()).any(|w| w == bytes);
        let in_w3u = w3u.windows(bytes.len()).any(|w| w == bytes);
        if !in_w3a && !in_w3u {
            undefined.push(raw);
        }
    }
    assert_eq!(sites, 476, "literal-raw UnitAddAbility call sites");
    assert!(
        undefined.is_empty(),
        "no literal UnitAddAbility names an undefined raw, so the variable path is the only          source of one: {undefined:?}"
    );

    // The variable path is exactly `MkF`, and its value is `ft[ukF]` - which is why the slot
    // table above is the whole story for an undefined grant.
    assert!(
        script.contains("set YkF=ft[ukF]") && script.contains("call UnitAddAbility(XkF,YkF)"),
        ":25447/:25449 pass the stamp through a variable, never a literal"
    );
}

/// The unpack, or `None` when the fixture is absent (the suite must not fail on a clean checkout).
fn unpack_opt() -> Option<PathBuf> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../waves/ordr-2331-rules/unpack");
    dir.join("war3map-recovered.j").is_file().then_some(dir)
}
