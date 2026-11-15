//! Source quest assignment: pool deal, swap-remove, one reroll per player, completion guard.
//!
//! This is a faithful port of `ordr/quest_source.py`, whose rules come from
//! `war3map-recovered.j`:
//!
//! ```text
//! :4898 function x5t takes player o5t,integer F5t returns nothing
//! :4899 local integer Q5t=Ts-1
//! :4900 local integer I5t=Mto(0,Q5t)
//! :4901 local integer s5t=es[I5t]
//! :4902 set es[I5t]=es[Q5t]
//! :4903 set Ts=Ts-1
//! :4904 call Dgo(s5t,o5t,F5t)
//! ```
//!
//! `A5t` pushes `Q000`..`Q016` in ascending order at :4932-:4965, and `Q017` only inside
//! `if rp[2]then` at :4966 (the 이세계 mode gate). `t5t` deals slots `0,1,2` in order
//! (:4906-:4913) and `A5t` calls it for `Player(0..3)` unconditionally (:5190-:5195).
//!
//! The reroll is `B1t` (sync `QUST_INDX` :83982), payload `slot 0..2`. It is rejected when
//! `Dk>=10` or the player has rerolled once or the slot is completed or the slot is empty
//! (`BA[l1t]==0`):
//!
//! ```text
//! :6645 if Dk>=10 or y1t<0 or y1t>=4 or w1t<0 or w1t>=3 or qA[y1t] or dA[l1t] or BA[l1t]==0 then
//! ```
//!
//! Accepted, it draws `Mto(0,Ts-1)` **first** (:6652), swap-removes that pool entry (:6653-:6655),
//! pushes the replaced code back (:6656-:6657), marks the player used (:6658) and assigns the new
//! code (:6659). Completion is guarded by `opo` (:8649-:8651): a handler may only complete the code
//! that currently occupies its own slot, so a swapped-out quest can never complete.
//!
//! # RNG contract
//!
//! The pool and reroll draw from [`SharedOi`], the same `OI` stream `Mto` uses for combat and the
//! rest of the core (`:4111-:4119`). There is no private quest RNG: the Python Step 25 separate
//! quest state was a defect and Step 26 removed it.
//!
//! A reroll keeps the pool size constant (one drawn, one pushed back), so the pool cannot empty:
//! the deal removes 12 of 18 and at most four rerolls each swap one entry. The empty-pool branch
//! therefore never advances the stream; it is kept as a contract check.

use crate::cite::Cite;
use crate::rng::SharedOi;
use crate::unpack::SCRIPT_FILE;

/// Pool size of the oracle (`POOL = tuple('Q%03d' % i for i in range(18))`).
pub const POOL_SIZE: usize = 18;

/// Quest slots per player (`t5t` loop bound `q1t=3`, :4907).
pub const SLOTS: usize = 3;

/// Players the map deals to (`exitwhen N5t>=4` at :5192).
pub const PLAYERS: usize = 4;

/// `B1t` rejects from round 10 on (`if Dk>=10`, :6645).
pub const SWAP_DEADLINE: u32 = 10;

/// The oracle's 18-code pool. `Q017` is gated by `rp[2]` in the map (:4966); the oracle ignores
/// that gate, so this list is the oracle contract, not the raw map pool. Use [`deal_cited`] for
/// the map-faithful 17/18 split.
pub const POOL: [&str; POOL_SIZE] = [
    "Q000", "Q001", "Q002", "Q003", "Q004", "Q005", "Q006", "Q007", "Q008", "Q009", "Q010", "Q011",
    "Q012", "Q013", "Q014", "Q015", "Q016", "Q017",
];

/// `Q000..Q016`, the codes pushed unconditionally at :4932-:4965. `Q017` is appended only when
/// `rp[2]` is on (:4966-:4969).
pub const POOL_CITED: [&str; POOL_SIZE - 1] = [
    "Q000", "Q001", "Q002", "Q003", "Q004", "Q005", "Q006", "Q007", "Q008", "Q009", "Q010", "Q011",
    "Q012", "Q013", "Q014", "Q015", "Q016",
];

/// One of the 18 source quests: its code, Korean name from the oracle's `SOURCE_QUESTS` table, and
/// the completion-handler line whose `opo` guard names the code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceQuest {
    pub code: &'static str,
    pub name: &'static str,
    /// Line of the handler's `opo(...)` guard, e.g. :64634 for `Q000`.
    pub completion_line: u32,
    /// Verbatim head of that guard, `opo($51303030` for `Q000`.
    pub completion_snippet: &'static str,
}

/// The oracle's 18 rows with the handler lines it records (`SOURCE_QUESTS`).
pub const SOURCE_QUESTS: [SourceQuest; POOL_SIZE] = [
    SourceQuest {
        code: "Q000",
        name: "고고학자",
        completion_line: 64634,
        completion_snippet: "opo($51303030",
    },
    SourceQuest {
        code: "Q001",
        name: "오늘만산다",
        completion_line: 51989,
        completion_snippet: "opo($51303031",
    },
    SourceQuest {
        code: "Q002",
        name: "목재수집",
        completion_line: 24937,
        completion_snippet: "opo($51303032",
    },
    SourceQuest {
        code: "Q003",
        name: "도박중독",
        completion_line: 64963,
        completion_snippet: "opo($51303033",
    },
    SourceQuest {
        code: "Q004",
        name: "도박실패(하급)",
        completion_line: 22502,
        completion_snippet: "opo($51303034",
    },
    SourceQuest {
        code: "Q005",
        name: "도박실패(중급)",
        completion_line: 69784,
        completion_snippet: "opo($51303035",
    },
    SourceQuest {
        code: "Q006",
        name: "도박실패(고급)",
        completion_line: 74361,
        completion_snippet: "opo($51303036",
    },
    SourceQuest {
        code: "Q007",
        name: "MVP 선정",
        completion_line: 27392,
        completion_snippet: "opo($51303037",
    },
    SourceQuest {
        code: "Q008",
        name: "유닛조합(초월)",
        completion_line: 13879,
        completion_snippet: "opo($51303038",
    },
    SourceQuest {
        code: "Q009",
        name: "유닛조합(불멸)",
        completion_line: 73538,
        completion_snippet: "opo($51303039",
    },
    SourceQuest {
        code: "Q010",
        name: "유닛조합(영원)",
        completion_line: 32013,
        completion_snippet: "opo($51303130",
    },
    SourceQuest {
        code: "Q011",
        name: "유닛조합(제한)",
        completion_line: 78235,
        completion_snippet: "opo($51303131",
    },
    SourceQuest {
        code: "Q012",
        name: "유닛조합(왜곡)",
        completion_line: 11741,
        completion_snippet: "opo($51303132",
    },
    SourceQuest {
        code: "Q013",
        name: "유닛조합(아이템)",
        completion_line: 18742,
        completion_snippet: "opo($51303133",
    },
    SourceQuest {
        code: "Q014",
        name: "콰트로",
        completion_line: 16045,
        completion_snippet: "opo($51303134",
    },
    SourceQuest {
        code: "Q015",
        name: "트리플",
        completion_line: 30403,
        completion_snippet: "opo($51303135",
    },
    SourceQuest {
        code: "Q016",
        name: "리사이클",
        completion_line: 8656,
        completion_snippet: "opo($51303136",
    },
    SourceQuest {
        code: "Q017",
        name: "유닛조합(신비)",
        completion_line: 64849,
        completion_snippet: "opo($51303137",
    },
];

/// Dealt quest state: 3 slots per player, the live pool, and the per-player reroll flag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuestState {
    pool: Vec<&'static str>,
    assigned: Vec<Option<&'static str>>,
    done: Vec<bool>,
    swap_used: Vec<bool>,
    players: usize,
}

impl QuestState {
    /// The oracle deal: 18-code [`POOL`], `players` players, three slots each, in
    /// `Player(0..players)` then slot `0,1,2` order (:5190-:5195, :4906-:4913).
    pub fn deal(roll: &mut SharedOi, players: usize) -> Self {
        Self::deal_codes(roll, players, &POOL)
    }

    /// The map-faithful deal: `Q017` joins the pool only when `isekai` (`rp[2]`, :4966).
    pub fn deal_cited(roll: &mut SharedOi, players: usize, isekai: bool) -> Self {
        if isekai {
            Self::deal(roll, players)
        } else {
            Self::deal_codes(roll, players, &POOL_CITED)
        }
    }

    /// Deal from an explicit code list; `Dgo` sets `BA` and clears `dA` (:4890-:4891).
    pub fn deal_codes(roll: &mut SharedOi, players: usize, codes: &[&'static str]) -> Self {
        let mut state = Self {
            pool: codes.to_vec(),
            assigned: vec![None; players * SLOTS],
            done: vec![true; players * SLOTS],
            swap_used: vec![false; players],
            players,
        };
        for player in 0..players {
            for slot in 0..SLOTS {
                let code = state.draw(roll);
                state.assign(code, player, slot);
            }
        }
        state
    }

    /// `x5t` :4898-:4905: `Mto(0,Ts-1)`, take `es[i]`, move the tail into `i`, `Ts--`.
    ///
    /// `SharedOi::mto` is bounded to `[0, q]` after the guarded modulo, so the guard below only
    /// rejects an empty pool; it never fires after a deal.
    pub fn draw(&mut self, roll: &mut SharedOi) -> Option<&'static str> {
        let q = self.pool.len().checked_sub(1)?;
        let index = roll.mto(0, q as i32);
        let index = usize::try_from(index).ok().filter(|value| *value <= q)?;
        let code = self.pool[index];
        self.pool[index] = self.pool[q];
        self.pool.pop();
        Some(code)
    }

    fn assign(&mut self, code: Option<&'static str>, player: usize, slot: usize) {
        let index = player * SLOTS + slot;
        self.assigned[index] = code;
        // `set dA[..]=false` (:4891); a failed (empty-pool) deal is the oracle's contract path.
        self.done[index] = code.is_none();
    }

    /// The slot's code, `None` when the slot is empty.
    pub fn slot(&self, player: usize, slot: usize) -> Option<&'static str> {
        self.assigned.get(player * SLOTS + slot).copied().flatten()
    }

    /// The player's three slots in order.
    pub fn slots(&self, player: usize) -> [Option<&'static str>; SLOTS] {
        [0, 1, 2].map(|slot| self.slot(player, slot))
    }

    /// Codes still in the pool, in the map's array order (`es[0..Ts]`).
    pub fn pool(&self) -> &[&'static str] {
        &self.pool
    }

    /// `qA[p]`: the player's one reroll has been spent (:6658).
    pub fn swap_used(&self, player: usize) -> bool {
        self.swap_used.get(player).copied().unwrap_or(false)
    }

    /// Whether the player's slot is completed (`dA[p*3+slot]`).
    pub fn is_done(&self, player: usize, slot: usize) -> bool {
        self.done
            .get(player * SLOTS + slot)
            .copied()
            .unwrap_or(true)
    }

    /// `opo` :8649-:8651: only the code currently in the slot may complete.
    pub fn opo(&self, code: &str, player: usize, slot: usize) -> bool {
        self.slot(player, slot) == Some(code)
    }

    /// The exact `B1t` rejection matrix (:6645): `Dk>=10` or out-of-range player/slot, or the
    /// player already rerolled, or the slot is completed, or the slot is empty.
    pub fn can_swap(&self, slot: usize, round: u32, player: usize) -> bool {
        player < self.players
            && slot < SLOTS
            && round < SWAP_DEADLINE
            && !self.swap_used[player]
            && !self.done[player * SLOTS + slot]
            && self.assigned[player * SLOTS + slot].is_some()
    }

    /// `B1t` :6636-:6660. Draw before pushing the replaced code back; no cost; no OI step on a
    /// rejection. Returns whether the reroll happened.
    pub fn swap(&mut self, roll: &mut SharedOi, slot: usize, round: u32, player: usize) -> bool {
        if !self.can_swap(slot, round, player) {
            return false;
        }
        let index = player * SLOTS + slot;
        let old = self.assigned[index];
        let new = self.draw(roll);
        if let Some(old) = old {
            self.pool.push(old);
        }
        self.swap_used[player] = true;
        self.assign(new, player, slot);
        true
    }

    /// The slot holding `code` for `player`, if any.
    pub fn slot_of(&self, code: &str, player: usize) -> Option<usize> {
        (0..SLOTS).find(|slot| self.slot(player, *slot) == Some(code))
    }

    /// `env._quest_slot_done`: complete the code once, only in its own slot (`opo`).
    pub fn complete(&mut self, code: &str, player: usize) -> bool {
        let Some(slot) = self.slot_of(code, player) else {
            return false;
        };
        if self.done[player * SLOTS + slot] {
            return false;
        }
        self.done[player * SLOTS + slot] = true;
        true
    }
}

/// The autonomous-only mask rows this module owns, in the order `env.py:835-853` emits the
/// sub-keys: nine `select_wisp:<raw>` rows (needing a use in hand), one `recycle:<uid>` per
/// `A09G` carrier, and `quest_swap:<slot>` for slots 0..2 when a state was dealt.
///
/// The bare `select_wisp`/`recycle`/`quest:<code>` keys already exist in the compat mask; the
/// oracle overwrites their values in place, and `Mask::status` returns the first match, so the
/// caller must change those three status expressions rather than append duplicates. See the
/// recommended `env.rs` diff in the lane report.
///
/// `recycle_uids` are the units carrying `A09G` (`US.has_ability(a, 'A09G')`), which is the
/// oracle's own filter; the caller owns that lookup. The production mask passes an empty slice
/// unless `EpisodeConfig::sell_units` is set: the oracle keeps the mechanic modelled but does not
/// sell (`ordr/episode.py:604-608`, `SELL_SHIPS = False`) because selling measured a regression
/// on every difficulty.
pub fn autonomous_action_rows(
    terminated: bool,
    select_wisps: i64,
    recycle_uids: &[u32],
    quest: Option<&QuestState>,
    round: u32,
) -> Vec<(String, bool)> {
    let mut rows: Vec<(String, bool)> = Vec::new();
    let can_select = !terminated && select_wisps > 0;
    for raw in crate::episode::UV_RAWS {
        rows.push((format!("select_wisp:{raw}"), can_select));
    }
    for uid in recycle_uids {
        rows.push((format!("recycle:{uid}"), !terminated));
    }
    if let Some(quest) = quest {
        for slot in 0..SLOTS {
            rows.push((
                format!("quest_swap:{slot}"),
                !terminated && quest.can_swap(slot, round, 0),
            ));
        }
    }
    rows
}

/// The citations this module encodes, with verbatim snippets.
pub fn cites() -> Vec<Cite> {
    vec![
        Cite::new(
            SCRIPT_FILE,
            4898,
            "function x5t takes player o5t,integer F5t returns nothing",
        ),
        Cite::new(SCRIPT_FILE, 4900, "local integer I5t=Mto(0,Q5t)"),
        Cite::new(SCRIPT_FILE, 4901, "local integer s5t=es[I5t]"),
        Cite::new(SCRIPT_FILE, 4902, "set es[I5t]=es[Q5t]"),
        Cite::new(SCRIPT_FILE, 4903, "set Ts=Ts-1"),
        Cite::new(
            SCRIPT_FILE,
            4906,
            "function t5t takes player d1t returns nothing",
        ),
        Cite::new(SCRIPT_FILE, 4911, "call x5t(d1t,f1t)"),
        Cite::new(SCRIPT_FILE, 5193, "call t5t(Player(N5t))"),
        Cite::new(SCRIPT_FILE, 4932, "set es[Ts]=$51303030"),
        Cite::new(SCRIPT_FILE, 4966, "if rp[2]then"),
        Cite::new(
            SCRIPT_FILE,
            6645,
            "if Dk>=10 or y1t<0 or y1t>=4 or w1t<0 or w1t>=3 or qA[y1t] or dA[l1t] or BA[l1t]==0 then",
        ),
        Cite::new(SCRIPT_FILE, 6652, "set V1t=Mto(0,a1t)"),
        Cite::new(SCRIPT_FILE, 6653, "set H1t=es[V1t]"),
        Cite::new(SCRIPT_FILE, 6656, "set es[Ts]=D1t"),
        Cite::new(SCRIPT_FILE, 6658, "set qA[y1t]=true"),
        Cite::new(SCRIPT_FILE, 6659, "call Dgo(H1t,b1t,w1t)"),
        Cite::new(
            SCRIPT_FILE,
            8649,
            "function opo takes integer qAo,integer fAo,integer tpo returns boolean",
        ),
        Cite::new(SCRIPT_FILE, 8650, "return BA[fAo*3+tpo]==qAo"),
        Cite::new(SCRIPT_FILE, 83982, "call AcF(\"QUST_INDX\",Ppt)"),
        Cite::new(SCRIPT_FILE, 4890, "set BA[GetPlayerId(ygo)*3+wgo]=bgo"),
        Cite::new(SCRIPT_FILE, 4891, "set dA[GetPlayerId(ygo)*3+wgo]=false"),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pool_is_eighteen_ascending_codes() {
        assert_eq!(POOL.len(), 18);
        assert_eq!(POOL[0], "Q000");
        assert_eq!(POOL[17], "Q017");
        assert_eq!(POOL_CITED.len(), 17);
        assert_eq!(POOL_CITED[16], "Q016");
    }

    #[test]
    fn opo_is_slot_scoped() {
        let mut roll = SharedOi::new(1);
        let state = QuestState::deal(&mut roll, 4);
        let code = state.slot(0, 0).expect("first slot is dealt");
        assert!(state.opo(code, 0, 0));
        assert!(!state.opo(code, 0, 1));
        assert!(!state.opo("Q999", 0, 0));
    }
}
