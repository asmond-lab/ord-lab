//! 베리 (`gE[p]`) currency: the four earn sites and both player-choice spend surfaces.
//!
//! `gE` is an integer array the script never initialises (default 0), cited in
//! `ordr/berry.py`:
//!
//! ```text
//! :22743 if (not Pp)and Mto(1,$3e8)<=25 then
//! :22744 set gE[fOF]=gE[fOF]+1
//! :6070 call DisplayTimedTextToForce(bj_FORCE_ALL_PLAYERS,10.,"|cffff8200보상|r : |cff00d9ff1 베리|r 획득!")
//! :6074 set gE[Nao]=gE[Nao]+1
//! :62562 elseif B5o>=96 and up[H5o]!=0 then
//! :62564 if up[H5o]==0 then
//! :62565 set gE[H5o]=gE[H5o]+10
//! :56384 set gE[O9o]=gE[O9o]+cv[O9o]
//! :56385 if Lp==6 and qp[O9o]==0 then
//! :56386 set gE[O9o]=gE[O9o]+1
//! :56389 if dA[O9o*3] and dA[O9o*3+1] and dA[O9o*3+2]then
//! :56390 set gE[O9o]=gE[O9o]+1
//! ```
//!
//! `cv[p]` is 1 (`:57266 set cv[Aoo]=1`) and +1 only in the `Lp==6` (악몽) branch
//! (:5134-:5137), so a normal clear pays 1 berry and a nightmare clear 2, before the two +1
//! bonuses. Save-code load restores the whole counter (`:51359 set gE[w5t]=S2I(V1o(w5t,4))`) and
//! POINT reward boxes add their payload (:51269/:51307).
//!
//! # Spend surfaces
//!
//! Both are player sync inputs, never automatic (`POLICY_ONLY`): a TDo skin purchase
//! (:28427-:28450, cost `Xto(id)=dE[id][1]` at :28417-:28418, reject `gE[p]<cost` at :28438,
//! spend at :28441) and an aDo title claim (:35332-:35382; kind 1 rejects `gE[p]<cost` at :35363
//! and spends at :35368; kind 0 requires the clear count, kind 2 is never purchasable).
//!
//! The five account-gated event titles go through `cet` (:8280-:8293) and `oIo` (:8263-:8278).
//!
//! `oIo` matches `AO[p]` against the map's compile-time name table `QE`/`IE`; `AO[p]` is the
//! runtime `GetPlayerName` (:9145 `set AO[wKo]=GetPlayerName(Player(wKo))`), not a save code, not
//! a hash and not a game cache. A simulator has no account name, so no tier can be established.
//! That cannot change a purchase: every cet-gated id (41, 46, 47, 48, 49) is kind 2 in `dE`
//! (:84789, :84813-:84819) and `aDo` never buys kind 2 (:35332-:35380).
//!
//! # Two earn triggers with narrow reach
//!
//! 포네그리프: `Aao` pays 1 berry per connected player (:6071-:6077) when the 50 s / 150 s channel
//! (`xao` :77108-:77160) completes. It needs `jj`, set by `iEt` (:7695) when a shared-mission body
//! finds `UO>=7` before incrementing (:7732). `UO` starts at 0 (:682) and eight achievement bodies
//! each add one, so `iEt` runs on the eighth completion, not the seventh; seven of those bodies are
//! the hidden-target deaths listed in [`crate::hidden::HIDDEN_UO_MISSIONS`]. The entry action is
//! `env::parse_glyph`, the completion body is `env::finish_glyph_channel`, and the payout rules are
//! [`ponegryph_payout`] and [`ponegryph_unlocked_after`].
//!
//! 원피스: `up[p]` starts at 5 (:57281) and is written only by the treasure-box handler `o9F`
//! (:62563). `o9F` is the `A0KQ` effect handler registered `Kdt(12,$41304b51,gWt)` (:83551), and
//! `h075` - the only unit carrying `A0KQ` - is created only by the bounty roll
//! (:63858-:63860). `treasure_box_open` selects the branch, [`one_piece_reward`] is the whole
//! zero-transition payoff, and `env::open_treasure_box` applies it.
//!
//! # Out of episode
//!
//! Two earn paths have no simulator input at all and are classified out-of-episode rather than
//! approximated: the registered-account tier (`cet` :8280-:8293 / `oIo` :8263-:8278, keyed on
//! `AO[p]=GetPlayerName` :9145 against the compile-time table :85582-:85679) and the save-code /
//! POINT-box loads (:51359, :51269, :51307), whose slots are written only from
//! `BlzGetTriggerSyncData` (:51098). See `notes/berry_shop.md` for the line evidence.
//!
//! # `navi:gPo:2` residuals
//!
//! `Iv[p]` starts at 26 (`set Iv[Aoo]=26` :57268) and every read feeds `H9F` (:8456-:8461):
//! `call H9F(gZo,Iv[mZo])` :8594, `:36722`, `:52243`, `:52270`, `:52298`, `:58300`, `:58322`.
//! `H9F` adds and levels only `$41303451`, i.e. `war3map.w3a` `A0VN`, a base-`Aimp` row whose
//! whole override is seven UI fields (`aart`, `achd`, `anam`, `arac`, `areq`, `atp1@1`, `aub1@1`).
//! No data field exists and no script statement branches on the level, so the counter stays a
//! tracked-but-undecoded write. `OUt` (:8513-8518) is the delta sibling: its callers pass 1
//! (`call OUt(GetEnumUnit(),1)` :8519), never `Iv`.
//!
//! 꾸러미상자: `Obo` (:23247-:23278) maps ten spellbook cast rawcodes `A14A..A14J`
//! (`$41313441..$4131344a`, :23252-:23271) onto the ten unique-pool items, and `uyo` (:23214)
//! hands one over: search `pN`/`AN` for the requested raw (:23219-23227), swap-remove it through
//! `Vvo(Ryo,Xyo,1)` (:23223), refuse with `-1` when the pool no longer holds it (:23228-23236),
//! else bump `hv` (:23239), re-enable the ability (:23240), set the `vN` item flag (:23241), apply
//! `Gvo` (:23242) and let the wrapper pay 4 lumber and kill the box (:23273-23277). The rule is
//! [`bundle_box_open`] / [`bundle_box_item`]; the box carrier `h0BR` and its `A149` spellbook live
//! in `war3map.w3u`/`war3map.w3a`.

use crate::cite::Cite;
use crate::unpack::SCRIPT_FILE;

/// `dE` skin rows (`:84689-:84695` abilities, `:84696-:84702` costs).
pub const SKIN_IDS: [i64; 7] = [20, 21, 22, 23, 24, 25, 26];

/// Skin costs in id order: 50/50/50/100/100/100/150 (`:84696-:84702`).
pub const SKIN_COSTS: [(i64, i64); 7] = [
    (20, 50),
    (21, 50),
    (22, 50),
    (23, 100),
    (24, 100),
    (25, 100),
    (26, 150),
];

/// Clear-count titles `27..=38` (`:84747-:84758`), kind 0.
pub const CLEAR_TITLE_IDS: [i64; 12] = [27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38];

/// Clear-count requirements for `27..=38`: 5/15/25/35/70/100/150/200/250/300/350/400.
pub const CLEAR_TITLE_COSTS: [i64; 12] = [5, 15, 25, 35, 70, 100, 150, 200, 250, 300, 350, 400];

/// Berry-priced titles, kind 1: 30/100/500 (`:84791-:84794`).
pub const BERRY_TITLE_COSTS: [(i64, i64); 3] = [(39, 30), (40, 100), (42, 500)];

/// Ids the oracle marks not purchasable: kind 2 (`:84787-:84790`, `:84813-:84819`).
pub const NOT_PURCHASABLE: [i64; 8] = [41, 43, 44, 45, 46, 47, 48, 49];

/// Registered-account tiers `cet` asks for (`:8281-:8290`).
pub const REGISTERED_TIER: [(i64, i64); 5] = [(47, 1), (49, 2), (41, 4), (46, 3), (48, 5)];

/// `cv[p]` on a normal clear (`:57266`).
pub const CV_NORMAL: i64 = 1;

/// `cv[p]` on an 악몽 clear (`:5134-:5137` adds one to the `1`).
pub const CV_NIGHTMARE: i64 = 2;

/// `Lp==6` is 악몽, the only mode whose clear adds a unit-count bonus (`:56385`).
pub const NIGHTMARE_LP: i64 = 6;

/// 원피스 pays 10 berries when the last map is consumed (`:62565`).
pub const ONE_PIECE_BERRIES: i64 = 10;

/// `:62573` `set lp[H5o]=lp[H5o]+10`.
pub const ONE_PIECE_LP_BONUS: i64 = 10;

/// `:62574` `set Iv[H5o]=Iv[H5o]+10`.
pub const ONE_PIECE_IV_BONUS: i64 = 10;

/// `up[p]`: remaining treasure maps at reset (`set up[Aoo]=5`, :57281).
pub const TREASURE_MAPS: i64 = 5;

/// The box-open roll is `Mto(1,$64)` (:62549); the map branch needs `B5o>=96` (:62562).
pub const ONE_PIECE_ROLL_MIN: i32 = 96;

/// The wisp branch is `B5o<=40 and B5o>20` (:62556).
pub const WISP_ROLL_MAX: i32 = 40;

/// The lumber branch is `B5o<=20` (:62559).
pub const LUMBER_ROLL_MAX: i32 = 20;

/// The gold branch draws `Mto($7d0,$1388)` (:62590), i.e. 2000..=5000.
pub const BOX_GOLD_MIN: i64 = 2000;
pub const BOX_GOLD_MAX: i64 = 5000;

/// The four abilities the One Piece grants, in script order (`$41304b54`, `$41304b55`,
/// `$41304b53`, `$41304b52`, :62569-:62572).
pub const ONE_PIECE_ABILITIES: [&str; 4] = ["A0KT", "A0KU", "A0KS", "A0KR"];

/// The record-sheet ability (`mkF(wW[H5o],$41304b56,true)`, :62568).
pub const ONE_PIECE_RECORD_ABILITY: &str = "A0KV";

/// 포네그리프 pays 1 berry per connected player (`:6074`).
pub const PONEGLYPH_BERRIES: i64 = 1;

/// `boolean Pp=false` (`:585`): the earn-disabled global starts false. It is set true only on the
/// game-end paths (`F0o` :11065, round-40 `Lp==1` loss :62306, round-50 `not gp` loss :62322,
/// round-65 clear :62339), so the payout gate is reachable and kept as an explicit parameter.
pub const PP_START: bool = false;

/// `Aao` `:6065-:6066`: the completion sound. The port emits no audio; the side effect is recorded
/// rather than silently dropped.
pub const PONEGRYPH_SUCCESS_SOUND: &str = "Sound\\\\Interface\\\\QuestCompleted.wav";

/// The pre-increment threshold in every achievement body: `if UO>=7 then` (:7732). A body whose
/// entry `UO` is already 7 runs `iEt` (`set jj=true`, :7695) and then increments, so the unlock is
/// the eighth completion.
pub const PONEGRYPH_SHARED_MISSIONS: i64 = 7;

/// `UO` starts at 0 (`integer UO=0`, :682).
pub const SHARED_MISSIONS_START: i64 = 0;

/// The eight shared-mission achievement bodies, in script order: `C5o` (:7697), `CVt` (:8462),
/// `HUt` (:14616), `ilt` (:55296), `lOF` (:58663), `pqt` (:64871), `rmt` (:68744) and `yxF`
/// (:78686). Each contains the `if UO>=7 then` / `set UO=UO+1` pair.
pub const SHARED_MISSION_HANDLERS: [(u32, &str); 8] = [
    (7697, "C5o"),
    (8462, "CVt"),
    (14616, "HUt"),
    (55296, "ilt"),
    (58663, "lOF"),
    (64871, "pqt"),
    (68744, "rmt"),
    (78686, "yxF"),
];

/// Channel time without the 포네그리프 해석자 (`TimerStart(Sj,150.,false,rV)`, :77155).
pub const PONEGRYPH_SECONDS: f64 = 150.0;

/// Channel time with it (`TimerStart(Sj,50.,false,rV)`, :77152).
pub const PONEGRYPH_FAST_SECONDS: f64 = 50.0;

/// The eight decode abilities that refuse the unit (`xao`, :77118).
pub const PONEGRYPH_REJECT_ABILITIES: [&str; 8] = [
    "A080", "A0B9", "A0BB", "A0BA", "A09G", "A17T", "A0B8", "A800",
];

/// `$416c6f63` = `Aloc`; a locust unit is refused silently (:77124).
pub const PONEGRYPH_LOCUST: &str = "Aloc";

/// Search pays 1 berry on `Mto(1,1000)<=25` (`:22743-:22744`).
pub const SEARCH_BERRY_ROLL_MAX: i32 = 25;

/// Both spend surfaces are player sync inputs; the env never spends on its own.
pub const POLICY_ONLY: bool = true;

/// One `dE` row as the oracle's `berry.catalog` exposes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TitleRow {
    pub id: i64,
    /// `dE[id][1]`: berries for kind 1, clears for kind 0.
    pub cost: i64,
    /// `dE[id][3]`: 0 clear-count claim, 1 berry purchase, 2 not purchasable.
    pub kind: i64,
}

/// `berry.catalog` for the ids this port needs: skins are not `dE` rows with a kind, titles are.
pub fn title_row(id: i64) -> Option<TitleRow> {
    if let Some(index) = CLEAR_TITLE_IDS.iter().position(|row| *row == id) {
        return Some(TitleRow {
            id,
            cost: CLEAR_TITLE_COSTS[index],
            kind: 0,
        });
    }
    if let Some((_, cost)) = BERRY_TITLE_COSTS.iter().find(|(row, _)| *row == id) {
        return Some(TitleRow {
            id,
            cost: *cost,
            kind: 1,
        });
    }
    NOT_PURCHASABLE.contains(&id).then_some(TitleRow {
        id,
        cost: 0,
        kind: 2,
    })
}

/// `berry.buy_skin` (TDo :28427-:28450): allowed only for a known, unowned skin with enough
/// berries; returns the berries after the attempt.
pub fn buy_skin(id: i64, berries: i64, owned: bool) -> (bool, i64) {
    let Some((_, cost)) = SKIN_COSTS.iter().find(|(row, _)| *row == id) else {
        return (false, berries);
    };
    if owned || berries < *cost {
        return (false, berries);
    }
    (true, berries - cost)
}

/// `berry.claim_title` decision; `registered` is `cet` (`:8280-:8293`), a separate gate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TitleClaim {
    pub allowed: bool,
    pub cost: i64,
    pub kind: i64,
    pub berries_after: i64,
    pub registered: bool,
}

/// `berry.claim_title` (aDo :35332 with the UI pre-checks at :15809-:15833).
pub fn claim_title(id: i64, clears: i64, berries: i64, tier: i64) -> Option<TitleClaim> {
    let row = title_row(id)?;
    let registered = registered_ok(id, tier);
    match row.kind {
        0 => Some(TitleClaim {
            allowed: clears >= row.cost,
            cost: 0,
            kind: 0,
            berries_after: berries,
            registered,
        }),
        1 => {
            let allowed = berries >= row.cost;
            Some(TitleClaim {
                allowed,
                cost: row.cost,
                kind: 1,
                berries_after: berries - if allowed { row.cost } else { 0 },
                registered,
            })
        }
        _ => Some(TitleClaim {
            allowed: false,
            cost: 0,
            kind: row.kind,
            berries_after: berries,
            registered,
        }),
    }
}

/// `berry.registered_ok`: only five event titles consult `oIo` (`:8281-:8290`).
pub fn registered_ok(id: i64, tier: i64) -> bool {
    match REGISTERED_TIER.iter().find(|(row, _)| *row == id) {
        Some((_, need)) => tier >= *need,
        None => true,
    }
}

/// `xjF :22743-:22745`: `1` berry when the shared-OI draw is `<=25` and `Pp` is false.
pub fn search_gain(roll: i32, berry_earn_disabled: bool) -> i64 {
    if !berry_earn_disabled && roll <= SEARCH_BERRY_ROLL_MAX {
        1
    } else {
        0
    }
}

/// `Aao` `:6063` `if Cj!=null and Npo(Cj) then`: the completion body runs only while the decoder is
/// alive (`Npo` is `not IsUnitType(DEAD) and GetWidgetLife > 0.405`, :5210-:5212), and `vao`
/// (:73979-:73998) aborts the channel when it dies.
///
/// `Aao` `:6069` `if not Pp then` additionally gates the payout. [`PP_START`] is the global's
/// initial value; the parameter below is that gate.
///
/// `Aao` `:6071-:6077`: `loop exitwhen Nao>=4 / if CO[Nao] then set gE[Nao]=gE[Nao]+1 / endloop`, i.e.
/// one berry per connected player and none when the decoder is dead or `Pp` holds.
pub fn ponegryph_payout(
    decoder_alive: bool,
    earn_disabled: bool,
    connected: [bool; 4],
) -> [i64; 4] {
    if !decoder_alive || earn_disabled {
        return [0; 4];
    }
    connected.map(|flag| if flag { PONEGLYPH_BERRIES } else { 0 })
}

/// Single-player view of [`ponegryph_payout`]: the port runs one player, so a live decoder in a live
/// game pays [`PONEGLYPH_BERRIES`]. `defeated` stands in for `Pp` (`:6069`).
pub fn ponegryph_gain(decoder_alive: bool, defeated: bool) -> i64 {
    ponegryph_payout(decoder_alive, defeated, [true, false, false, false])[0]
}

/// `Aao` `:6109` `set jj=false`: a successful completion spends the unlock, so the ritual can
/// succeed at most once. The failure branch (:6110-:6131) and `vao` (:73979-:73998) leave `jj`
/// untouched.
pub fn ponegryph_unlocked_after(decoder_alive: bool, before: bool) -> bool {
    if decoder_alive {
        false
    } else {
        before
    }
}

/// `B5o :62562-:62566`: the 10 berries pay only when `up[p]` becomes 0.
pub fn one_piece_gain(maps_left_after: i64) -> i64 {
    if maps_left_after == 0 {
        ONE_PIECE_BERRIES
    } else {
        0
    }
}

/// Everything `o9F` grants on the zero transition, in script order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OnePieceReward {
    /// `:62565` `set gE[H5o]=gE[H5o]+10`.
    pub berries: i64,
    /// `:62568` `call mkF(wW[H5o],$41304b56,true)`.
    pub record_ability: &'static str,
    /// `:62569-:62572`, in `UnitAddAbility` order.
    pub abilities: [&'static str; 4],
    /// `:62573` `set lp[H5o]=lp[H5o]+10`.
    pub lp_bonus: i64,
    /// `:62574` `set Iv[H5o]=Iv[H5o]+10`.
    pub iv_bonus: i64,
}

/// `o9F` `:62562-:62574`. `None` while `up[p]` is still non-zero: the handler decrements first
/// (`:62563`) and only the zero transition pays.
pub fn one_piece_reward(maps_left_after: i64) -> Option<OnePieceReward> {
    (maps_left_after == 0).then_some(OnePieceReward {
        berries: ONE_PIECE_BERRIES,
        record_ability: ONE_PIECE_RECORD_ABILITY,
        abilities: ONE_PIECE_ABILITIES,
        lp_bonus: ONE_PIECE_LP_BONUS,
        iv_bonus: ONE_PIECE_IV_BONUS,
    })
}

/// One treasure-box open (`o9F` :62547-:62595). The roll is `Mto(1,100)` (:62549); the branches
/// are `<=40 and >20` wisp (:62556), `<=20` lumber (:62559), `>=96` treasure map (:62562) and
/// everything else gold (:62590). The map branch only runs while `up[p]` is non-zero, so a zero
/// counter falls through to the gold draw.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TreasureBox {
    /// `yEt(p,1)`: one random wisp (:62557-:62558).
    Wisp,
    /// `PLAYER_STATE_RESOURCE_LUMBER + 1` (:62560-:62561).
    Lumber,
    /// `up[p]` decremented but not exhausted: three more treasures spawn (:62576-:62588).
    TreasureMap { maps_left: i64 },
    /// `up[p]` reaches 0: `gE[p] += 10`, four abilities, `lp`/`Iv` +10 (:62564-:62574).
    OnePiece,
    /// `Mto(2000,5000)` gold (:62589-:62592).
    Gold,
}

/// `o9F` branch selection. The caller draws `Mto(2000,5000)` only for [`TreasureBox::Gold`].
pub fn treasure_box_open(roll: i32, maps_left: i64) -> TreasureBox {
    if roll > LUMBER_ROLL_MAX && roll <= WISP_ROLL_MAX {
        TreasureBox::Wisp
    } else if roll <= LUMBER_ROLL_MAX {
        TreasureBox::Lumber
    } else if roll >= ONE_PIECE_ROLL_MIN && maps_left != 0 {
        let left = maps_left - 1;
        if left == 0 {
            TreasureBox::OnePiece
        } else {
            TreasureBox::TreasureMap { maps_left: left }
        }
    } else {
        TreasureBox::Gold
    }
}

/// `Obo` `:23252-:23271`: the ten 꾸러미상자 spellbook casts in the script's if-chain order, each
/// mapped to the unique-pool rawcode it asks `uyo` to hand over. `$41493032` is `AI02`, `$41493030`
/// is `AI00`, and the last arm `$41493230` is `AI20`; `A149`'s `war3map.w3a` `spb1@1` lists exactly
/// these ten casts in this order.
pub const BUNDLE_BOX_SPELLS: [(&str, &str); 10] = [
    ("A14A", "AI02"),
    ("A14B", "AI00"),
    ("A14C", "AI01"),
    ("A14D", "AI03"),
    ("A14E", "AI18"),
    ("A14F", "AI21"),
    ("A14G", "AI17"),
    ("A14H", "AI19"),
    ("A14I", "AI16"),
    ("A14J", "AI20"),
];

/// `:23276`: the wrapper pays 4 lumber only when `uyo` returns anything but `-1`.
pub const BUNDLE_BOX_LUMBER: i64 = 4;

/// One accepted 꾸러미상자 use (`uyo` :23214-:23246).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BundleBoxClaim {
    /// The entry `Vvo(Ryo,Xyo,1)` swapped out of `pN[Ryo]`/`AN[Ryo*$1f4+Xyo]` (:23223).
    pub item: String,
    /// `set hv[Ryo]=hv[Ryo]+1` (:23239).
    pub hv_after: u32,
    /// The wrapper's :23276 lumber, paid by the caller.
    pub lumber: i64,
}

/// `Obo` `:23252-:23271`: the item a box cast names, or `None` for an id outside the ten.
pub fn bundle_box_item(spell: &str) -> Option<&'static str> {
    BUNDLE_BOX_SPELLS
        .iter()
        .find(|(cast, _)| *cast == spell)
        .map(|(_, item)| *item)
}

/// `uyo` `:23214-:23246`: search the unique pool for `requested` (:23219-23227), swap-remove one
/// entry (:23223), then pay `hv + 1` (:23239) and the wrapper's [`BUNDLE_BOX_LUMBER`] (:23276).
///
/// `None` is the `:23228-:23236` refusal: an entry the pool no longer holds returns `-1`, which
/// skips the `hv` bump, the flag, `Gvo` and the lumber. The wrapper kills the box and pays lumber
/// only on success (:23273-23278), so a refusal leaves the box in place.
pub fn bundle_box_open(requested: &str, pool: &mut Vec<String>, hv: u32) -> Option<BundleBoxClaim> {
    let index = pool.iter().position(|item| item == requested)?;
    let item = crate::nav::unique_pool_take(pool, index)?;
    Some(BundleBoxClaim {
        item,
        hv_after: hv.saturating_add(1),
        lumber: BUNDLE_BOX_LUMBER,
    })
}

/// `iEt :7695`: `jj=true` once the shared-mission counter has reached 7 (:7732). The argument is
/// the entry `UO`, so `true` means the next completion runs `iEt`.
pub fn ponegryph_unlocked(shared_missions: i64) -> bool {
    shared_missions >= PONEGRYPH_SHARED_MISSIONS
}

/// One shared-mission completion (:7732-:7737): the counter always increments, and the body runs
/// `iEt` (`jj=true`, :7695) only when the entry counter was already [`PONEGRYPH_SHARED_MISSIONS`].
/// Returns `(UO after, iEt ran)`.
pub fn shared_mission_complete(counter: i64) -> (i64, bool) {
    (counter + 1, ponegryph_unlocked(counter))
}

/// `xao :77149-:77155`: 50 s with the 포네그리프 해석자, otherwise 150 s.
pub fn ponegryph_duration(has_decoder: bool) -> f64 {
    if has_decoder {
        PONEGRYPH_FAST_SECONDS
    } else {
        PONEGRYPH_SECONDS
    }
}

/// Why `xao` refuses a glyph-region entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PonegryphRefusal {
    /// `not jj`: the hidden mission is still locked (:77111).
    Locked,
    /// `nj` or `Ej`: another unit is already decoding (:77111, :77130-:77137).
    InProgress,
    /// The unit carries one of the eight decode abilities (:77118).
    DecodeAbility,
    /// The unit is `Aloc` (:77124).
    Locust,
}

/// `xao :77108-:77160` admission, in the map's check order: unlocked, not already running, no
/// decode ability, not locust. The channel then pauses the unit for [`ponegryph_duration`] and
/// pays [`ponegryph_gain`] on success (`Aao` :6063-:6078); a death aborts it (`vao` :73979-:73998).
pub fn ponegryph_admit(
    unlocked: bool,
    in_progress: bool,
    abilities: &[&str],
    locust: bool,
) -> Result<(), PonegryphRefusal> {
    if !unlocked {
        return Err(PonegryphRefusal::Locked);
    }
    if in_progress {
        return Err(PonegryphRefusal::InProgress);
    }
    if abilities
        .iter()
        .any(|ability| PONEGRYPH_REJECT_ABILITIES.contains(ability))
    {
        return Err(PonegryphRefusal::DecodeAbility);
    }
    if locust {
        return Err(PonegryphRefusal::Locust);
    }
    Ok(())
}

/// One `k9o` clear (`:56382-:56391`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClearGain {
    pub base: i64,
    pub unit_count_zero_bonus: i64,
    pub mission_bonus: i64,
    pub total: i64,
    /// `eE[p]` after the clear (`:56382`).
    pub clears_after: i64,
}

/// `k9o :56384-:56391`: `cv[p]` (2 on 악몽), +1 when 악몽 and the final unit count is 0, +1 when
/// all three personal missions are done.
pub fn clear_gain(
    lp: i64,
    unit_count_zero: bool,
    all_personal_missions: bool,
    clears_so_far: i64,
) -> ClearGain {
    let base = if lp == NIGHTMARE_LP {
        CV_NIGHTMARE
    } else {
        CV_NORMAL
    };
    let unit_count_zero_bonus = i64::from(lp == NIGHTMARE_LP && unit_count_zero);
    let mission_bonus = i64::from(all_personal_missions);
    ClearGain {
        base,
        unit_count_zero_bonus,
        mission_bonus,
        total: base + unit_count_zero_bonus + mission_bonus,
        clears_after: clears_so_far + 1,
    }
}

/// `f5t` `:51342-:51359` restores `gE` from save-code slot index 4 (`set gE[w5t]=S2I(V1o(w5t,4))`).
/// The slot is filled only by `f1o`'s sync payload (`:51098` `local string q1o=BlzGetTriggerSyncData()`,
/// `:51099` `call SaveStr(yn,d1o,wn[d1o],q1o)`) and read back through `V1o` (:51336-:51341); the
/// handler's own gate is `V1o(w5t,0)=="202502131"` (:51352). That is a player-entered save string:
/// the action space has no chat or name-edit input, so this has no caller.
pub fn save_code_berries(slot4: i64) -> i64 {
    slot4
}

/// `J5t` `:51250-:51272` / `k5t` `:51293-:51310` reward boxes: `Hbt` splits a stored string on commas
/// (:28398-:28412) and a `vS[0]=="POINT"` token adds `S2I(vS[1])` berries (:51266-:51269,
/// :51304-:51307). The stored strings come from `BlzGetTriggerSyncData` (:51098) and from the `iO`
/// archive the map ships (`SaveStr(iO,...)`, :31189), both player-account inputs.
pub fn point_box_berries(amount: i64) -> i64 {
    amount
}

/// The citations this module encodes.
pub fn cites() -> Vec<Cite> {
    vec![
        Cite::new(SCRIPT_FILE, 22743, "if (not Pp)and Mto(1,$3e8)<=25 then"),
        Cite::new(SCRIPT_FILE, 22744, "set gE[fOF]=gE[fOF]+1"),
        Cite::new(
            SCRIPT_FILE,
            6070,
            "call DisplayTimedTextToForce(bj_FORCE_ALL_PLAYERS,10.,\"|cffff8200보상|r : |cff00d9ff1 베리|r 획득!\")",
        ),
        Cite::new(SCRIPT_FILE, 6074, "set gE[Nao]=gE[Nao]+1"),
        Cite::new(SCRIPT_FILE, 62562, "elseif B5o>=96 and up[H5o]!=0 then"),
        Cite::new(SCRIPT_FILE, 62564, "if up[H5o]==0 then"),
        Cite::new(SCRIPT_FILE, 62565, "set gE[H5o]=gE[H5o]+10"),
        Cite::new(SCRIPT_FILE, 56384, "set gE[O9o]=gE[O9o]+cv[O9o]"),
        Cite::new(SCRIPT_FILE, 56385, "if Lp==6 and qp[O9o]==0 then"),
        Cite::new(SCRIPT_FILE, 56386, "set gE[O9o]=gE[O9o]+1"),
        Cite::new(
            SCRIPT_FILE,
            56389,
            "if dA[O9o*3] and dA[O9o*3+1] and dA[O9o*3+2]then",
        ),
        Cite::new(SCRIPT_FILE, 56390, "set gE[O9o]=gE[O9o]+1"),
        Cite::new(SCRIPT_FILE, 57266, "set cv[Aoo]=1"),
        Cite::new(SCRIPT_FILE, 5134, "set cv[0]=cv[0]+1"),
        Cite::new(SCRIPT_FILE, 51359, "set gE[w5t]=S2I(V1o(w5t,4))"),
        Cite::new(SCRIPT_FILE, 51269, "set gE[n5t]=gE[n5t]+S2I(vS[1])"),
        Cite::new(SCRIPT_FILE, 51307, "set gE[p5t]=gE[p5t]+S2I(vS[1])"),
        Cite::new(
            SCRIPT_FILE,
            28427,
            "function TDo takes nothing returns nothing",
        ),
        Cite::new(
            SCRIPT_FILE,
            28417,
            "function Xto takes integer Rto returns integer",
        ),
        Cite::new(SCRIPT_FILE, 28438, "if gE[gDo]<MDo then"),
        Cite::new(SCRIPT_FILE, 28441, "set gE[gDo]=gE[gDo]-MDo"),
        Cite::new(
            SCRIPT_FILE,
            35332,
            "function aDo takes nothing returns nothing",
        ),
        Cite::new(SCRIPT_FILE, 35361, "set DDo=gE[KDo]"),
        Cite::new(SCRIPT_FILE, 35363, "if DDo<lDo then"),
        Cite::new(SCRIPT_FILE, 35368, "set gE[KDo]=DDo-lDo"),
        Cite::new(SCRIPT_FILE, 84696, "call SaveInteger(dE,20,1,50)"),
        Cite::new(SCRIPT_FILE, 84702, "call SaveInteger(dE,26,1,$96)"),
        Cite::new(SCRIPT_FILE, 84791, "call SaveInteger(dE,39,1,30)"),
        Cite::new(SCRIPT_FILE, 84794, "call SaveInteger(dE,42,1,$1f4)"),
        Cite::new(
            SCRIPT_FILE,
            8280,
            "function cet takes integer het,integer iet returns boolean",
        ),
        Cite::new(
            SCRIPT_FILE,
            8263,
            "function oIo takes integer BQo,integer dQo returns boolean",
        ),
        Cite::new(SCRIPT_FILE, 57281, "set up[Aoo]=5"),
        Cite::new(SCRIPT_FILE, 62549, "local integer B5o=Mto(1,$64)"),
        Cite::new(SCRIPT_FILE, 62556, "if B5o<=40 and B5o>20 then"),
        Cite::new(SCRIPT_FILE, 62559, "elseif B5o<=20 then"),
        Cite::new(SCRIPT_FILE, 62563, "set up[H5o]=up[H5o]-1"),
        Cite::new(SCRIPT_FILE, 62568, "call mkF(wW[H5o],$41304b56,true)"),
        Cite::new(SCRIPT_FILE, 62573, "set lp[H5o]=lp[H5o]+10"),
        Cite::new(SCRIPT_FILE, 62590, "set B5o=Mto($7d0,$1388)"),
        Cite::new(SCRIPT_FILE, 83551, "call Kdt(12,$41304b51,gWt)"),
        Cite::new(
            SCRIPT_FILE,
            63860,
            "set bj_lastCreatedUnit=CreateUnit(Player(N0o),$68303735,GetRectCenterX(vj[N0o]),GetRectCenterY(vj[N0o]),270.)",
        ),
        Cite::new(SCRIPT_FILE, 682, "integer UO=0"),
        Cite::new(SCRIPT_FILE, 7732, "if UO>=7 then"),
        Cite::new(SCRIPT_FILE, 7695, "set jj=true"),
        Cite::new(
            SCRIPT_FILE,
            7697,
            "function C5o takes nothing returns nothing",
        ),
        Cite::new(
            SCRIPT_FILE,
            8462,
            "function CVt takes nothing returns nothing",
        ),
        Cite::new(
            SCRIPT_FILE,
            14616,
            "function HUt takes nothing returns nothing",
        ),
        Cite::new(
            SCRIPT_FILE,
            55296,
            "function ilt takes nothing returns nothing",
        ),
        Cite::new(
            SCRIPT_FILE,
            58663,
            "function lOF takes nothing returns nothing",
        ),
        Cite::new(
            SCRIPT_FILE,
            64871,
            "function pqt takes nothing returns nothing",
        ),
        Cite::new(
            SCRIPT_FILE,
            68744,
            "function rmt takes nothing returns nothing",
        ),
        Cite::new(
            SCRIPT_FILE,
            78686,
            "function yxF takes nothing returns nothing",
        ),
        Cite::new(
            SCRIPT_FILE,
            77108,
            "function xao takes nothing returns nothing",
        ),
        Cite::new(SCRIPT_FILE, 77111, "if nj or(not jj) then"),
        Cite::new(
            SCRIPT_FILE,
            77118,
            "if GetUnitAbilityLevel(Iao,$41303830)>0 or GetUnitAbilityLevel(Iao,$41304239)>0 or GetUnitAbilityLevel(Iao,$41304242)>0 or GetUnitAbilityLevel(Iao,$41304241)>0 or GetUnitAbilityLevel(Iao,$41303947)>0 or GetUnitAbilityLevel(Iao,$41313754)>0 or GetUnitAbilityLevel(Iao,$41304238)>0 or GetUnitAbilityLevel(Iao,$41383030)>0 then",
        ),
        Cite::new(
            SCRIPT_FILE,
            77124,
            "elseif GetUnitAbilityLevel(Iao,$416c6f63)>0 then",
        ),
        Cite::new(SCRIPT_FILE, 77140, "call PauseUnit(Iao,true)"),
        Cite::new(SCRIPT_FILE, 81332, "set ei=Rect(-8896.,6304.,-8640.,6592.)"),
        Cite::new(SCRIPT_FILE, 83451, "call ScF(ei,gNt)"),
        Cite::new(
            SCRIPT_FILE,
            4074,
            "call TriggerRegisterEnterRegion(ncF,CcF,null)",
        ),
        Cite::new(SCRIPT_FILE, 77152, "call TimerStart(Sj,50.,false,rV)"),
        Cite::new(SCRIPT_FILE, 77155, "call TimerStart(Sj,150.,false,rV)"),
        Cite::new(SCRIPT_FILE, 6073, "if CO[Nao]then"),
        Cite::new(SCRIPT_FILE, 9145, "set AO[wKo]=GetPlayerName(Player(wKo))"),
        Cite::new(SCRIPT_FILE, 85582, "set QE[FE]=\"암진#3724\""),
        Cite::new(SCRIPT_FILE, 8273, "if IE[qQo]==dQo and fQo==tIo then"),
        Cite::new(SCRIPT_FILE, 84789, "call SaveInteger(dE,41,3,2)"),
        Cite::new(SCRIPT_FILE, 84819, "call SaveInteger(dE,49,3,2)"),
        Cite::new(SCRIPT_FILE, 56382, "set eE[O9o]=eE[O9o]+1"),
        Cite::new(SCRIPT_FILE, 62332, "set qp[t0o]=iv[t0o]"),
        Cite::new(SCRIPT_FILE, 585, "boolean Pp=false"),
        Cite::new(SCRIPT_FILE, 6063, "if Cj!=null and Npo(Cj) then"),
        Cite::new(
            SCRIPT_FILE,
            6065,
            "set bj_lastPlayedSound=DGo(\"Sound\\\\Interface\\\\QuestCompleted.wav\",null,$7f,1.,false,1.,1.)",
        ),
        Cite::new(SCRIPT_FILE, 6069, "if not Pp then"),
        Cite::new(SCRIPT_FILE, 6072, "exitwhen Nao>=4"),
        Cite::new(SCRIPT_FILE, 6109, "set jj=false"),
        Cite::new(SCRIPT_FILE, 11065, "set Pp=true"),
        Cite::new(SCRIPT_FILE, 5210, "function Npo takes unit xpo returns boolean"),
        Cite::new(SCRIPT_FILE, 51098, "local string q1o=BlzGetTriggerSyncData()"),
        Cite::new(SCRIPT_FILE, 51099, "call SaveStr(yn,d1o,wn[d1o],q1o)"),
        Cite::new(
            SCRIPT_FILE,
            51336,
            "function V1o takes integer l1o,integer a1o returns string",
        ),
        Cite::new(
            SCRIPT_FILE,
            51342,
            "function f5t takes nothing returns nothing",
        ),
        Cite::new(SCRIPT_FILE, 51352, "if V1o(w5t,0)==\"202502131\" then"),
        Cite::new(SCRIPT_FILE, 62574, "set Iv[H5o]=Iv[H5o]+10"),
        Cite::new(SCRIPT_FILE, 57268, "set Iv[Aoo]=26"),
        Cite::new(
            SCRIPT_FILE,
            8456,
            "function H9F takes unit a9F,integer V9F returns nothing",
        ),
        Cite::new(
            SCRIPT_FILE,
            8460,
            "call SetUnitAbilityLevel(a9F,$41303451,V9F)",
        ),
        Cite::new(
            SCRIPT_FILE,
            23214,
            "function uyo takes player Gyo,integer ryo returns integer",
        ),
        Cite::new(SCRIPT_FILE, 23221, "if AN[Ryo*$1f4+Xyo]==ryo then"),
        Cite::new(SCRIPT_FILE, 23223, "call Vvo(Ryo,Xyo,1)"),
        Cite::new(SCRIPT_FILE, 23239, "set hv[Ryo]=hv[Ryo]+1"),
        Cite::new(
            SCRIPT_FILE,
            23241,
            "call SaveBoolean(vN,GetPlayerId(Gyo),ryo,true)",
        ),
        Cite::new(SCRIPT_FILE, 23242, "call Gvo(Gyo,ryo)"),
        Cite::new(SCRIPT_FILE, 23273, "if uyo(Wbo,vbo)!=-1 then"),
        Cite::new(
            SCRIPT_FILE,
            23276,
            "call SetPlayerState(Wbo,PLAYER_STATE_RESOURCE_LUMBER,GetPlayerState(Wbo,PLAYER_STATE_RESOURCE_LUMBER)+4)",
        ),
        Cite::new(SCRIPT_FILE, 84820, "call SaveInteger(dE,43,1,0)"),
        Cite::new(SCRIPT_FILE, 84826, "call SaveInteger(dE,49,1,0)"),
        Cite::new(
            SCRIPT_FILE,
            28398,
            "function Hbt takes string wbt,string Dbt returns nothing",
        ),
        Cite::new(SCRIPT_FILE, 28411, "set vS[pS]=vS[pS]+lbt"),
        Cite::new(SCRIPT_FILE, 51266, "if vS[0]==\"CODY\" then"),
        Cite::new(SCRIPT_FILE, 51304, "if vS[0]==\"CODY\" then"),
        Cite::new(SCRIPT_FILE, 62569, "call UnitAddAbility(y[H5o],$41304b54)"),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skin_costs_are_the_map_rows() {
        assert_eq!(buy_skin(20, 50, false), (true, 0));
        assert_eq!(buy_skin(20, 49, false), (false, 49));
        assert_eq!(buy_skin(20, 50, true), (false, 50), "already owned");
        assert_eq!(buy_skin(26, 150, false), (true, 0));
        assert_eq!(buy_skin(19, 999, false), (false, 999), "not a skin id");
    }

    #[test]
    fn clear_pays_cv_then_the_two_bonuses() {
        let normal = clear_gain(1, true, false, 4);
        assert_eq!(normal.total, 1);
        assert_eq!(normal.clears_after, 5);
        let nightmare = clear_gain(6, true, true, 0);
        assert_eq!(
            (
                nightmare.base,
                nightmare.unit_count_zero_bonus,
                nightmare.mission_bonus
            ),
            (2, 1, 1)
        );
        assert_eq!(nightmare.total, 4);
    }

    #[test]
    fn a_treasure_box_roll_matches_the_o9f_branches() {
        // :62556-:62559: 21..=40 wisp, 1..=20 lumber; :62562 needs `up[p]!=0`; else gold.
        assert_eq!(treasure_box_open(1, TREASURE_MAPS), TreasureBox::Lumber);
        assert_eq!(treasure_box_open(20, TREASURE_MAPS), TreasureBox::Lumber);
        assert_eq!(treasure_box_open(21, TREASURE_MAPS), TreasureBox::Wisp);
        assert_eq!(treasure_box_open(40, TREASURE_MAPS), TreasureBox::Wisp);
        assert_eq!(treasure_box_open(41, TREASURE_MAPS), TreasureBox::Gold);
        assert_eq!(treasure_box_open(95, TREASURE_MAPS), TreasureBox::Gold);
        assert_eq!(
            treasure_box_open(96, TREASURE_MAPS),
            TreasureBox::TreasureMap { maps_left: 4 }
        );
        assert_eq!(
            treasure_box_open(100, 2),
            TreasureBox::TreasureMap { maps_left: 1 }
        );
        assert_eq!(treasure_box_open(96, 1), TreasureBox::OnePiece);
        assert_eq!(
            treasure_box_open(96, 0),
            TreasureBox::Gold,
            "a zero counter makes the >=96 branch fall through to the gold draw"
        );
        assert_eq!(TREASURE_MAPS, 5);
        assert_eq!(ONE_PIECE_ABILITIES, ["A0KT", "A0KU", "A0KS", "A0KR"]);
        assert_eq!(ONE_PIECE_RECORD_ABILITY, "A0KV");
        assert_eq!((BOX_GOLD_MIN, BOX_GOLD_MAX), (2000, 5000));
    }

    #[test]
    fn the_glyph_unlock_is_the_eighth_shared_mission() {
        assert_eq!(SHARED_MISSIONS_START, 0, "integer UO=0 :682");
        assert_eq!((7, false), shared_mission_complete(6));
        assert_eq!(
            (8, true),
            shared_mission_complete(7),
            "the entry counter is 7, so the eighth completion runs iEt :7732-:7735"
        );
        assert_eq!(shared_mission_complete(8).0, 9);
        assert_eq!(SHARED_MISSION_HANDLERS.len(), 8);
    }

    #[test]
    fn the_glyph_channel_is_gated_in_the_map_order_and_timed() {
        assert!(!ponegryph_unlocked(6));
        assert!(ponegryph_unlocked(7));
        assert_eq!(ponegryph_duration(false), 150.0);
        assert_eq!(ponegryph_duration(true), 50.0);
        assert_eq!(
            ponegryph_admit(false, false, &[], false),
            Err(PonegryphRefusal::Locked)
        );
        assert_eq!(
            ponegryph_admit(true, true, &[], false),
            Err(PonegryphRefusal::InProgress)
        );
        assert_eq!(
            ponegryph_admit(true, false, &["A09G"], false),
            Err(PonegryphRefusal::DecodeAbility)
        );
        assert_eq!(
            ponegryph_admit(true, false, &[], true),
            Err(PonegryphRefusal::Locust)
        );
        assert_eq!(ponegryph_admit(true, false, &["A0BZ"], false), Ok(()));
    }

    #[test]
    fn the_ritual_payout_is_per_player_and_spends_the_unlock() {
        assert_eq!(
            ponegryph_payout(true, false, [true, true, false, false]),
            [1, 1, 0, 0],
            "Aao :6073 only pays CO[Nao]"
        );
        assert_eq!(ponegryph_payout(false, false, [true; 4]), [0; 4]);
        assert_eq!(ponegryph_payout(true, true, [true; 4]), [0; 4]);
        // `boolean Pp=false` :585: the initial value leaves the payout enabled.
        assert_eq!(ponegryph_payout(true, PP_START, [true; 4]), [1; 4]);
        assert!(!ponegryph_unlocked_after(true, true), "set jj=false :6109");
        assert!(ponegryph_unlocked_after(false, true), "vao leaves jj alone");
        assert_eq!(ponegryph_duration(true), PONEGRYPH_FAST_SECONDS);
        assert_eq!(ponegryph_duration(false), PONEGRYPH_SECONDS);
    }

    #[test]
    fn the_one_piece_reward_is_the_whole_zero_transition() {
        assert!(one_piece_reward(1).is_none());
        let reward = one_piece_reward(0).expect("the zero transition");
        assert_eq!(reward.berries, ONE_PIECE_BERRIES);
        assert_eq!(reward.record_ability, ONE_PIECE_RECORD_ABILITY);
        assert_eq!(reward.abilities, ONE_PIECE_ABILITIES);
        assert_eq!((reward.lp_bonus, reward.iv_bonus), (10, 10));
    }

    #[test]
    fn the_bundle_box_grants_only_a_live_unique_pool_entry() {
        let mut pool: Vec<String> = crate::nav::UNIQUE_ITEM_POOL
            .iter()
            .map(|item| (*item).to_owned())
            .collect();
        let claim = bundle_box_open("AI20", &mut pool, 0).expect("AI20 starts in the pool");
        assert_eq!(
            claim.item, "AI20",
            ":23223 Vvo returns the swapped-out entry"
        );
        assert_eq!(claim.hv_after, 1, "set hv[Ryo]=hv[Ryo]+1 :23239");
        assert_eq!(claim.lumber, BUNDLE_BOX_LUMBER, ":23276");
        assert_eq!(pool.len(), 9, "one swap-remove, not a re-draw");
        assert!(!pool.contains(&"AI20".to_owned()));

        // `:23228-:23236`: the same ask again is refused before `hv`, the flag and the lumber.
        assert_eq!(bundle_box_open("AI20", &mut pool, 1), None);
        assert_eq!(pool.len(), 9);

        // `Obo` `:23252-:23271`: ten casts, ten unique items, and no id outside them.
        assert_eq!(bundle_box_item("A14A"), Some("AI02"));
        assert_eq!(bundle_box_item("A14J"), Some("AI20"));
        assert_eq!(
            bundle_box_item("A149"),
            None,
            "A149 is the spellbook, not a box cast"
        );
        assert_eq!(bundle_box_item("A0VN"), None);
        let items: Vec<&str> = BUNDLE_BOX_SPELLS.iter().map(|(_, item)| *item).collect();
        for item in &items {
            assert!(
                crate::nav::UNIQUE_ITEM_POOL.contains(item),
                "{item} is a unique-pool entry"
            );
        }
        let mut distinct = items.clone();
        distinct.sort_unstable();
        distinct.dedup();
        assert_eq!(distinct.len(), 10, "ten distinct unique items");
    }
}
