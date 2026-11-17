//! The 미션 shop `h07A` and its seven 단발 mission tickets (`H0AO`..`H0AU`).
//!
//! `war3map.w3u` gives `h07A` (parent `hvlt`, `uabi=Avul,Asud`) the sold-unit row
//! `useu=H0AS,H0AU,H0AP,H0AR,H0AT,H0AO,H0AQ` — exactly seven tickets, and `war3map.wts` names them
//! 미션 - 바제스 처치, 거프 저지, 폭군 와포루 처치, 피카 처치, 그림자를 흡수한 모리아 처치,
//! 클리크 제압 and 깅 제압. Every ticket is `ugol=0` (free), `usma=1` (one in stock) and
//! `usrg=3600` (restocked an hour of game time later, which no run reaches), which is the shop's
//! own "이 미션은 한번만 수행할 수 있습니다" line, and each carries one `ureq` research.
//!
//! # What a purchase does
//!
//! `Kdt(13,$4830414f,pNt)` (`:83358`) binds each ticket's sold-unit callback; the seven registrations
//! sit at `:83354-:83360`, and each callback hides the ticket body and calls [`body_cites`]' `YZo`
//! (`:8561-:8614`):
//!
//! * `CreateUnit(Player(6),GZo,RZo,XZo,270.)` (`:8581`) at the centre of the buyer's line rect
//!   `cJ[mZo]` (`:8579-:8580`), which is `Dc` for player 0 (`:58161` `set cJ[0]=Dc`, `:81241`
//!   `set Dc=Rect(-5024.,5600.,-4896.,5664.)`) — the same point the wave spawns at;
//! * `SetUnitAbilityLevel(gZo,$41393031,mZo+1)` (`:8592-:8593`): the `A901` line-zone tag the wave
//!   rows carry, so the boss is an ordinary Player(6) lane body for every trigger that reads it;
//! * `TimerStart(Gg[uZo],60.,false,ql)` (`:8611`): the 60 s deadline. `ql` = `LZo` (`:19406-:19417`)
//!   kills the boss with `tso` (`:19411`, `ShowUnit`+`KillUnit`) and sets `cg[uZo]=true` (`:19414`)
//!   so the success timer cannot pay afterwards;
//! * `TimerStart(mg[uZo],.5,true,fl)` (`:8612`): the 0.5 s ticker. `fl` = `cZo` (`:37987-:38020`)
//!   returns while the boss lives (`:37991`) and, once it is dead and `cg` is clear, writes the
//!   buyer into `Dm[wm]` and calls `vTo(Pg[JZo],wm)` (`:38011`), which evaluates the reward
//!   condition the `Kdt(15,...)` rows registered (`:83347-:83353`).
//!
//! # Rewards
//!
//! Each reward condition pays through the same helpers the story handlers use (`CuF` gold, `Z6F`
//! lumber, `XEt` 선택위습 `e018`, `yEt` 랜덤위습 `e0IX`, `mUt` 안흔함위습 `e017`, `hUt` 특별위습
//! `e016`), plus three keys of its own: `YbF` (`:18583-18585`) adds `PLAYER_STATE_RESOURCE_FOOD_USED`
//! (the port's trait points), and `DAo(Player,1,0)` (`:5420-:5480`) adds one 아이템 발굴 stack
//! (`Ov[p]`, capped at 10). The numbers below are the hex literals in the handlers, and the
//! `war3map.wts` ubertips state the same rewards in Korean; `tests/scenarios/mission.rs` re-derives
//! both from the map instead of trusting this table.
//!
//! # What the port does not model
//!
//! * `Zj[mZo]`/`uj[mZo]` (`:8583-:8590`) raise and remove `A0K0`/`A0K1` on 깅/클리크 one level per
//!   purchase. A ticket is bought once (`usma=1`), so the level is always 1 — the w3u `uabi` of
//!   `o02D`/`o02K` already carries `A0K0`/`A0K1` at level 1 and the port models neither row.
//! * `H9F(gZo,Iv[mZo])` (`:8594`) re-stamps the player's line-zone magic resistance `Iv[p]`
//!   (init 26, `:57268`); the port tracks `iv` but has no magic-resistance input, and no wave row
//!   carries it either.
//! * `UnitAddAbility(gZo,$41303851)` (`:8595`, `A08Q`), `$41393131` (`A911`, `:8597-:8598`) and
//!   `TriggerEvaluate(xQ)` (`:8596`) are lane-zone housekeeping the wave rows do not get in this
//!   port either.
//! * `lA[mZo]` (`:8582`, `:19412`, `:38010`) counts live missions per player and `RiF`
//!   (`:26940`) skips the leak-teleport while it is non-zero. The port has no leak teleport, so
//!   the counter is not modelled.
//!
//! # When a ticket is offered
//!
//! `ureq` on each ticket (with `urqc=1`) is the research the shop demands, and the map grants those
//! researches from five places: `qfo`'s round-start `Hfo==15` branch grants `R00G` (`:66170`,
//! "깅 제압 미션 활성화"); the round-20 boss `o01W`'s death handler `rgt` grants `R00H` (`:68661`,
//! "클리크 제압, 와포루 처치 미션 활성화"); the round-end `ffo==30` branch grants `R00I` (`:62247`,
//! "바제스 처치 미션 활성화") and retires `H0AQ` (`:62248`); the round-end `ffo==40` branch grants
//! `R018` (`:62313`, "피카 처치 미션 활성화") and retires `H0AO` (`:62314`); and the `n00D` story
//! completion handler `Z4F` grants `R01S` (`:28325`). That is exactly the tip text: 와포루
//! `21 ~ 30 라운드`, 바제스 `31 ~ 40 라운드`, and the rest "신세계 전 라운드" (no script gate beyond
//! those two retirements exists, which the port records rather than invents).

use crate::cite::Cite;
use crate::story::RewardGrant;
use crate::unpack::SCRIPT_FILE;

/// `TimerStart(Gg[uZo],60.,false,ql)` (`:8611`): the mission deadline.
pub const DEADLINE_SECONDS: f64 = 60.0;
/// `TimerStart(mg[uZo],.5,true,fl)` (`:8612`): the success poll.
pub const TICKER_SECONDS: f64 = 0.5;
/// `war3map.w3u` `usrg` on every ticket: the restock interval after a purchase.
pub const RESTOCK_SECONDS: f64 = 3_600.0;

/// One `war3map.w3u` mission ticket row.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mission {
    /// The sold unit the shop `h07A` sells (`useu`).
    pub ticket: &'static str,
    /// `war3map.wts` name, without the colour code.
    pub name: &'static str,
    /// The Player(6) unit `YZo` creates (`GZo`).
    pub boss: &'static str,
    /// `war3map.w3u` `ureq`: the research the shop demands before it offers the ticket.
    pub activation_tech: &'static str,
    /// The reward condition's `CuF`/`Z6F`/`XEt`/`yEt`/`mUt`/`hUt` pays.
    pub grant: RewardGrant,
    /// `YbF(Player(p),1)` (`:18595`): `PLAYER_STATE_RESOURCE_FOOD_USED`, the port's trait points.
    pub trait_points: i32,
    /// `DAo(Player(p),1,0)` (`:26926`): one 아이템 발굴 stack.
    pub dig: i32,
    /// `ForGroup(cO[gv[p]], dl)` (`:20722`) after the pay: `dl` is `ego` (`:79403`), which is
    /// `AddHeroXP(GetEnumUnit(),$fa,true)` (`:50826`) - 250 XP to every hero of the player's group.
    /// Only 모리아's body has it; every other ticket's reward condition pays no group XP.
    pub group_xp: f64,
}

/// The seven tickets, in `war3map.w3u` `useu` order.
pub const MISSIONS: [Mission; 7] = [
    Mission {
        ticket: "H0AS",
        name: "그림자를 흡수한 모리아 처치",
        boss: "o02L",
        activation_tech: "R01S",
        grant: RewardGrant {
            gold: 3_000,
            wood: 3,
            e016: 1,
            ..RewardGrant::ZERO
        },
        trait_points: 0,
        dig: 0,
        group_xp: 250.0,
    },
    Mission {
        ticket: "H0AU",
        name: "깅 제압",
        boss: "o02D",
        activation_tech: "R00G",
        grant: RewardGrant {
            gold: 1_500,
            wood: 2,
            ..RewardGrant::ZERO
        },
        trait_points: 0,
        dig: 0,
        group_xp: 0.0,
    },
    Mission {
        ticket: "H0AP",
        name: "거프 저지",
        boss: "o02S",
        activation_tech: "R00H",
        grant: RewardGrant {
            y_et: 1,
            ..RewardGrant::ZERO
        },
        trait_points: 0,
        dig: 1,
        group_xp: 0.0,
    },
    Mission {
        ticket: "H0AR",
        name: "피카 처치",
        boss: "o02F",
        activation_tech: "R018",
        grant: RewardGrant {
            gold: 3_000,
            wood: 3,
            ..RewardGrant::ZERO
        },
        trait_points: 1,
        dig: 0,
        group_xp: 0.0,
    },
    Mission {
        ticket: "H0AT",
        name: "클리크 제압",
        boss: "o02K",
        activation_tech: "R00H",
        grant: RewardGrant {
            gold: 3_000,
            wood: 4,
            ..RewardGrant::ZERO
        },
        trait_points: 0,
        dig: 0,
        group_xp: 0.0,
    },
    Mission {
        ticket: "H0AO",
        name: "바제스 처치",
        boss: "o00J",
        activation_tech: "R00I",
        grant: RewardGrant {
            gold: 3_000,
            wood: 3,
            e018: 1,
            ..RewardGrant::ZERO
        },
        trait_points: 0,
        dig: 0,
        group_xp: 0.0,
    },
    Mission {
        ticket: "H0AQ",
        name: "폭군 와포루 처치",
        boss: "o02J",
        activation_tech: "R00H",
        grant: RewardGrant {
            wood: 1,
            e017: 1,
            ..RewardGrant::ZERO
        },
        trait_points: 0,
        dig: 0,
        group_xp: 0.0,
    },
];

/// The row for `ticket`, or `None` when the rawcode is not one of the seven.
pub fn mission_for(ticket: &str) -> Option<&'static Mission> {
    MISSIONS.iter().find(|mission| mission.ticket == ticket)
}

/// The row that spawns `boss` (`o00J` and so on), or `None`.
pub fn mission_for_boss(boss: &str) -> Option<&'static Mission> {
    MISSIONS.iter().find(|mission| mission.boss == boss)
}

/// The shared bodies every mission runs: `YZo`'s creation and both timers, the two timers'
/// callbacks, the one-shot stock row and the seven registrations.
pub fn body_cites() -> Vec<Cite> {
    vec![
        Cite::new(
            SCRIPT_FILE,
            83354,
            "call Kdt(13,$48304155,xNt)",
        ),
        Cite::new(
            SCRIPT_FILE,
            83358,
            "call Kdt(13,$4830414f,pNt)",
        ),
        Cite::new(
            SCRIPT_FILE,
            8561,
            "function YZo takes integer mZo,integer GZo,string rZo returns nothing",
        ),
        Cite::new(SCRIPT_FILE, 8581, "set gZo=CreateUnit(Player(6),GZo,RZo,XZo,270.)"),
        Cite::new(
            SCRIPT_FILE,
            8592,
            "call UnitAddAbility(gZo,$41393031)",
        ),
        Cite::new(
            SCRIPT_FILE,
            8593,
            "call SetUnitAbilityLevel(gZo,$41393031,mZo+1)",
        ),
        Cite::new(SCRIPT_FILE, 8611, "call TimerStart(Gg[uZo],60.,false,ql)"),
        Cite::new(SCRIPT_FILE, 8612, "call TimerStart(mg[uZo],.5,true,fl)"),
        Cite::new(SCRIPT_FILE, 19411, "call tso(Rg[PZo])"),
        Cite::new(SCRIPT_FILE, 19414, "set cg[PZo]=true"),
        Cite::new(SCRIPT_FILE, 37991, "if Npo(Rg[JZo]) then"),
        Cite::new(SCRIPT_FILE, 38011, "call vTo(Pg[JZo],wm)"),
    ]
}

/// One ticket's cites: its registration, its sold-unit callback, the `YZo` call and the reward
/// condition's payout lines.
pub fn cites(ticket: &str) -> Vec<Cite> {
    match ticket {
        "H0AO" => vec![
            Cite::new(SCRIPT_FILE, 83358, "call Kdt(13,$4830414f,pNt)"),
            Cite::new(SCRIPT_FILE, 55781, "function jZo takes nothing returns nothing"),
            Cite::new(
                SCRIPT_FILE,
                55786,
                "call YZo(vZo,$6f30304a,\"|cffff0000바제스|r 처치 : \")",
            ),
            Cite::new(SCRIPT_FILE, 13944, "function Ggo takes nothing returns nothing"),
            Cite::new(SCRIPT_FILE, 13951, "call CuF(Player(mgo),$bb8)"),
            Cite::new(SCRIPT_FILE, 13952, "call Z6F(Player(mgo),3)"),
            Cite::new(SCRIPT_FILE, 13953, "call XEt(Player(mgo),1)"),
        ],
        "H0AP" => vec![
            Cite::new(SCRIPT_FILE, 83357, "call Kdt(13,$48304150,ANt)"),
            Cite::new(SCRIPT_FILE, 64391, "function pZo takes nothing returns nothing"),
            Cite::new(
                SCRIPT_FILE,
                64396,
                "call YZo(WZo,$6f303253,\"|cffff0000거프|r 저지 : \")",
            ),
            Cite::new(SCRIPT_FILE, 26919, "function Rgo takes nothing returns nothing"),
            Cite::new(SCRIPT_FILE, 26926, "call yEt(Player(rgo),1)"),
            Cite::new(SCRIPT_FILE, 26927, "call DAo(Player(rgo),1,0)"),
        ],
        "H0AQ" => vec![
            Cite::new(SCRIPT_FILE, 83356, "call Kdt(13,$48304151,WNt)"),
            Cite::new(SCRIPT_FILE, 21619, "function NZo takes nothing returns nothing"),
            Cite::new(
                SCRIPT_FILE,
                21624,
                "call YZo(sZo,$6f30324a,\"|cffff0000와포루|r 처치 : \")",
            ),
            Cite::new(SCRIPT_FILE, 50644, "function eZo takes nothing returns nothing"),
            Cite::new(SCRIPT_FILE, 50651, "call mUt(Player(MZo),1)"),
            Cite::new(SCRIPT_FILE, 50652, "call Z6F(Player(MZo),1)"),
        ],
        "H0AR" => vec![
            Cite::new(SCRIPT_FILE, 83360, "call Kdt(13,$48304152,ONt)"),
            Cite::new(SCRIPT_FILE, 30185, "function UZo takes nothing returns nothing"),
            Cite::new(
                SCRIPT_FILE,
                30190,
                "call YZo(SZo,$6f303246,\"|cffff0000피카|r 처치 : \")",
            ),
            Cite::new(SCRIPT_FILE, 18586, "function Kgo takes nothing returns nothing"),
            Cite::new(SCRIPT_FILE, 18593, "call CuF(Player(Tgo),$bb8)"),
            Cite::new(SCRIPT_FILE, 18594, "call Z6F(Player(Tgo),3)"),
            Cite::new(SCRIPT_FILE, 18595, "call YbF(Player(Tgo),1)"),
        ],
        "H0AS" => vec![
            Cite::new(SCRIPT_FILE, 83359, "call Kdt(13,$48304153,vNt)"),
            Cite::new(SCRIPT_FILE, 8615, "function CZo takes nothing returns nothing"),
            Cite::new(
                SCRIPT_FILE,
                8620,
                "call YZo(kZo,$6f30324c,\"|cffff0000모리아|r 처치 : \")",
            ),
            Cite::new(SCRIPT_FILE, 20712, "function Mgo takes nothing returns nothing"),
            Cite::new(SCRIPT_FILE, 20719, "call CuF(Player(Ygo),$bb8)"),
            Cite::new(SCRIPT_FILE, 20720, "call Z6F(Player(Ygo),3)"),
            Cite::new(SCRIPT_FILE, 20721, "call hUt(Player(Ygo),1)"),
        ],
        "H0AT" => vec![
            Cite::new(SCRIPT_FILE, 83355, "call Kdt(13,$48304154,NNt)"),
            Cite::new(SCRIPT_FILE, 16156, "function IZo takes nothing returns nothing"),
            Cite::new(
                SCRIPT_FILE,
                16161,
                "call YZo(FZo,$6f30324b,\"|cffff0000클리크|r 제압 : \")",
            ),
            Cite::new(SCRIPT_FILE, 72115, "function ugo takes nothing returns nothing"),
            Cite::new(SCRIPT_FILE, 72122, "call CuF(Player(Zgo),$bb8)"),
            Cite::new(SCRIPT_FILE, 72123, "call Z6F(Player(Zgo),4)"),
        ],
        "H0AU" => vec![
            Cite::new(SCRIPT_FILE, 83354, "call Kdt(13,$48304155,xNt)"),
            Cite::new(SCRIPT_FILE, 63074, "function oZo takes nothing returns nothing"),
            Cite::new(
                SCRIPT_FILE,
                63079,
                "call YZo(fgo,$6f303244,\"|cffff0000깅|r 제압 : \")",
            ),
            Cite::new(SCRIPT_FILE, 53191, "function ggo takes nothing returns nothing"),
            Cite::new(SCRIPT_FILE, 53198, "call CuF(Player(Xgo),$5dc)"),
            Cite::new(SCRIPT_FILE, 53199, "call Z6F(Player(Xgo),2)"),
        ],
        _ => Vec::new(),
    }
}

/// The cites behind the shop row and the five activation grants.
pub fn gate_cites() -> Vec<Cite> {
    vec![
        Cite::new(
            SCRIPT_FILE,
            66166,
            "elseif Hfo==15 then",
        ),
        Cite::new(
            SCRIPT_FILE,
            66170,
            "call SetPlayerTechResearched(Player(Bfo),$52303047,1)",
        ),
        Cite::new(
            SCRIPT_FILE,
            68661,
            "call SetPlayerTechResearched(Player(mgt),$52303048,1)",
        ),
        Cite::new(
            SCRIPT_FILE,
            62247,
            "call SetPlayerTechResearched(Player(t0o),$52303049,1)",
        ),
        Cite::new(
            SCRIPT_FILE,
            62248,
            "call SetPlayerUnitAvailableBJ($48304151,false,Player(t0o))",
        ),
        Cite::new(
            SCRIPT_FILE,
            62313,
            "call SetPlayerTechResearched(Player(t0o),$52303138,1)",
        ),
        Cite::new(
            SCRIPT_FILE,
            62314,
            "call SetPlayerUnitAvailableBJ($4830414f,false,Player(t0o))",
        ),
        Cite::new(
            SCRIPT_FILE,
            28325,
            "call SetPlayerTechResearched(Player(L4F),$52303153,1)",
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_is_the_seven_w3u_useu_rows_in_order() {
        let tickets: Vec<&str> = MISSIONS.iter().map(|mission| mission.ticket).collect();
        assert_eq!(
            tickets,
            ["H0AS", "H0AU", "H0AP", "H0AR", "H0AT", "H0AO", "H0AQ"],
            "war3map.w3u h07A useu=H0AS,H0AU,H0AP,H0AR,H0AT,H0AO,H0AQ"
        );
        for mission in MISSIONS {
            assert_eq!(mission_for(mission.ticket), Some(&mission));
            assert_eq!(mission_for_boss(mission.boss), Some(&mission));
            assert!(!cites(mission.ticket).is_empty());
        }
    }

    #[test]
    fn every_ticket_is_free_and_pays_what_its_handler_pays() {
        // `AuF`/`Z6F` hex literals: $bb8 = 3000, $5dc = 1500.
        let by_ticket = |ticket: &str| mission_for(ticket).expect("ticket").grant;
        assert_eq!((by_ticket("H0AU").gold, by_ticket("H0AU").wood), (1_500, 2));
        assert_eq!((by_ticket("H0AT").gold, by_ticket("H0AT").wood), (3_000, 4));
        assert_eq!((by_ticket("H0AO").gold, by_ticket("H0AO").wood), (3_000, 3));
        assert_eq!((by_ticket("H0AR").gold, by_ticket("H0AR").wood), (3_000, 3));
        assert_eq!((by_ticket("H0AS").gold, by_ticket("H0AS").wood), (3_000, 3));
        assert_eq!((by_ticket("H0AQ").gold, by_ticket("H0AQ").wood), (0, 1));
        assert_eq!((by_ticket("H0AP").gold, by_ticket("H0AP").wood), (0, 0));
        // The wisp hands: `XEt` e018, `mUt` e017, `hUt` e016, `yEt` e0IX.
        assert_eq!(by_ticket("H0AO").e018, 1);
        assert_eq!(by_ticket("H0AQ").e017, 1);
        assert_eq!(by_ticket("H0AS").e016, 1);
        assert_eq!(by_ticket("H0AP").y_et, 1);
        assert_eq!(mission_for("H0AP").expect("거프").dig, 1);
        assert_eq!(mission_for("H0AR").expect("피카").trait_points, 1);
    }
}
