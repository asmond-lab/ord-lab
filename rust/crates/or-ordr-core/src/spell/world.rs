//! The world view a handler sees: [`Body`], [`WorldUnit`], [`Effect`], the [`WorldHost`]
//! struct, and the body/lane keys effects address units by.

use super::*;

/// Copy-on-write `Arc<BTreeSet<String>>` wrapper for unit classification words (`utyp`, `targ:*`,
/// `invulnerable`, `hero`, `sapper`), paired with precomputed `targets_allow` bitmasks so target
/// checks run in O(1) bitwise operations with zero heap allocations.
#[derive(Debug, Clone, Default)]
pub struct ClassSet {
    inner: Arc<BTreeSet<String>>,
    targ_bits: u16,
    class_bits: u8,
}

impl PartialEq for ClassSet {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.inner, &other.inner) || self.inner == other.inner
    }
}

impl Eq for ClassSet {}

const TARG_HAS_ANY: u16 = 1 << 15;

#[inline]
fn class_word_bits(word: &str) -> (u16, u8) {
    if let Some(t) = word.strip_prefix("targ:") {
        let bit = match t {
            "air" => 1 << 0,
            "ground" => 1 << 1,
            "structure" => 1 << 2,
            "ward" => 1 << 3,
            "item" => 1 << 4,
            "tree" => 1 << 5,
            "wall" => 1 << 6,
            "debris" => 1 << 7,
            "decoration" => 1 << 8,
            "bridge" => 1 << 9,
            _ => 0,
        };
        return (TARG_HAS_ANY | bit, 0);
    }
    let cbit = match word {
        "invulnerable" => 1 << 0,
        "hero" => 1 << 1,
        "mechanical" => 1 << 2,
        "sapper" => 1 << 3,
        "ancient" => 1 << 4,
        _ => 0,
    };
    (0, cbit)
}

impl ClassSet {
    pub fn new(set: BTreeSet<String>) -> Self {
        let mut targ_bits = 0u16;
        let mut class_bits = 0u8;
        for w in &set {
            let (tb, cb) = class_word_bits(w);
            targ_bits |= tb;
            class_bits |= cb;
        }
        Self {
            inner: Arc::new(set),
            targ_bits,
            class_bits,
        }
    }

    pub fn insert(&mut self, value: String) -> bool {
        let (tb, cb) = class_word_bits(&value);
        self.targ_bits |= tb;
        self.class_bits |= cb;
        Arc::make_mut(&mut self.inner).insert(value)
    }

    pub fn clear(&mut self) {
        self.targ_bits = 0;
        self.class_bits = 0;
        Arc::make_mut(&mut self.inner).clear();
    }
}

impl std::ops::Deref for ClassSet {
    type Target = BTreeSet<String>;

    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}

impl From<BTreeSet<String>> for ClassSet {
    fn from(set: BTreeSet<String>) -> Self {
        Self::new(set)
    }
}

impl FromIterator<String> for ClassSet {
    fn from_iter<I: IntoIterator<Item = String>>(iter: I) -> Self {
        Self::new(iter.into_iter().collect())
    }
}

/// Which simulated body a world unit is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Body {
    Army(u32),
    Lane(usize),
    Stage,
}

/// One unit as the episode presents it to a handler.
#[derive(Debug, Clone)]
pub struct WorldUnit {
    pub body: Body,
    /// Stable VM identity (see [`body_key`]; lane rows key by their spawn id).
    pub key: u64,
    pub type_id: i32,
    pub owner: i32,
    pub x: f32,
    pub y: f32,
    pub facing: f32,
    pub life: f32,
    pub max_life: f32,
    /// Whether `life`/`max_life` are modelled (lane rows, the stage, non-hero army units with a
    /// known pool); a life read of any other unit is unmodelled.
    pub life_known: bool,
    pub abilities: crate::jass_vm::AbilityMap,
    /// `utyp` classification words (`ancient`, `mechanical`, ...) plus `hero` for hero types.
    pub classes: ClassSet,
    /// Current and maximum mana when the episode models this body's pool (non-hero army units),
    /// `None` otherwise (a read is then unmodelled).
    pub mana: Option<(f32, f32)>,
    /// Dummy-cast buffs active on this body, by buff id (0 = a stun with no `abuf`). Readable ids
    /// are also in `abilities`.
    pub buffs: BTreeMap<i32, Buff>,
    /// FOUNDATION checkpoint 18: a hero body's level and current STR/AGI/INT (the level's natural
    /// attribute plus permanent script changes, `hero::HeroStats::attribute`); `None` otherwise.
    pub hero: Option<(i32, [i64; 3])>,
    /// FOUNDATION checkpoint 26: the body's current order as the port can claim it
    /// (`GetUnitCurrentOrder`, common.j :19184).
    ///
    /// `Some(id)` is the order the engine holds for this body *as far as the port can establish it*:
    /// the last order the script itself wrote to it (851993 `holdposition`), or 0 when it has
    /// written none. 0 is not a placeholder: the port issues no attack order to a body - its lane
    /// and stage attacks are the engine's auto-acquired attack - and the engine answers 0 for a unit
    /// attacking on acquisition (`engine-external:hive-getunitcurrentorder`: the thread's own test
    /// prints `GetUnitCurrentOrder(GetAttacker())` inside `EVENT_PLAYER_UNIT_ATTACKED` and gets 0;
    /// the same thread, and Hive 84533, also give 0 for a unit with no order at all).
    ///
    /// `None` means the port cannot claim one: an army body the episode is walking under the
    /// player's own order (the engine would answer that order's id, `move` 851986 or `smart`
    /// 851971), or a lane row, whose walk is the lane model rather than an order. A read of such a
    /// body stays unmodelled instead of answering a value the port does not hold.
    pub order: Option<i32>,
    /// FOUNDATION checkpoint 55: the **target** of that order, when the script named one - a world
    /// body's key (`body_key`/`lane_key`) from `IssueTargetOrder(body,"attack",target)`. The engine
    /// keeps the explicit `goalentity` "while legal" (`engine-external:attack-order`); the episode
    /// holds it per body key (`EpisodeState::spell_body_order_goals`) and presents it here, and an
    /// order without one (a `holdposition`, a player order) clears it.
    pub order_target: Option<u64>,
    /// FOUNDATION checkpoint 22: the unit's `SetUnitUserData` slot (common.j :19417: "This value is
    /// not used by any standard mechanisms in Warcraft III nor in the blizzard.j"), as the episode
    /// last saw it. A write during a dispatch comes back as [`Effect::UserData`].
    pub user_data: i32,
    /// FOUNDATION checkpoint 26: the body's acquisition range (`GetUnitAcquireRange`, common.j
    /// :17065), the type's own `uacq` or its base weapon row ([`crate::episode::MapData::spell_acquire_range`]).
    /// `None` when neither carries it (a weaponless base such as `ewsp`, which is what every script
    /// dummy is), so the read stays unmodelled instead of guessing.
    pub acquire_range: Option<f32>,
    /// FOUNDATION checkpoint 22: the type's own `umvs` movement speed (`war3map.w3u"), `None`
    /// when the type does not override it - then the base SLK row the .w3x does not carry decides
    /// the speed. Checkpoint 34 carries that row ([`SpellLayer::speeds`], the parent's
    /// `UnitBalance.slk` `spd`) and answers it under [`Caps::speed_base`]; a parent outside the 16
    /// base rows still rolls back instead of guessing.
    pub move_speed: Option<f32>,
    /// FOUNDATION checkpoint 28: the body's propulsion window in **radians**, the unit of
    /// `GetUnitPropWindow` (common.j :17073-:17079). It is the type's own `war3map.w3u` `uprw`
    /// (degrees) or its parent's `propWin` ([`crate::unit::BASE_PROP_WINDOW_ROWS`]) - both degrees,
    /// converted at the read - and the episode's last `SetUnitPropWindow` write wins over it
    /// ([`Effect::PropWindow`]). The map itself uses the value as a per-unit busy flag: it writes
    /// 64° while a scripted animation runs and tests `*bj_RADTODEG != 64.` before starting one.
    pub prop_window: Option<f32>,
    /// FOUNDATION checkpoint 29: the body's **default** propulsion window in **degrees**, the unit
    /// `GetUnitDefaultPropWindow` (common.j :17098-:17108) answers: the type's own `uprw`, else the
    /// parent's `propWin`, with no script write applied (that is [`WorldUnit::prop_window`]).
    /// Nothing in this script reads it; it is carried so the native answers the row instead of
    /// staying half-modelled. See [`Caps::default_values`].
    pub prop_window_default: Option<f32>,
    /// FOUNDATION checkpoint 48: the body's **total** armour, `BlzGetUnitArmor`'s answer (common.j
    /// :27000: "Returns TOTAL amount of armor a unit has, including bonus (green) armor from auras,
    /// buffs, agility and items"). `Some` for a lane row
    /// ([`EpisodeState::lane_armor`] - the row's own number, its `A04M`/`A04N`/`A04O`/`A04P`
    /// ladders, an armour-cut buff and any dummy's `AHad` aura covering it) and for the stage body
    /// (`EpisodeState::story_armor`, the stage's `udef` plus its techs); `None` for an army body,
    /// whose defence the port prices nowhere, so a read of one stays unmodelled rather than
    /// answering a number the port does not use.
    pub armor: Option<f64>,
}

/// Handlers whose dispatch never reached an unmodelled native over the sample
/// (`tests::sampled_dispatch_is_clean_for_exactly_these_handlers`: 100 attacks on a lane row and 100
/// on the stage, each at initial and at full army mana, timers run 30 s after each), measured under
/// [`LAYER_CAPS`]. With the statically complete handlers these are the handlers the episode
/// dispatches. A handler outside the set keeps its fixed `SKILL_ROWS` proc for every attack: falling
/// back only on the attacks whose path rolled back would make the fallback conditional on the
/// handler's own draws (a proc branch that rolls back re-rolls the fixed proc, squaring its chance).
///
/// Checkpoint 16 measured this set under `Caps::PINNED` (54). Checkpoint 22 measured it again under
/// `Caps::CP22` and found 73: the 19 added by the unit-event and body-state natives are `h01Y`,
/// `h02Q`, `h02T`, `h02X`, `h02Y`, `h03S`, `h043`, `h04I`, `h04U`, `h05D`, `h077`, `h07I`, `h07R`,
/// `h08I`, `h09X`, `h0BI`, `h0BQ`, `h0C8`, `h0CP`. Checkpoint 23 measured it under `Caps::CP23`
/// (which the layer dispatched with up to checkpoint 24) and found 78: `H093`, `H0BV`, `h08P`,
/// `h09Q` and `h0CM` are the five the trigger-object answers and `IsUnitOwnedByPlayer` added.
/// Checkpoint 24 re-measured under `Caps::CP24` and found the same 78: the stage-script answers
/// (`CreateUnit` of a stage body, `A904`/`A04Q` on one, `GetPlayerController`) are not on any
/// on-attack handler's path, so the batch's value is the stage body's real subscription, not more
/// dispatched handlers. Checkpoint 25 re-measured under `Caps::CP25` and found **80**: the order-id
/// arms close every `OrderId` rollback the sample used to hit, and the by-id decoder (which now
/// names the ids the script itself computed, not just the six registered engine orders) lets two
/// more handlers finish - `H0CL` and `h00U`, both of which ride the `frostarmor`/`bloodlust` by-id
/// casts the port already models. Every other handler that names a checkpoint-25 native still
/// reaches a native the port does not model (`GetUnitCurrentOrder` of a body, an attribute-bonus
/// read, an unmodelled dummy base), so it stays out. Checkpoint 26 re-measured under `Caps::CP26`
/// and found **81**: the body's current order (`GetUnitCurrentOrder` of an army body) and its
/// acquisition range (`GetUnitAcquireRange`, the read on the next line of `fPt` :5224) close every
/// rollback of that pair - `h09V` is the one handler they finish. The eleven handlers that name the
/// pair but still roll back (the metamorphosis family) move far further than before - `F0t` :11068
/// from 0 to 360 of 400, `sGo` from 0 to 336, `Lbt` :19433 and `Lit` from 0 to 200 - and stop at the
/// next real model: the body's own `IssueImmediateOrder(u,"metamorphosis")`, a unit replacement.
/// Checkpoint 27 modelled that replacement (the `AEme` row's other form, its `ahdu` duration and
/// its `amcs` cost) and re-measured under `Caps::CP27`, finding **82**: `H091` (`Lbt` :19433) is the
/// one handler the cast finishes - its every rollback was `IssueImmediateOrder metamorphosis`.
/// Every other handler that named the cast moves deeper but still stops on something else: `H09E`
/// (`Qat` :25178) 140 -> 280 on `GetHeroStr with bonuses` and `UnitAddAbility A0CH on a dummy`,
/// `H0B2` (`UxF` :30838) 176 -> 193 on a timer's `GetUnitMoveSpeed`/null location, `H0BL` (`g6o`
/// :52419) now runs its cast branch and stops on `GetItemCharges`, and the four `xPF` :76810 bodies
/// (`H0BD`/`H0BE`/`H0BZ`/`H0C0`) reach their post-cast `TriggerExecute` machine, whose timers hit
/// `BlzPauseUnitEx of a world unit` and `UnitAddAbility A16L on a dummy`. The census no longer
/// names the metamorphosis order at all. Checkpoint 28 answered two natives and re-measured under
/// `Caps::CP28`, finding **84**: `H05N` and `H0A5` (one `lWF` :58764 body, whose only rollback was
/// `MathRound of an exact half` in a timer) are the two the `MathRound` tie finishes. Two things
/// left the census without finishing a handler - the prop window (H090 0 -> 270, h02U 0 -> 310,
/// h03L 0 -> 360, h0CI 0 -> 284) and the tie itself (h032, h040, h09Y stop on a dummy base they had
/// never reached) - which is the same *depth* shape the earlier checkpoints recorded. Checkpoint 29
/// answered the default-value pair, the three level-carrying row writes on a body (`A04P`, `A04R`,
/// `A11S`) and a body's `PauseUnit`/`BlzPauseUnitEx`, and re-measured under `Caps::CP29`, finding
/// **92**: `h012`, `h058`, `h07Z` (their only stop was a body's pause), `h06T` (`A04R`), `h07L`
/// (`A04R`), `h07J` and `h08G` (`A11S`), and `h0BF` are the eight. Nothing dropped.
/// Checkpoint 30 answered the hero base's `targType` (`Hvwd`), the bear-form pair's two level natives
/// (`UnitRemoveAbility`, `IncUnitAbilityLevel`) with the four rows they level, and the `AUin` point
/// cast, and re-measured under `Caps::CP30`, finding **146**: `H08E`, `H097`, `H098`, `H09B`, `H09I`,
/// `H0B1`, `H0BD`, `H0BE`, `H0BK`, `H0BX`, `H0BY`, `H0BZ`, `H0C0`, `h01V`, `h02A`, `h02B`, `h02C`,
/// `h02W`, `h02Z`, `h030`, `h035`, `h03A`, `h03L`, `h03O`, `h03V`, `h041`, `h047`, `h048`, `h04G`,
/// `h059`, `h05C`, `h05F`, `h06U`, `h06V`, `h081`, `h08F`, `h09J`, `h09U`, `h0A1`, `h0BB`, `h0BM` are the
/// 41 the batch finishes, and nothing dropped; the dummy-facing lever (§4) then adds `h087` and
/// `h0B7`, for **148** (probe run 43730492143). The checkpoint-29 column of the same run reads 105,
/// not checkpoint 29's 92: the ability tables (`casts`, `dummy_kits`, the presented `uabi`) are not
/// behind a [`Caps`] field - the shape checkpoint 17's four bases also had - so the 34 dummy types
/// whose only ability is an `AUin` row open under every configuration, and the 13 handlers that
/// column gains (`H08Y`, `H09G`, `H09H`, `h01Q`, `h032`, `h046`, `h04E`, `h08Q`, `h09Y`, `h0A0`,
/// `h0A3`, `h0CD`, `h0CK`) are the ones whose dummy the table now admits. The set is pinned exactly because that is a measurement, not an assumption.
/// Checkpoint 31 answered a world body's `berserk` cast (`Absk`), an `AOae` aura row on a script
/// dummy (an area the lane walk reads) and the `stop` order, and re-measured under `Caps::CP31`,
/// finding **153**: `h03B` (`CBt` :7739, `A06N`), `h03Z` (`tht` :70912, `A0GF`), `h09M` (`t1o`
/// :70129) and `h0CE` (`F1o` :11114) (both `A109`) are the four the aura finishes, and `h02E`
/// (`Mjo` :20743) is the one `stop` finishes. Nothing dropped. The handlers the same levers moved
/// deeper rather than finishing are the depth shape every checkpoint since 25 recorded: `h02U`
/// (`wAF` :74534) 346 -> 346 but its 54 failures are now the timer's `SetUnitX of a world unit`
/// instead of the berserk order, `H090` (`xpF` :77495) 306 -> 346 likewise, `h0AV` (`XHt` :32906)
/// 174 -> 200 on `dreadlordinferno out of range`, `H095` (`Eht` :10670) 166 -> 364 on
/// `IsUnitInRangeLoc`, `H09E` (`Qat` :25178) 280 -> 348 on `GetHeroStr with bonuses`, and `h03N`
/// (`p6o` :64034) 180 -> 200 on `A0GN`, the `AHad` armour aura the dummy still carries. Two aura
/// carriers stay refused for a reason this checkpoint could not close: `h00P` (`OYo` :22944,
/// `e00K`) and `h02P` (`oYo` :63034, `e03Y`) create the carrier with **no timed life**, and the
/// script can still remove such a unit later (57 `RemoveUnit` sites, several on stored handles), so
/// the port refuses instead of giving it an unbounded area.
/// Checkpoint 32 answered `IsUnitInRangeLoc` (the collision term included), the three hero attribute
/// reads with `includeBonuses`, and the creation of a dummy whose kit carries an order-only active
/// (`e01J`'s `AHtb`/`AUcs`), and re-measured under `Caps::CP32`, finding **166**: `H095` (`Eht`
/// :10670) is the one `IsUnitInRangeLoc` finishes (its 36 rollbacks were the flying dummy's 60-unit
/// test); `H09A`/`H0AY` (`XOo` :33047, a timer), `H09D` (`vat` :74001), `H09E` (`Qat` :25178),
/// `H0AB` (`gJF` :52632) and `H0AE` (`PJF` :24130) are the six hero-bonus reads; and `h03M` (`J4o`
/// :16644), `h03Y`/`h076` (`fvo` :52165), `h05I` (`Oio` :23399), `h0A6` (`tmF` :71034) and `h0BC`
/// (`nAF` :61401) are the six handlers whose only rollback was the `e01J` creation. `h029` (`ioF`
/// :55337) does **not** finish: it is one of the two `e01J` sites that order the dummy, and its
/// `carrionswarm` is now refused at the order (`timer:IssuePointOrderLoc carrionswarm on an ability
/// the port does not model`), which is the honest place to stop rather than dropping a 6000-damage
/// wave. Nothing dropped, and the checkpoint-31 column of the same run still reads 153, so every new
/// answer is behind its own [`Caps`] field.
/// Checkpoint 33 answered the player-state pair (`GetPlayerState`/`SetPlayerState` over the two money
/// counters), a runtime `UnitAddAbility` of an order-only row on a dummy, and made a null location
/// read as the map origin, and re-measured under `Caps::CP33`, finding **168**: `h0AC` (`Gso` :14248)
/// is the one handler whose only rollback was `GetPlayerState` (:14264, the attacker's lumber), and
/// `H08Z` (`KtF` :18790) the one whose dummy is given `A0UE` - an `AHtb` row, already an order-only
/// base, but written by `UnitAddAbility` instead of carried in `uabi`, which is the write this
/// checkpoint admits. Nothing dropped. The other handlers the three answers move are the depth shape
/// every checkpoint since 25 recorded: `h04Q` (`oGt` :62764) now stops at `GetItemCharges` (:61557),
/// `H0B2`/`H0B3` (`UxF` :30838, `cxF` :38588) at a `GetUnitMoveSpeed` of a type with no `umvs`,
/// `h04B` (`FFF` :11827) at `SetUnitMoveSpeed` and the `h0BH` dummy, and `h06A` (`typF` :78547) at the
/// `e0MB` dummy its timer creates.
/// Checkpoint 37 answered `SetUnitX`/`SetUnitY` of an **army body** (`Caps::body_motion`), the two
/// ladder rows `lEt`/`HEt` stack and the `Aegr` row `OUt` stacks (`Caps::lane_stacks`), and two
/// presentation natives (`BlzSetUnitFacingEx`, `SetUnitLookAt`/`ResetUnitLookAt`,
/// `Caps::facing_ex`/`Caps::unit_look`), and re-measured under `Caps::CP37`, finding **194**:
/// `h09N` (`lgt` :58959), `h09W` (`Ogo` :23368), `h0A2` (`X3o` :32699) and `h0CB` (`vFo` :73681) are
/// the four the body's move finishes (the first three were 308/396/368 of 400 and `h0CB` 0, each
/// stopping on that one native), `h031` (`kWo` :56723), `h03X` (`gRo` :52948), `h05E` (`DBt` :9015),
/// `h07M`/`h0BW` (`Qko` :25346) and `h0AD` (`pko` :64648) the six the `A04N`/`A04O`/`A04Q` writes
/// finish, and `h057` (`AiF` :6263) the one the bone-look pair finishes. Nothing dropped. The
/// handlers the same levers moved deeper rather than finishing are the depth shape every checkpoint
/// since 25 recorded: `h06H` (`rTt` :68504) 0 -> 0, now on `IssueTargetOrder attack to a world unit`
/// and `KillUnit of a world unit` instead of the move; `h067` (`vUF` :73878) 274 -> 356 and `h0AF`
/// 275 -> 357 on the `h04O`/`h088` dummies their timers create; and `H090` (`xpF` :77495) /
/// `h02U` (`wAF` :74534) still 346, their 54 rollbacks now the same timer's `SetUnitX on a lane
/// body` (a lane row walks a one-number track, so the write stays refused).
/// Checkpoint 38 answered `UnitCountBuffsEx` over the port's own buff store (`Caps::buff_count`), the
/// floating-text family (`Caps::text_tag`), the `AHad` armour aura a script dummy may carry
/// (`Caps::armor_aura`) and `UNIT_TYPE_SAPPER` in the `IsUnitType` table, and re-measured under
/// `Caps::CP38`, finding **200**: `H092` (`Y4o` :33365), `H094` (`bso` :37457) and `h09O` (`WEF`
/// :31846) are the three the count and the text tags finish, `h03N` (`p6o` :64034) and `h0CI` (`SVo`
/// :27581) the two the `A0GN`/`A0H9` armour-aura writes finish (`:64066`, `:27581` are the
/// `UnitAddAbility` sites), and `H0AA` (`mJF` :60532) the one `UNIT_TYPE_SAPPER` finishes. Nothing
/// dropped. The same run shows the answers' depth effect on the rest: `H0CO` (`dEo` :38823) goes
/// 0 -> 392 and now stops on the `h0CP` dummy its machine creates, and the census gains
/// `timer:firebolt damage` where `BlzGetUnitArmor` used to be reached first.
/// Checkpoint 39 answered the by-id location order (`IssuePointOrderByIdLoc`, one native name), an
/// aura row on a dummy with **no** timed life (`Caps::lasting_aura`) and the actives the map's dummy
/// kits carry ([`ORDER_ONLY_BASES`], a table rather than a cap), and re-measured, finding **204**:
/// `h00P` (`OYo` :22944, `A089`), `h02P` (`oYo` :63024, `A045`) and `h03W` (`GhF` :13955, `A0GU`)
/// are the three the lasting aura finishes, and `h01M` (`lFo` :58562) is the one the order-only
/// table finishes (`e023`'s `A054` chain-lightning row) - a table entry answers under every
/// configuration, so the checkpoint-38 column of the same run reads **201**, not 200. Nothing
/// dropped: `h08Q` (`Lit` :19645) is the only previously-clean handler whose reachable calls name
/// one of the newly admitted order strings, and its path never orders one (re-sampled at 400). The
/// by-id location order moves three handlers one step without finishing any: `h00R` (`RLo` :26259),
/// `h029` (`ioF` :55337) and `h04B` (`FFF` :11827) now stop at the `carrionswarm damage` their
/// machine's row carries (600 on `A08D`), which is the wave model checkpoints 35-38 refused to
/// invent - the honest place to stop, one native further in. The same run's depth effect: `h02N`
/// (`puo` :65014) 0 -> 0 and `h08R` (`gTo` :52999) 0 -> 200 now stop on the `h05D`/`e0MC` dummies
/// their timers create rather than on `e03T`/`e0FY`, and five handlers stop on an order for a row
/// the port refuses (`purge` ×5) instead of on the dummy's creation.
/// Checkpoint 40 answered an ability's own damage (`Caps::bolt_damage`/`Caps::wave_damage`) on the
/// typing `engine-external:ability-damage-type` registers, the wave's channel
/// (`engine-external:carrion-wave`), and the stat-free `AId1` row in a mixed kit
/// (`MapData::spell_order_only_kits`), and re-measured, finding **213**: `h02M` (`sLt` :69630,
/// 336 -> 400), `h03R` (`OJF` :22481, 184 -> 400) and `h04C` (`f9o` :51439, 200 -> 400) are the three
/// the bolt damage finishes (their stop was `thunderbolt damage` and `firebolt damage`), and
/// `h01J` (`JEt` :16795, 340 -> 400), `h023` (`mko` :61087, 344 -> 400), `h00A` (`y0t` :77790),
/// `h00M` (`LXt` :19366), `h00R` (`RLo` :26269) and `h029` (`ioF` :55337) (360 of 400 each) are the
/// six the wave finishes: four of them aim at the body the machine attacks, the other four order the
/// wave at the caster's **own** point and rely on the caster's facing, which the script set to
/// `GetUnitFacing(attacker)` when it created the dummy (`:77798`, `:19368`). Nothing dropped: both
/// widenings can only admit, and no previously-clean handler can reach a
/// `thunderbolt`/`firebolt`/`carrionswarm` cast (checked over two call levels of the script) or
/// create a kit the `AId1` rule admits. The same run's depth moves: `H08B`/`H08V` (`PYo` :24434)
/// place `e099` now and stop on its `blizzard` order instead of its creation, and the two episode
/// dispatches that used to stop on the wave's *damage* now stop on its *range*
/// (`episode::tests::dispatched_handlers_run_their_timers_through_the_lane_tick` pins that:
/// `h01J` 75 and `h023` 109 of 600 ticks, because the episode presents a body at its own lane
/// station while the row it attacks is drawn at `pos_at`).
///
/// FOUNDATION checkpoint 44 admits a script dummy type whose payload is its **own auto-attack**
/// ([`Caps::dummy_attack`], [`ArmedDummy`]) and lands the swings its `attack` order asks for
/// ([`Effect::ScriptAttack`]), and re-measured the 400-dispatch sample under `Caps::CP44`, finding
/// **215**: `H09F` (`uGF` :71686) and `H0BT` (`TGF` :28454) are the two the model finishes (200 -> 400
/// each: both create an armed dummy, give it a timed life and order it at the body they hit).
/// Nothing dropped. The armed types themselves are 43 (`MapData::spell_armed_dummies`), 9 of them
/// the census's 22 armed `hrif` children; the eight handlers that still stop on an armed dummy stop
/// on its **second** wall, and each is named in the `trait`/`advance` entries of `audit.rs`:
/// `h02N` (`puo` :65014) on `h05D` and `h05A` (`put` :65051) on `h076`/`h077` are created and never
/// ordered (the engine's own acquisition, refused rather than guessed), `h067`/`h0AF` (`vUF`
/// :73878) on the `h04O` kit's `Apiv`, `h049` (`cHo` :37738) on `h056`/`h05J`'s `AHpx`/`AHbh`,
/// `h08M` (`sct` :69863) and `h0C2` (`nLF` :61694) on `h0CG`'s `AHpx`, `h0CC` (`VPF` :31097) on
/// `h0CD`'s `AIcb`, and `h039` (`eFF` :49921) on `h07F`'s `A051`+`A07E`. The same run shows the
/// model's depth effect on the rest: `h05A` 312 -> 348, `h04D` (`XVt` :33104) 364 -> 364 now on
/// `holdposition` of a dummy rather than on the acquire-range read it was stopped at, and `h027`
/// (`AWF` :5973) 360 -> 360 now on the `selfdestruct` order the `h06O` kit's row names.
/// FOUNDATION checkpoint 47 prices the four RLF names checkpoint 46 found (`Usl1`, `Hbh1`/`Hbh3`,
/// `Hbn1`, `pxf1`/`pxf2`) against public Warsmash sources (`docs/engine-external-evidence.md`
/// `engine-external:sleep`, `:bash`, `:banish`, `:phoenix-fire`) and re-measured under `Caps::CP47`,
/// finding **227**: `h083` (`n7o` :61326, 200 -> 400 - the `A10X` sleep write and the order it
/// answers), `h037` (`VNF` :31071, 0 -> 400 - the `A0CX` bash write and the proc on the `h06N`
/// dummy's own swing) and `h014` (`XMt` :33030, 348 -> 400 - the `A08O` write and the self-fired
/// volley). Nothing dropped (whole-table scan at n=25: `dropped=[]`). `h05B` (`CTt` :8386) still
/// stops, now on its timer's own `h06H` dummy - checkpoint 44's fail-closed acquisition rule - and
/// `h0C2` (`nLF` :61694) still stops on `BlzGetUnitArmor`.
/// FOUNDATION checkpoint 48 answers `BlzGetUnitArmor` from the one armour sum every damage site
/// already reads (`EpisodeState::lane_armor`) and prices the `Asds` self-destruct
/// (`Caps::self_destruct`), and re-measured under `Caps::CP48`, finding **229**: `h0C2` (`nLF`
/// :61694, 0 -> 400 - the engine's own armour getter, now the lane model's number) and `h027`
/// (`AWF` :5973, 360 -> 400 - the `selfdestruct` order the `h06O` kit's row names, whose blast is
/// centred on the caster). Nothing dropped (whole-table scan at n=25: `dropped=[]`).
/// FOUNDATION checkpoint 49 answers the four script-unit walls that had a source
/// (`docs/engine-external-evidence.md` `engine-external:auto-acquire`, `:cast-into-range`, the
/// `:ability-level-natives` extension, and common.j :16810 for an army body's death) and re-measured
/// under `Caps::CP49`, finding **236**: `h02N` (`puo` :65014, 0 -> 400 - the `h05D` dummy it never
/// orders now acquires), `h04A`/`h0AV` (`XHt` :32906, 200 -> 400), `h06A` (`ypF` :78547, 200 -> 400 -
/// the three `h04V` casters whose inferno point is 10.6 units past a 9999 `aran` cannot arrive, so the
/// order stands and the cast never happens instead of the dispatch rolling back), `h04D` (`XVt`
/// :33104, 364 -> 400) and `h05B` (`CTt` :8386, 360 -> 400) on the dummies their machines build, and
/// `h088` (`nUF` :61730, 200 -> 400 - `KillUnit` of the army body it names). Nothing dropped
/// (whole-table scan at n=25: `clean_prev=230 clean_now=238 dropped=[]`; the 272 x 400 pin sliced
/// over every index). The 36 that remain stop on the walls `rust/notes/GATE_RESEARCH_20261117.md`
/// §12.3 names one per handler.
/// FOUNDATION checkpoint 50 re-measured under `Caps::CP50`, finding **247**: the eleven handlers the
/// five dummy-kit answers finish (`h067`/`h0AF`, `h049`, `h08M`, `h0CC`, `h039`, `h042`/`h0A8`,
/// `h05A`, `h084`, `h01Z`) and the 25 that remain are §13.2's table. FOUNDATION checkpoint 52
/// re-measured under `Caps::CP52`, finding **259**: `H090`/`h02U`/`h021` (a lane row's own
/// `SetUnitX`/`SetUnitY`, carried as an across-track offset), `H0CO` (`h0CP`'s `A1CU` self
/// attack-speed aura), `h04B` (`h0BH`'s two bash rows and the `e0J8` dummy's `move` order),
/// `H096`/`H0BN`/`h02V`/`h03C`/`h04J` (the `Aprg` purge) and `H08B`/`H08V` (the zero-damage
/// blizzard beside a stat-free `AId1` row) are the twelve. Nothing dropped (whole-table scan at
/// n=25: `clean_prev=248 clean_now=259 dropped=[]`; the 272 x 400 pin sliced over every index). The
/// 13 that remain are §14.3's table. FOUNDATION checkpoint 54 re-measured under `Caps::CP54` and found
/// the sample **unchanged at 259, in the same order**: its seven answers are map-data (a trait
/// button, the engine's Channel, a metamorphosis pair, the Inventory marker, a friendly
/// attack-speed aura and the two regeneration auras), and they place 64 more armed types (86 -> 150)
/// - but no handler of the 272 creates one of them, so no dispatch in this sample takes a new path.
/// The measurement was still taken: 272 handlers x 400 dispatches, sliced, `not clean` = the same 13
/// (`H08U` 384, `H099` 384, `H0AM` 200, `H0C1` 384, `H0C9` 384, `h00Q` 360, `h01P` 360, `h024` 348,
/// `h03G` 0, `h040` 394, `h04P` 0, `h06H` 200, `h08R` 200). FOUNDATION checkpoint 55 answers those
/// thirteen and the sample is **272 of 272, nothing dropped, the same order**: `H08U`/`H0C1` (a
/// `stampede` whose `Nst3` is 0), `H099`/`H0C9` (`A0SL`'s `ANbr` write and the `battleroar` it answers),
/// `H0AM`/`h04P` (`clusterrockets`), `h08R` (`silence`), `h01P` (the damaging `blizzard`), `h00Q`/`h024`
/// (`A086`/`A03O`'s forked wave), `h040` (`MultiboardGetItem`) and `h06H` (an `attack` order to a world
/// body). The pin was re-measured in slices over every index of the 272 (0-20, 20-36, 36, 37, 38-60,
/// 60-100, 100-140, 140-180, 180-220, 220-272): `clean=272`, `order_ok=true` in every slice, no
/// dispatch error. `docs/engine-external-evidence.md`'s checkpoint-55 section is the source of each.
pub const SAMPLED_CLEAN: [&str; 272] = [
    "H05N", "H08B", "H08E", "H08J", "H08U", "H08V", "H08W", "H08X", "H08Y", "H08Z", "H090", "H091",
    "H092", "H093", "H094", "H095", "H096", "H097", "H098", "H099", "H09A", "H09B", "H09C", "H09D",
    "H09E", "H09F", "H09G", "H09H", "H09I", "H0A5", "H0AA", "H0AB", "H0AE", "H0AM", "H0AY", "H0B1",
    "H0B2", "H0B3", "H0B4", "H0B5", "H0BD", "H0BE", "H0BK", "H0BL", "H0BN", "H0BO", "H0BT", "H0BV",
    "H0BX", "H0BY", "H0BZ", "H0C0", "H0C1", "H0C9", "H0CL", "H0CO", "h00A", "h00M", "h00P", "h00Q",
    "h00R", "h00T", "h00U", "h00W", "h012", "h013", "h014", "h01J", "h01L", "h01M", "h01P", "h01Q",
    "h01R", "h01S", "h01T", "h01V", "h01W", "h01X", "h01Y", "h01Z", "h021", "h022", "h023", "h024",
    "h025", "h026", "h027", "h028", "h029", "h02A", "h02B", "h02C", "h02E", "h02F", "h02G", "h02H",
    "h02I", "h02J", "h02K", "h02L", "h02M", "h02N", "h02O", "h02P", "h02Q", "h02R", "h02S", "h02T",
    "h02U", "h02V", "h02W", "h02X", "h02Y", "h02Z", "h030", "h031", "h032", "h033", "h034", "h035",
    "h036", "h037", "h039", "h03A", "h03B", "h03C", "h03E", "h03G", "h03H", "h03I", "h03J", "h03K",
    "h03L", "h03M", "h03N", "h03O", "h03R", "h03S", "h03U", "h03V", "h03W", "h03X", "h03Y", "h03Z",
    "h040", "h041", "h042", "h043", "h044", "h045", "h046", "h047", "h048", "h049", "h04A", "h04B",
    "h04C", "h04D", "h04E", "h04F", "h04G", "h04H", "h04I", "h04J", "h04P", "h04Q", "h04U", "h055",
    "h057", "h058", "h059", "h05A", "h05B", "h05C", "h05D", "h05E", "h05F", "h05G", "h05H", "h05I",
    "h05J", "h05S", "h05V", "h05W", "h067", "h06A", "h06H", "h06N", "h06T", "h06U", "h06V", "h06X",
    "h071", "h072", "h073", "h076", "h077", "h07G", "h07I", "h07J", "h07L", "h07M", "h07N", "h07R",
    "h07Z", "h081", "h083", "h084", "h085", "h086", "h087", "h088", "h08F", "h08G", "h08H", "h08I",
    "h08M", "h08O", "h08P", "h08Q", "h08R", "h09J", "h09K", "h09L", "h09M", "h09N", "h09O", "h09Q",
    "h09R", "h09U", "h09V", "h09W", "h09X", "h09Y", "h09Z", "h0A0", "h0A1", "h0A2", "h0A3", "h0A6",
    "h0A7", "h0A8", "h0A9", "h0AC", "h0AD", "h0AF", "h0AH", "h0AI", "h0AV", "h0B7", "h0BA", "h0BB",
    "h0BC", "h0BF", "h0BI", "h0BJ", "h0BM", "h0BQ", "h0BW", "h0C2", "h0C8", "h0CA", "h0CB", "h0CC",
    "h0CD", "h0CE", "h0CF", "h0CI", "h0CJ", "h0CK", "h0CM", "h0CP",
];

/// What a handler did to the simulated world, in call order.
#[derive(Debug, Clone, PartialEq)]
pub enum Effect {
    /// Raw `UnitDamageTarget`/`UnitDamagePoint` amount with its JASS attack and damage types
    /// (`ConvertAttackType(n)` / `ConvertDamageType(n)`).
    Damage { target: Body, amount: f32, attack: i32, damage: i32 },
    /// A world unit's ability level after an `UnitAddAbility`/`SetUnitAbilityLevel`. `key` is the
    /// body's world key, so the episode can keep the level per body
    /// (`EpisodeState::spell_ability_levels`) and present it to a later read; the lane-row arms
    /// additionally land it on the row's own field where the row has one (`A04M` `a04m`, `A11S`
    /// `a11s`). FOUNDATION checkpoint 29 widened this from `A04M` alone.
    Level { target: Body, key: u64, ability: i32, level: i32 },
    /// A world unit's mana after `SetUnitState(u, UNIT_STATE_MANA, v)` (clamped to [0, max]).
    Mana { target: Body, value: f32 },
    /// A lane body's life after `SetUnitState(u, UNIT_STATE_LIFE, v)` (not damage: no armour, no
    /// damage-taken factor; clamped to [0, max life]).
    Life { target: Body, value: f32 },
    /// A dummy cast landed a buff (FOUNDATION checkpoint 17); `id` 0 is an unnamed stun.
    Buff { target: Body, key: u64, id: i32, buff: Buff },
    /// `UnitRemoveBuffs(u, positive, negative)`.
    Unbuff { target: Body, key: u64, positive: bool, negative: bool },
    /// FOUNDATION checkpoint 26: `IssueImmediateOrder(u,"holdposition")` on a world body. The
    /// order becomes the body's current order (that is what `fPt` :5224 then reads back, and why a
    /// body that has been held answers `holdposition` to a later `GetUnitCurrentOrder`). It changes
    /// no number the episode simulates: the port models no chase for a body, and a body holding
    /// position still attacks a target in range, which is the lane attack the port already runs.
    Order { target: Body, key: u64, id: i32, goal: Option<Body> },
    /// FOUNDATION checkpoint 27: `IssueImmediateOrder(u,"metamorphosis")` on a world body swapped
    /// the body's type to `to` (an `AEme` level's other form) until `until` (`None` = until the
    /// ability is used again). The episode keeps it as [`MorphForm`] and presents that type - its
    /// abilities, classes, pools, speed, acquisition range and on-attack handler - while it is live.
    Morph { target: Body, key: u64, from: i32, to: i32, until: Option<f64> },
    /// FOUNDATION checkpoint 22: `SetUnitUserData(u, value)` on a world body. It changes no unit
    /// number (common.j :19417), but the map uses the slot as an array index (the 13 damage meters
    /// of checkpoint 20), so the episode keeps it per body key.
    UserData { target: Body, key: u64, value: i32 },
    /// FOUNDATION checkpoint 28: `SetUnitPropWindow(u, radians)` on a world body. The engine keeps
    /// the value as the unit's own propulsion window, so the episode keeps it per body key and a
    /// later `GetUnitPropWindow` answers it. The map writes 64° through `SetUnitPropWindowBJ` as a
    /// busy flag (`:7755` and 7 more).
    PropWindow { target: Body, key: u64, value: f32 },
    /// FOUNDATION checkpoint 31: a script dummy carrying an [`AURA_BASE`] row. The dummy stands at
    /// `source`'s point for its timed life, so the episode keeps the area and lands its movement
    /// delta on whatever is inside it while it lasts. `unit` is the dummy's identity (its index in
    /// the VM's append-only unit list), so a later presentation of the same dummy replaces it.
    Aura { unit: u64, source: AuraSource },
    /// FOUNDATION checkpoint 33: `SetPlayerState(player, state, value)` on one of the two money
    /// counters. The VM's store already holds the write (`VmState::player_states`), so later reads in
    /// the same dispatch see it; this carries it to the episode, which mirrors it on the purse it
    /// owns (`Player(0)`, [`Body::Army`]'s owner) and ignores a write to any other player's purse
    /// (the map's own computer players, whose gold no episode number reads).
    PlayerState { player: i32, state: i32, value: i32 },
    /// FOUNDATION checkpoint 36: `SetUnitFacing`/`SetUnitFacingTimed` on a world body - the body's
    /// facing in degrees (`Effect::PropWindow`'s sibling). The host's own table already answers the
    /// rest of the dispatch; this carries the write to the episode, which keeps it per body key so a
    /// later dispatch presents the body facing what the script set.
    Facing { target: Body, key: u64, value: f32 },
    /// FOUNDATION checkpoint 37: `SetUnitX`/`SetUnitY` on an **army body** - the body's coordinate
    /// after the write (`x` and `y` are both carried, because each native writes one number and the
    /// other is the body's own). The map's effect machines move the unit they attack or animate with
    /// (`cFo` :37719 steps the attacker 200 units behind its target, `OZf`-family timers walk it, and
    /// `rTt` :68534 moves it 300 units off its target before re-ordering the attack), which is real
    /// motion in the engine: the episode moves the unit's own station, so the next dispatch presents
    /// and reads the body where the script put it. A lane row and the stage keep refusing the write
    /// ([`Caps::body_motion`]).
    Position { target: Body, key: u64, x: f32, y: f32 },
    /// FOUNDATION checkpoint 44: an armed script dummy (`Caps::dummy_attack`) was ordered to
    /// attack a world body - the weapon row, the target and the dummy's own identity.
    ///
    /// FOUNDATION checkpoint 44's model: `IssueTargetOrder(d,"attack",target)` on a body the script
    /// created (the map's armed `hrif` children, `:49921` `eFF`, `:65379` `qFF`, `:73930` `vUF`,
    /// ...). The engine turns the order into an attack whose swings land on the target for the
    /// dummy's weapon damage; the port keeps the swing channel open here and charges it on the
    /// combat clock ([`crate::episode::RoundCombat::run_script_attackers`]). `until` is the dummy's
    /// timed life (`UnitApplyTimedLife`), which is what bounds the number of swings.
    ScriptAttack {
        /// The dummy's identity in the VM's append-only unit list (the same key
        /// [`Effect::Aura`] uses).
        unit: u64,
        /// The dummy's type, so the episode can resolve the attack type (`ua1t` through the
        /// parent) against the target's defence type.
        type_id: i32,
        /// Where the dummy stands - the swing is measured from here (`ua1r`, no chase).
        x: f32,
        y: f32,
        target: Body,
        /// Game time the dummy's timed life runs out.
        until: f64,
        /// One swing, before the dice roll: `ua1b`, `ua1d`, `ua1s`.
        dmg: i64,
        dice: i64,
        sides: i64,
        /// The weapon's own interval (`ua1c`), before any attack-speed term. The episode divides it
        /// by `1 + self_attack_speed` plus the friendly `AOae` auras covering the dummy at every
        /// re-arm, so a carrier's own rows and a neighbouring carrier's area are both priced and
        /// neither is counted twice (FOUNDATION checkpoint 58).
        interval: f64,
        /// The attack-speed fraction the dummy's **own** rows give it - a self-only `AOae` row and a
        /// friendly one that covers the carrier ([`crate::spell::Caps::self_attack_aura`] /
        /// [`crate::spell::Caps::friendly_attack_aura`]).
        self_attack_speed: f64,
        /// `ua1r`.
        range: f64,
        /// FOUNDATION checkpoint 47: the `AHbh` row the dummy carries, if any - the proc the engine
        /// rolls on every attack (`engine-external:bash`). `None` for the dummies of checkpoint 44.
        /// FOUNDATION checkpoint 52: a **list** - a carrier may hold more than one bash row
        /// (`h0BH`'s `A13R` + `A13P`), and the engine registers one pre-damage listener per ability,
        /// so every row rolls on the same swing and each proc adds its own bonus and stun
        /// ([`Caps::multi_bash`]).
        bashes: Vec<BashSpec>,
        /// FOUNDATION checkpoint 50: the `AIcb` orb row the dummy carries, if any - its `Idic` bonus
        /// damage and the `Iarp` armour penalty it leaves (`engine-external:orb-corruption`).
        orb: Option<OrbSpec>,
        /// FOUNDATION checkpoint 50: whether this channel came from an **order** the script gave
        /// (`true`) or from the engine's own acquisition (`false`). An orb effect lands only on the
        /// former (Hive 340840), so the flag is what the episode's swing reads it by.
        ordered: bool,
    },
    /// FOUNDATION checkpoint 47: an `Apxf` row a script dummy carries - the **self-fired** volley
    /// [`WorldHost::collect_phoenix_fires`] reads out of the row (`pxf1` initial damage inside
    /// `aare`, once per `acdn`). No order and no target: the engine's ability fires at every body
    /// its `atar` allows inside the radius, so what the episode keeps is the carrier's point and the
    /// cadence, not a chosen target.
    PhoenixFire {
        /// The dummy's identity in the VM's append-only unit list (the key [`Effect::Aura`] uses).
        unit: u64,
        /// The dummy's type, so each hit can take the carrier's own attack type through the `w3u`
        /// parent chain (Warsmash launches the carrier's first attack).
        type_id: i32,
        /// Where the carrier stands. It does not move (the port has no walk for a script body).
        x: f32,
        y: f32,
        /// `aare`.
        radius: f32,
        /// Game time the first volley is due (`acdn` after the write).
        from: f64,
        /// Game time the carrier's timed life ends.
        until: f64,
        /// `acdn`: seconds between volleys.
        interval: f64,
        /// `pxf1`.
        amount: f32,
    },
    /// FOUNDATION checkpoint 35: a `SetPlayerTechResearched` write - the player's level in an
    /// upgrade. The VM's store already holds it (`VmState::player_techs`), so a later read in the same
    /// dispatch sees it; this carries it to the episode, which mirrors a write to `Player(0)` (the
    /// army's owner, whose upgrade levels the episode already tracks as the attack-damage table it
    /// owns - `EpisodeState::levels`) and ignores a write to any other player's table (the map's own
    /// stage and lane players).
    Tech { player: i32, upgrade: i32, level: i32 },
    /// FOUNDATION checkpoint 45: an ability's **damage over time** - `ANab`'s `Nab5` landed every
    /// `Nab6` seconds from `from` to `until` on one body. The engine's own DoT is a per-unit effect,
    /// not a script timer, so the episode keeps the channel and charges one hit per interval on its
    /// combat clock ([`crate::episode::RoundCombat::run_spell_dots`]). `key` is the body's world key,
    /// so the channel follows the row it was aimed at when the line shifts.
    Dot {
        target: Body,
        key: u64,
        /// Game time of the first tick after the cast.
        from: f64,
        until: f64,
        interval: f64,
        amount: f32,
        attack: i32,
        damage: i32,
    },
}

/// The episode side of the bridge.
pub struct WorldHost<'w> {
    pub units: &'w [WorldUnit],
    /// Max level per ability a handler may write (`alev`).
    pub max_level: &'w BTreeMap<i32, i32>,
    pub effects: Vec<Effect>,
    /// Point-damage hits on army units: the port has no army hit points.
    pub dropped_army_hits: u32,
    /// `IsUnitType` enum values (`UNIT_TYPE_*` globals) to classification words.
    pub unit_types: &'w BTreeMap<i32, &'static str>,
    /// Dummy types a handler may create (inert: see `MapData::spell_inert`).
    pub inert: &'w BTreeSet<i32>,
    /// The engine's own random stream (`GetRandomReal`), a uniform draw in [0, 1).
    pub rng: &'w mut dyn FnMut() -> f64,
    /// Mana written during this dispatch, by unit key (later reads see it).
    pub mana_set: BTreeMap<u64, f32>,
    /// Lane life written during this dispatch, by unit key.
    pub life_set: BTreeMap<u64, f32>,
    /// Castable dummy abilities (`SpellLayer::casts`).
    pub casts: &'w BTreeMap<i32, CastSpec>,
    /// Dummy types that come with castable abilities (`SpellLayer::dummy_kits`).
    pub kits: &'w BTreeMap<i32, Vec<i32>>,
    /// FOUNDATION checkpoint 27: the `AEme` rows a body's own abilities can name
    /// (`SpellLayer::morphs`).
    pub morphs: &'w BTreeMap<i32, MorphSpec>,
    /// FOUNDATION checkpoint 31: the `Absk` rows a body's own abilities can name
    /// (`SpellLayer::berserks`).
    pub berserks: &'w BTreeMap<i32, BerserkSpec>,
    /// FOUNDATION checkpoint 47: every `war3map.w3a` `AHbh` row the carrier of a swing holds
    /// (`SpellLayer::bashes`).
    pub bashes: &'w BTreeMap<i32, BashSpec>,
    /// FOUNDATION checkpoint 50: every `war3map.w3a` `AIcb` row the carrier's swing reads
    /// (`SpellLayer::orbs`).
    pub orbs: &'w BTreeMap<i32, OrbSpec>,
    /// FOUNDATION checkpoint 47: every `war3map.w3a` `Apxf` row a script dummy may carry
    /// (`SpellLayer::phoenix_fires`).
    pub phoenix_fires: &'w BTreeMap<i32, PhoenixFireSpec>,
    /// FOUNDATION checkpoint 31: the `AOae` rows an admitted dummy aura can be
    /// (`SpellLayer::auras`).
    pub auras: &'w BTreeMap<i32, AuraSpec>,
    /// FOUNDATION checkpoint 52: the `AOae` rows whose only payload is an attack-speed gain on the
    /// carrier itself (`SpellLayer::self_auras`): row -> `Oae2` per level.
    pub self_auras: &'w BTreeMap<i32, Vec<f32>>,
    /// FOUNDATION checkpoint 32: every unit type's collision size in game units
    /// (`SpellLayer::collisions`), the radius `IsUnitInRangeLoc` adds to its distance test.
    pub collisions: &'w BTreeMap<i32, f32>,
    /// FOUNDATION checkpoint 34: every unit type's movement speed (`SpellLayer::speeds`), the
    /// type's own `umvs` or its parent's `UnitBalance.slk` `spd` row, the base
    /// `GetUnitMoveSpeed` answers under [`Caps::speed_base`].
    pub speeds: &'w BTreeMap<i32, f32>,
    /// FOUNDATION checkpoint 32: dummy types whose kit carries an order-only active
    /// (`SpellLayer::order_only_kits`), and which may therefore be created without the port
    /// being able to cast their rows ([`Caps::dummy_order_only`]).
    pub order_only_kits: &'w BTreeMap<i32, Vec<i32>>,
    /// FOUNDATION checkpoint 34: dummy types whose kit carries only stat-free `AId1` rows
    /// ([`SpellLayer::noop_kits`]), which may be created under [`Caps::dummy_noop_kit`].
    pub noop_kits: &'w BTreeMap<i32, Vec<i32>>,
    /// FOUNDATION checkpoint 32: the order string each order-only row answers
    /// (`SpellLayer::order_only_rows`); an order naming one is refused, not answered `false`.
    pub order_only_rows: &'w BTreeMap<i32, String>,
    /// FOUNDATION checkpoint 35: the rawcodes the map defines as upgrades
    /// (`SpellLayer::upgrades`). A tech read or write naming one of these is answered from the VM's
    /// tech store; anything else keeps refusing (for a unit type the native counts units, which the
    /// port does not hold).
    pub upgrades: &'w BTreeSet<i32>,
    /// FOUNDATION checkpoint 27: the own `uabi` of each morph form type, at level 1
    /// (`SpellLayer::forms`).
    pub forms: &'w BTreeMap<i32, BTreeMap<i32, i32>>,
    /// Buffs landed (`Some`) or stripped (`None`) during this dispatch, by unit key and id.
    pub buff_set: BTreeMap<u64, BTreeMap<i32, Option<Buff>>>,
    /// FOUNDATION checkpoint 28: the value a dispatch wrote with `SetUnitPropWindow`, by unit key
    /// (a later read in the same dispatch sees it, like `mana_set`/`life_set`).
    pub prop_window_set: BTreeMap<u64, f32>,
    /// FOUNDATION checkpoint 36: each world body's `SetUnitFacing`/`SetUnitFacingTimed` value, in
    /// degrees, by world key ([`Caps::body_facing`]). The host answers the rest of the dispatch from
    /// it and the write comes back as [`Effect::Facing`] for the next one.
    pub facing_set: BTreeMap<u64, f32>,
    /// FOUNDATION checkpoint 22: the `Caps` this dispatch answers under ([`LAYER_CAPS`] wins in
    /// the episode; the checkpoint-22 tests pass [`Caps::CP22`]).
    pub caps: Caps,
    /// FOUNDATION checkpoint 24: the stage body whose spawn function is running. While it is
    /// `Some(k)`, `CreateUnit(Player(5),<STAGES[k].unit>,…)` is the script creating that body and
    /// adopts the presented one ([`stage_body_key`]) instead of making a dummy.
    pub stage_index: Option<usize>,
    /// FOUNDATION checkpoint 25: the ids the script can compute, decoded to their order strings
    /// ([`SpellLayer::order_names`]).
    pub order_names: &'w BTreeMap<i32, String>,
    /// FOUNDATION checkpoint 44: script dummy types whose payload is their own auto-attack
    /// ([`SpellLayer::armed`]). A `CreateUnit` of one is admitted, and an `attack` order from one
    /// becomes [`Effect::ScriptAttack`].
    pub armed: &'w BTreeMap<i32, ArmedDummy>,
    /// FOUNDATION checkpoint 44: the VM units (indices in `VmState::units`) of this dispatch that an
    /// `attack` order armed - the set [`WorldHost::check_armed`] checks the dispatch's armed dummies
    /// against.
    pub armed_ordered: BTreeSet<u32>,
}

#[inline]
fn parse_target_flags(flags: &[String]) -> Result<u32, String> {
    let mut set = 0u32;
    for f in flags {
        let f = f.trim();
        let bits: u32 = match f {
            "" | "_" => continue,
            "air" => 1 << 0,
            "ground" => 1 << 1,
            "structure" => 1 << 2,
            "ward" => 1 << 3,
            "item" => 1 << 4,
            "tree" => 1 << 5,
            "wall" => 1 << 6,
            "debris" => 1 << 7,
            "decoration" => 1 << 8,
            "bridge" => 1 << 9,
            "self" => 1 << 10,
            "player" => 1 << 11,
            "allies" | "allied" => 1 << 12,
            "neutral" => 1 << 13,
            "enemy" | "enemies" => 1 << 14,
            "friend" => (1 << 11) | (1 << 12),
            "notself" => (1 << 11) | (1 << 12) | (1 << 13) | (1 << 14),
            "vulnerable" => 1 << 15,
            "invulnerable" => 1 << 16,
            "hero" => 1 << 17,
            "nonhero" => 1 << 18,
            "alive" => 1 << 19,
            "dead" => 1 << 20,
            "organic" => 1 << 21,
            "mechanical" => 1 << 22,
            "sapper" => 1 << 23,
            "nonsapper" => 1 << 24,
            "ancient" => 1 << 25,
            "nonancient" => 1 << 26,
            other => return Err(format!("targets allowed word {other}")),
        };
        set |= bits;
    }
    Ok(set)
}

#[inline]
fn eval_targets_bits(set: u32, targ_bits: u16, class_bits: u8, rel_bit: u32, alive: bool) -> bool {
    const TARG_MASK: u32 = 0x3ff;
    const TARG_DEFAULT: u32 = (1 << 0) | (1 << 1) | (1 << 2);
    const REL_MASK: u32 = 0x1f << 10;

    let tm = if set & TARG_MASK == 0 { TARG_DEFAULT } else { set & TARG_MASK };
    if (tm & u32::from(targ_bits & 0x3ff)) == 0 {
        return false;
    }
    let rm = if set & REL_MASK == 0 { REL_MASK } else { set & REL_MASK };
    if (rm & rel_bit) == 0 {
        return false;
    }
    let check_pair = |shift: u32, default_bits: u32, is_second: bool| -> bool {
        let mask = 3u32 << shift;
        let chosen = if set & mask == 0 { default_bits } else { set & mask };
        let actual = 1u32 << (shift + u32::from(is_second));
        (chosen & actual) != 0
    };
    check_pair(15, 1 << 15, (class_bits & (1 << 0)) != 0)
        && check_pair(17, 3 << 17, (class_bits & (1 << 1)) == 0)
        && check_pair(19, 1 << 19, !alive)
        && check_pair(21, 3 << 21, (class_bits & (1 << 2)) != 0)
        && check_pair(23, 3 << 23, (class_bits & (1 << 3)) == 0)
        && check_pair(25, 3 << 25, (class_bits & (1 << 4)) == 0)
}

/// Targets allowed (Hive "Targets Allowed - Categorized", thread 370653) of `flags` for `t`, cast
/// by a unit of `caster_owner` (never `t` itself: a dummy is never a world unit). `ally` is the
/// caster owner's alliance toward `t`'s owner. Err when a flag or a class of `t` is unknown.
pub fn targets_allow(flags: &[String], caster_owner: i32, t: &WorldUnit, ally: bool, alive: bool) -> Result<bool, String> {
    if (t.classes.targ_bits & TARG_HAS_ANY) == 0 {
        return Err("target's targeted-as is unknown".into());
    }
    let rel_bit = if t.owner == caster_owner {
        1 << 11
    } else if ally {
        1 << 12
    } else if (12..=15).contains(&t.owner) {
        1 << 13
    } else {
        1 << 14
    };
    let set = parse_target_flags(flags)?;
    Ok(eval_targets_bits(
        set,
        t.classes.targ_bits,
        t.classes.class_bits,
        rel_bit,
        alive,
    ))
}

/// FOUNDATION checkpoint 51: [`targets_allow`] over the three things the check actually reads - the
/// target's `utar` words, its classification set ([`MapData::spell_classes`]), and its relation to the
/// caster - so a caller that holds a body as object data (a lane row or the stage) can ask the same
/// question the script's casts ask, without building a [`WorldUnit`].
pub fn targets_allow_parts(
    flags: &[String],
    targ: &BTreeSet<&str>,
    classes: &BTreeSet<String>,
    relation: &str,
    alive: bool,
) -> Result<bool, String> {
    let set = parse_target_flags(flags)?;
    if targ.is_empty() {
        return Err("target's targeted-as is unknown".into());
    }
    let mut targ_bits = TARG_HAS_ANY;
    for &w in targ {
        targ_bits |= match w {
            "air" => 1 << 0,
            "ground" => 1 << 1,
            "structure" => 1 << 2,
            "ward" => 1 << 3,
            "item" => 1 << 4,
            "tree" => 1 << 5,
            "wall" => 1 << 6,
            "debris" => 1 << 7,
            "decoration" => 1 << 8,
            "bridge" => 1 << 9,
            _ => 0,
        };
    }
    let mut class_bits = 0u8;
    if classes.contains("invulnerable") {
        class_bits |= 1 << 0;
    }
    if classes.contains("hero") {
        class_bits |= 1 << 1;
    }
    if classes.contains("mechanical") {
        class_bits |= 1 << 2;
    }
    if classes.contains("sapper") {
        class_bits |= 1 << 3;
    }
    if classes.contains("ancient") {
        class_bits |= 1 << 4;
    }
    let rel_bit = match relation {
        "self" => 1 << 10,
        "player" => 1 << 11,
        "allied" => 1 << 12,
        "neutral" => 1 << 13,
        "enemy" => 1 << 14,
        _ => 0,
    };
    Ok(eval_targets_bits(set, targ_bits, class_bits, rel_bit, alive))
}

/// The handle every world unit gets in the VM, keyed by its body.
pub fn body_key(body: Body) -> u64 {
    match body {
        Body::Army(uid) => (1 << 40) | u64::from(uid),
        Body::Lane(i) => (2 << 40) | i as u64,
        Body::Stage => 3 << 40,
    }
}

/// One stage body's key: each spawn is a new unit (`Z7F` creates one, `A1F` the next), so the
/// index is part of the identity (FOUNDATION checkpoint 24: `CreateUnit` in the script's own spawn
/// function interns this key).
pub fn stage_body_key(index: usize) -> u64 {
    body_key(Body::Stage) | index as u64
}

/// A lane row's key: its spawn id when it has one (`LaneRow::sid`), else its index.
pub fn lane_key(index: usize, sid: u64) -> u64 {
    if sid > 0 {
        (4 << 40) | sid
    } else {
        body_key(Body::Lane(index))
    }
}
