//! The types a cast, morph, berserk, aura, buff, or on-attack handler is described by, and
//! the [`SpellLayer`] that holds them.

use super::*;

/// FOUNDATION checkpoint 17: the base abilities a script dummy (`h0F5`, `h0C5`) may be given and
/// ordered to cast. Every other ability given to a dummy stays unmodelled (the path rolls back).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CastKind {
    /// `Awfb` (CASC `AbilityData.slk` `code` `ANfb`, the Warsmash `CAbilityThunderBolt`):
    /// `DataA` (`Htb1`) damage, then a stun of `Dur` (`HeroDur` on a hero).
    Firebolt,
    /// `AUfa`: `DataA` (`Ufa1`) seconds of `DataB` (`Ufa2`) armour (koKR
    /// `UndeadAbilityStrings.txt` `[AUfa]` :586); `Dur` slows melee attackers of the target.
    FrostArmor,
    /// `Ablo`: `DataA` (`Blo1`) attack speed and `DataB` (`Blo2`) move speed for `Dur`
    /// (`HeroDur` on a hero) (koKR `OrcAbilityStrings.txt` `[Ablo]` :274); `DataC` is the scale.
    Bloodlust,
    /// `Aslo`: `DataA` (`Slo1`) movement speed and `DataB` (`Slo2`) attack speed reduction for
    /// `Dur` (`HeroDur` on a hero) (koKR `HumanAbilityStrings.txt` `[Aslo]` :276; Warsmash
    /// `humanUnitActives.json` `Aslo`: `MVSPDPCT` -DataA, `ATKSPD` -DataB, non-stacking).
    Slow,
    /// FOUNDATION checkpoint 30: `AUin` (the TFT `CAbilityDreadLordInferno`, parent `ANin`): a
    /// **point** cast that lands a blast at the ordered point - `DataA` (`Uin1`) impact damage in
    /// `Area` (`aare`), a `Dur`/`HeroDur` stun, then a `UnitID` (`Uin4`) summon with `DataB`
    /// (`Uin2`) seconds of timed life after `DataC` (`Uin3`) seconds of impact delay. The stun's own
    /// buff is the engine's shared `Bstu`, not the row's `abuf` (the map's rows name `BPSE` there,
    /// which is the infernal's presentation buff), so the port lands it as the unnamed stun id 0.
    /// Sources: `docs/engine-external-evidence.md` `engine-external:inferno`.
    Inferno,
    /// FOUNDATION checkpoint 35: `AHtb` (CASC `AbilityData.slk` comment "Mountain King - Thunder
    /// Bolt"): a **unit-target** cast whose payload is `DataA` (`Htb1`) damage and a `Dur`/`HeroDur`
    /// stun. Every map row leaves the damage at 0 (`A0MN`, `A0MO`, `A0EU`, `A0SI`, `A0UE`: `Htb1` 0)
    /// and the row's own `abuf` is unwritten, so the cast is the same zero-damage stun the `Awfb`
    /// arm already lands - the row's base `BuffID` (`BPSE`, a stock buff the map does not define and
    /// the script never names) is not claimed as one, exactly as the inferno arm treats it.
    /// FOUNDATION checkpoint 40: a row that **carries** `Htb1` damage lands it too (`A0DT`, `A0BS`
    /// leave the base's 100, `A0EQ` writes 10000, `A0MO`/`A0DR` 1.0), which checkpoint 35 refused
    /// for want of an ability-damage source - `engine-external:ability-damage-type` supplies it:
    /// the bolt's damage is `ATTACK_TYPE_NORMAL` ("Spells", common.j :27294) with the `Sonic` damage
    /// type this base's row carries in the engine (Hive 316271), so it takes the defence-type bonus
    /// and no armour ([`super::ATTACK_TYPE_SPELLS`]).
    /// Sources: `docs/engine-external-evidence.md` `engine-external:order-only-ability` and the
    /// checkpoint-35/40 blocks.
    Thunderbolt,
    /// FOUNDATION checkpoint 35: `AUcs` (CASC `AbilityData.slk` comment "Dreadlord - Carrion Swarm"),
    /// a **point** cast - the wave travels from the caster toward the ordered point, `DataA` (`Ucs1`)
    /// damage to every enemy it passes in `aare` (`Ucs4` at the far end over `Ucs3`). Only the shape
    /// whose damage is **0** is modelled: the two map rows that leave `Ucs1` 0 (`A0SI`, `A0H1`; no
    /// `abuf`, no other payload) land nothing, so the cast answers true and changes no number. The
    /// wave's channel geometry and its damage typing are what keep a damaging row refused.
    /// FOUNDATION checkpoint 40: the wave's damage (`Ucs1`) is landed on every body the corridor
    /// covers, once each, at `ATTACK_TYPE_NORMAL`/`Sonic` (`engine-external:ability-damage-type`),
    /// bounded by the row's `Ucs2` total. The corridor is the segment from the caster toward the
    /// ordered point, `Ucs3` long, its radius growing from `aare` to `Ucs4`
    /// (`engine-external:carrion-wave`). What it still does **not** claim: the wave's own travel
    /// time (the port lands the hits with the cast) and the engine's per-tick sweep, which the
    /// record states as a residual.
    CarrionSwarm,
    /// FOUNDATION checkpoint 45: `AEfk` (CASC `AbilityData.slk` comment "Warden - Fan of Knives"),
    /// an **immediate** radial cast: `DataA` (`Efk1`, "damage per target") to every enemy inside
    /// `aare`, at most `Efk3` ("maximum number of targets") of them, bounded by `Efk2` ("maximum
    /// total damage") across the cast. The damage type is the engine's `Enhanced` (Hive 316271's
    /// row "Enhanced: Fan of Knives ... Same as Normal, but bypasses Armor"), so it takes the
    /// defence-type multiplier and no armour. Sources: `docs/engine-external-evidence.md`
    /// `engine-external:fan-of-knives`.
    FanOfKnives,
    /// FOUNDATION checkpoint 45: `AOcl` ("Farseer - Chain Lightning"), a **unit-target** cast that
    /// damages the target for `Ocl1` ("damage per target") and then jumps to up to `Ocl2 - 1`
    /// further bodies inside `aare` of the one it last hit, each taking the previous jump's damage
    /// times `1 - Ocl3` ("damage reduction per target"). The damage type is `Lightning`
    /// (Hive 316271), which bypasses armour. Sources: `engine-external:chain-lightning` (Warsmash
    /// `CAbilityChainLightning`, which states the multiplier, the jump radius and the two limit
    /// fields).
    ChainLightning,
    /// FOUNDATION checkpoint 45: `ANab` ("Alchemist - Acid Bomb"), a **unit-target** cast whose
    /// payload is three numbers on the same target: `Nab4` ("primary damage") at the cast, `Nab5`
    /// ("secondary damage") every `Nab6` ("damage interval") for `adur`, and an armour penalty of
    /// `Nab3` ("armor penalty") for the same `adur`. The damage type is `Shadow Strike`
    /// (common.j :2364 `DAMAGE_TYPE_SHADOW_STRIKE`, Hive 316271's row "Shadow Strike: ... Acid
    /// Bomb"), which bypasses armour. Sources: `engine-external:acid-bomb`.
    AcidBomb,
    /// FOUNDATION checkpoint 45: `Afae` ("Faerie Fire"), a **unit-target** cast whose whole payload
    /// is `Fae1` ("defense reduction", an integer field) armour removed from the target for `adur`
    /// (`ahdu` on a hero). No damage: Hive 316271 lists no damage type for it because the ability
    /// deals none. Sources: `engine-external:faerie-fire`.
    FaerieFire,
    /// FOUNDATION checkpoint 45: `Acht` ("Howl of Terror"), an **immediate** radial cast whose
    /// payload is `Roa1` ("damage increase percent") **added to the target's own attack damage** for
    /// `adur` on every body its `atar` names inside `aare`. The map's rows write a negative
    /// `Roa1`, i.e. a damage reduction. Sources: `engine-external:roar-family`.
    HowlOfTerror,
    /// FOUNDATION checkpoint 45: `Aroa` ("Roar"/`null roar (summoner)` in the CASC sheet), the same
    /// payload as [`Self::HowlOfTerror`] with a positive `Roa1`. Sources:
    /// `engine-external:roar-family`.
    Roar,
    /// FOUNDATION checkpoint 47: `AUsl` ("Dreadlord - Sleep"), a **unit-target** cast whose whole
    /// payload is a stun of `Usl1` seconds (`ABILITY_RLF_STUN_DURATION_USL1`, vendor/common.j :7841)
    /// that **ends the moment the sleeping unit takes damage**: Warsmash's
    /// `CUnitDefaultSleepListener` removes every `SLEEPING` state-mod buff from the target on any
    /// damage it takes, and `CAbilitySleep` gives the state as `getAbilityDuration` (`adur`/`ahdu`).
    /// The map's two rows write `Usl1` and `adur`/`ahdu` to the same number. Sources:
    /// `docs/engine-external-evidence.md` `engine-external:sleep`.
    Sleep,
    /// FOUNDATION checkpoint 47: `AHbn` ("Blood Mage - Banish"), a **unit-target** cast that puts
    /// the body into the engine's **ethereal** state for `adur`/`ahdu`: it moves at `1 - Hbn1`
    /// (`ABILITY_RLF_MOVEMENT_SPEED_REDUCTION_PERCENT_HBN1`, vendor/common.j :9401), cannot attack,
    /// and takes the `EtherealDamageBonus` table's multiplier from spells and magic (1.66 for both
    /// on the stock table the map does not override) while normal-damage-type physical hits deal
    /// nothing to it (Warsmash `CUnitDefaultEtherealDamageModListener`). Sources:
    /// `engine-external:banish`.
    Banish,
    /// FOUNDATION checkpoint 48: `Asds` (CASC `AbilityData.slk` comment "Goblin Sapper -
    /// Self-Destruct", Warsmash `CAbilityKaboom`). A **unit-target** order whose payload is centred
    /// on the **caster**, not on the ordered body: `Dda1` is the full-damage radius, `Dda2` its
    /// amount, `Dda3`/`Dda4` the partial-damage radius and amount, and `Sds1` the building factor
    /// (vendor/common.j :8266-:8286 names all five: `ABILITY_RLF_FULL_DAMAGE_RADIUS_DDA1`,
    /// `:FULL_DAMAGE_AMOUNT_DDA2`, `:PARTIAL_DAMAGE_RADIUS`, `:PARTIAL_DAMAGE_AMOUNT`,
    /// `:BUILDING_DAMAGE_FACTOR_SDS1`). Warsmash's `doEffect` kills the caster and, on its death,
    /// enumerates `max(partialRadius, fullRadius)` around it, landing the full amount inside
    /// `fullDamageRadius` and the partial amount outside it, times `buildingDamageFactor` on a
    /// building, typed `CAttackType.SPELLS` / `CDamageType.DEMOLITION`. The map's `A03A` writes
    /// `Dda1` 500 and `Dda2` 10000 with no partial zone and `Sds1` 1. Sources:
    /// `engine-external:self-destruct`.
    SelfDestruct,
    /// FOUNDATION checkpoint 52: `Aprg` ("Purge"), a **unit-target** cast whose payload is three
    /// things on the same body: every timed status it carries is stripped (the engine's dispel
    /// loop), a **hostile** target then moves at the row's own slow - `Prg1` (`DataA`, "Movement
    /// Update Frequency" in the object editor, the "factor of DataA" the ubertip names: a value above
    /// 1 is a remaining-speed divisor, a value in (0,1] a remaining-speed fraction) recovering
    /// linearly back to full speed over `adur`/`ahdu` after a `Prg4`/`Prg5` (`DataD`/`DataE`)
    /// immobilize window - and `Prg3` (`DataC`) damages a **summoned** body. Sources:
    /// `docs/engine-external-evidence.md` `engine-external:purge`.
    ///
    /// The port prices the strip, the hostile slow and its recovery window. A row whose `Prg3` is
    /// non-zero refuses (the port classifies no body as summoned), which is every map row's shape of
    /// the four it casts here: `A0MP`, `A05R`, `A05S`, `A0JS` all write `Prg3` 0 or leave it.
    Purge,
    /// FOUNDATION checkpoint 52: `AHbz` ("Archmage - Blizzard"), a **point** cast whose payload is
    /// periodic area damage: `Hbz1` (`DataA`, "Amount Waves") waves of `Hbz2` (`DataB`, "Damage"),
    /// bounded by `Hbz6` ("Max Wave Damage"), with `Hbz5` ("Damage over Time") and `Hbz4` ("Factor
    /// Structure") as the other damage terms (Tasyen's `AbilityMetaData` field test, warcraft 3
    /// v1.31.1, Hive pastebin b2769ab7: `Hbz1` Amount Waves, `Hbz2` Damage, `Hbz3` Amount Shards,
    /// `Hbz4` Factor Structure, `Hbz5` Damage over Time, `Hbz6` Max Wave Damage, `useSpecific` exactly
    /// `AHbz,ACbz,ANrf,ACrf`).
    ///
    /// The port prices the shape the map's own rows have: `A097` (`e099`) and `A0I9` both write
    /// `Hbz1` 2 with `Hbz2` 0, `Hbz5` 0 and `Hbz6` 0 - two waves that deal nothing, no DoT, no cap -
    /// so the cast answers true and changes no number. A row whose `Hbz2`/`Hbz5` is non-zero keeps
    /// refusing: the wave *timing* (`acas` cast time plus the engine's own inter-wave interval) and
    /// the bodies a `targs1` of `_` allows are not numbers this tree states. Sources:
    /// `docs/engine-external-evidence.md` `engine-external:blizzard`.
    Blizzard,
    /// FOUNDATION checkpoint 55: `ANst` ("Beast Master - Stampede"), a **point** cast whose beasts
    /// are presentation: OpenWarcraft3 states the lifecycle ("Both are point-targeted channels, not
    /// summons", "Each lizard is a modelled, fixed-target server projectile with a captured caster
    /// generation") and names every field's consumer, and the four `ANst` rows this map casts all
    /// write `Nst3` ("Damage per lizard") **0** - so a beast that collides deals 0 in `Nst4` and the
    /// cast changes no number. A row that carries `Nst3` keeps refusing (the port prices no beast
    /// projectile's collision). Sources: `engine-external:stampede`.
    Stampede,
    /// FOUNDATION checkpoint 55: `ANcs` ("Tinkerer - Cluster Rockets"), a **point** cast whose
    /// payload is a damage budget per interval: `Ncs1` (damage per interval), `Ncs2` (the interval),
    /// `Ncs4` (the shared budget one interval may deal), `Ncs5` (the structure factor, a *multiplier*
    /// whose base row is 1) and `Ncs6` (the sequence window), then `BNcs`'s stun for the row's own
    /// `adur` on the **ground** victims of the first wave. `Ncs3` (the rocket count) is presentation
    /// and does not multiply the damage. Sources: `engine-external:cluster-rockets` (OpenWarcraft3'
    /// field table and Warsmash's `CAbilityClusterRockets.doChannelTick`).
    ClusterRockets,
    /// FOUNDATION checkpoint 55: `ANsi` ("Dark Ranger - Silence"), a **point** cast whose fields are
    /// a **flag set** and two signed fractions: `Nsi1` (`silenceFlags`, which channel kinds to block),
    /// `Nsi2` (miss chance), `Nsi3`/`Nsi4` (movement/attack speed, positive = faster). The map's one
    /// row (`A0YU`) writes `Nsi1` **0** - no channel blocked - and `Nsi3` 0.2, so its payload is a
    /// fifth of the body's movement speed for `adur`/`ahdu`. A row that writes `Nsi1` keeps refusing:
    /// the port's lane rows cast nothing, so a channel block has no term to land on. Sources:
    /// `engine-external:silence-flags`.
    Silence,
    /// FOUNDATION checkpoint 55: `ANbr` ("Battle Roar"), an **immediate** cast whose payload is
    /// `Nbr1` as a **flat** attack-damage increase on the caster's own bodies inside `aare` for
    /// `adur`/`ahdu` - the flat sibling of [`Self::Roar`]'s `Roa1` fraction (ScrewTheTrees: "Unlike
    /// roar, it provides a flat damage increase", and its stock `DataA1` 10 is a flat +10 rather than
    /// a 1.10 multiplier). Sources: `engine-external:battle-roar`.
    BattleRoar,
    /// FOUNDATION checkpoint 55: `ANfl`/`ACfl` ("Sea Witch - Forked Lightning"), a **unit-target**
    /// order whose payload is the same travelling corridor `AUcs` carries - but with `Ocl2` ("Target
    /// Count") in the position `AUcs` puts its damage cap, so the wave stops after `Ocl2` bodies
    /// instead of after a total. `Ocl1` is the damage per target, `Ucs3` the distance and `Ucs4` the
    /// final half-width, growing from `aare`. Sources: `engine-external:forked-lightning`.
    ForkedLightning,
}

impl CastKind {
    pub fn from_base(base: &str) -> Option<Self> {
        match base {
            "Awfb" => Some(Self::Firebolt),
            "AUfa" => Some(Self::FrostArmor),
            "Ablo" => Some(Self::Bloodlust),
            "Aslo" => Some(Self::Slow),
            "AUin" => Some(Self::Inferno),
            "AHtb" => Some(Self::Thunderbolt),
            "AUcs" => Some(Self::CarrionSwarm),
            "AEfk" => Some(Self::FanOfKnives),
            "AOcl" => Some(Self::ChainLightning),
            "ANab" => Some(Self::AcidBomb),
            "Afae" => Some(Self::FaerieFire),
            "Acht" => Some(Self::HowlOfTerror),
            "Aroa" => Some(Self::Roar),
            "AUsl" => Some(Self::Sleep),
            "AHbn" => Some(Self::Banish),
            "Asds" => Some(Self::SelfDestruct),
            "Aprg" => Some(Self::Purge),
            "AHbz" => Some(Self::Blizzard),
            // FOUNDATION checkpoint 55: the five bases the last thirteen walls needed. `ACfl` is the
            // map's own alias of `ANfl` (ScrewTheTrees lists the pair as "RawCode `ANfl ACfl`"), so
            // both spellings land on the same kind.
            "ANst" => Some(Self::Stampede),
            "ANcs" => Some(Self::ClusterRockets),
            "ANsi" => Some(Self::Silence),
            "ANbr" => Some(Self::BattleRoar),
            "ANfl" | "ACfl" => Some(Self::ForkedLightning),
            _ => None,
        }
    }

    /// The base order string (the map's own `IssueTargetOrder` strings for these bases).
    pub fn order(self) -> &'static str {
        match self {
            Self::Firebolt => "firebolt",
            Self::FrostArmor => "frostarmor",
            Self::Bloodlust => "bloodlust",
            Self::Slow => "slow",
            Self::Inferno => "dreadlordinferno",
            Self::Thunderbolt => "thunderbolt",
            Self::CarrionSwarm => "carrionswarm",
            Self::FanOfKnives => "fanofknives",
            Self::ChainLightning => "chainlightning",
            Self::AcidBomb => "acidbomb",
            Self::FaerieFire => "faeriefire",
            Self::HowlOfTerror => "howlofterror",
            Self::Roar => "roar",
            Self::Sleep => "sleep",
            Self::Banish => "banish",
            Self::SelfDestruct => "selfdestruct",
            Self::Purge => "purge",
            Self::Blizzard => "blizzard",
            Self::Stampede => "stampede",
            Self::ClusterRockets => "clusterrockets",
            Self::Silence => "silence",
            Self::BattleRoar => "battleroar",
            Self::ForkedLightning => "forkedlightning",
        }
    }

    /// Whether the cast names a point (`IssuePointOrder*`), not a unit.
    ///
    /// FOUNDATION checkpoint 55: `stampede`, `clusterrockets` and `silence` are point casts too - the
    /// three the map orders with `IssuePointOrder*` at `:10279`, `:53350`, `:54833`, `:57071` and
    /// `:35582`. A `forkedlightning` is deliberately **not** here: its order names a unit (the engine
    /// then aims the corridor at that body's point, `engine-external:forked-lightning`) and
    /// [`Self::corridor`] is the flag that describes it.
    pub fn is_point(self) -> bool {
        matches!(self, Self::Inferno | Self::CarrionSwarm | Self::Blizzard | Self::Stampede | Self::ClusterRockets | Self::Silence)
    }
    /// Whether the cast names **nothing** (`IssueImmediateOrder`): the payload is the area around
    /// the caster itself. FOUNDATION checkpoint 45; checkpoint 55 adds `battleroar`.
    pub fn is_immediate(self) -> bool {
        matches!(self, Self::FanOfKnives | Self::HowlOfTerror | Self::Roar | Self::BattleRoar)
    }

    /// FOUNDATION checkpoint 55: whether the payload is a **travelling corridor** aimed from the
    /// caster at the ordered body's point - [`Self::ForkedLightning`], which takes a unit-target
    /// order (the map's `IssueTargetOrder(Pdt,"forkedlightning",hdt)`) but lands along the wave
    /// `AUcs` already models. The other corridor base ([`Self::CarrionSwarm`]) is a point cast.
    pub fn corridor(self) -> bool {
        matches!(self, Self::ForkedLightning)
    }

    /// Whether this cast is one of the six payloads FOUNDATION checkpoint 45 added (the kinds behind
    /// [`Caps::order_payloads`]).
    pub fn order_payload(self) -> bool {
        matches!(self, Self::FanOfKnives | Self::ChainLightning | Self::AcidBomb | Self::FaerieFire | Self::HowlOfTerror | Self::Roar)
    }

    /// FOUNDATION checkpoint 48: whether the payload is an area around the **caster** rather than
    /// around the ordered body - an [`Self::SelfDestruct`], whose `doEffect` never reads the target
    /// (Warsmash `CAbilityKaboom`). The order it answers is still a unit-target one, so it cannot
    /// use [`Self::is_immediate`].
    pub fn caster_centred(self) -> bool {
        matches!(self, Self::SelfDestruct)
    }

    /// FOUNDATION checkpoint 40: the **damage type** the engine's own row carries for this base.
    ///
    /// Hive 316271's per-base table (`engine-external:ability-damage-type`) lists `Awfb` under
    /// `Fire` and `AHtb`/`AUcs` under `Sonic`, and every one of those types is in the family that
    /// bypasses armour. The port only asks the column whether it is `DAMAGE_TYPE_NORMAL` or not
    /// ([`crate::episode::spell_damage`]), so carrying the exact type costs nothing and keeps the
    /// record honest as to which number the base names. A base whose row carries no damage at all
    /// ([`Self::FrostArmor`] and friends) answers 0, and no arm reads it.
    pub fn ability_damage_type(self) -> i32 {
        match self {
            Self::Firebolt => super::DAMAGE_TYPE_FIRE,
            Self::Thunderbolt | Self::CarrionSwarm => super::DAMAGE_TYPE_SONIC,
            // FOUNDATION checkpoint 45: the three the Hive 316271 table puts in its own rows -
            // `Fan of Knives` under `Enhanced`, `Chain Lightning` under `Lightning` and
            // `Acid Bomb` under `Shadow Strike` (common.j :2364). All three read "bypasses Armor".
            Self::FanOfKnives => super::DAMAGE_TYPE_ENHANCED,
            Self::ChainLightning => super::DAMAGE_TYPE_LIGHTNING,
            Self::AcidBomb => super::DAMAGE_TYPE_SHADOW_STRIKE,
            // FOUNDATION checkpoint 47: a sleep and a banish deal no damage at all - the sleep is a
            // stun and the banish is the ethereal state, both of which carry no number of their
            // own, so the column stays 0 and no arm reads it.
            Self::FrostArmor | Self::Bloodlust | Self::Slow | Self::Inferno | Self::FaerieFire | Self::HowlOfTerror | Self::Roar | Self::Sleep | Self::Banish | Self::Purge | Self::Stampede | Self::Silence | Self::BattleRoar => 0,
            // FOUNDATION checkpoint 48: the self-destruct's blast, `CDamageType.DEMOLITION`
            // (Warsmash `CAbilityKaboom`, common.j :2348).
            Self::SelfDestruct => super::DAMAGE_TYPE_DEMOLITION,
            // FOUNDATION checkpoint 55: the three bases this checkpoint fires, from Hive 316271's
            // per-base table as `engine-external:ability-damage-type` registers it - `Cluster
            // Rockets` under **Force** (Warsmash's `doChannelTick` passes `CDamageType.FIRE`, the
            // reimplementation's own choice; the retail table's row is the engine's statement and
            // wins), `Blizzard` under **Cold**, and `Forked Lightning` in the **Lightning** row beside
            // Chain Lightning ("Chain Lightning Forked Lightning ... Same as Magic"). All three
            // bypass armour, which is the only thing the port's pipeline asks the column.
            Self::ClusterRockets => super::DAMAGE_TYPE_FORCE,
            Self::Blizzard => super::DAMAGE_TYPE_COLD,
            Self::ForkedLightning => super::DAMAGE_TYPE_LIGHTNING,
        }
    }
}

/// One level of a [`CastSpec`]: the `war3map.w3a` value, else the CASC base value.
#[derive(Debug, Clone, PartialEq)]
pub struct CastLevel {
    pub data_a: f32,
    pub data_b: f32,
    pub dur: f32,
    pub hero_dur: f32,
    pub cost: f32,
    pub range: f32,
    /// `atar` words.
    pub targets: Vec<String>,
    /// `abuf` (0 when the ability names none).
    pub buff: i32,
    /// FOUNDATION checkpoint 30: `aare` (base `Area`), the blast radius an [`CastKind::Inferno`]
    /// lands its stun in. The three unit-target bases keep their base row's `-` as 0.
    pub area: f32,
    /// FOUNDATION checkpoint 30: `Uin3` (base `DataC`), the seconds between the cast and the
    /// blast. 0 is immediate; the map's two `AUin` rows are 0.
    pub impact_delay: f32,
    /// FOUNDATION checkpoint 30: `Uin4` (base `UnitID`), the unit type the blast summons, 0 when the
    /// row names none. `DataB` ([`Self::data_b`]) is that summon's timed life.
    pub summon: i32,
    /// FOUNDATION checkpoint 40: `Ucs2` (base `DataB` 300), the **maximum damage** a wave may deal
    /// across the bodies it passes. 0 means the row names none.
    pub max_damage: f32,
    /// FOUNDATION checkpoint 40: `Ucs3` (`ABILITY_RLF_DISTANCE_UCS3`), how far the wave travels from
    /// the caster. 0 for every base that has no channel.
    pub distance: f32,
    /// FOUNDATION checkpoint 40: `Ucs4` (`ABILITY_RLF_FINAL_AREA_UCS4`), the corridor's radius at
    /// the far end of [`Self::distance`]. 0 for every base that has no channel.
    pub final_area: f32,
    /// FOUNDATION checkpoint 45: `Efk2` ("maximum total damage") - the bound an [`CastKind::FanOfKnives`]
    /// cast may deal across every body it hits. 0 means the row names none.
    pub max_total: f32,
    /// FOUNDATION checkpoint 45: `Efk3` ("maximum number of targets", an integer field) - how many
    /// bodies an [`CastKind::FanOfKnives`] cast may hit. 0 means the row names none.
    pub max_targets: f32,
    /// FOUNDATION checkpoint 45: `Ocl2` ("number of targets hit", an integer field) - how many
    /// bodies a [`CastKind::ChainLightning`] cast may hit in total, the first one included. 0 means
    /// the row names none.
    pub jumps: f32,
    /// FOUNDATION checkpoint 45: `Ocl3` ("damage reduction per target") - the fraction each
    /// [`CastKind::ChainLightning`] jump is scaled by (`1 - Ocl3`). Negative on the map's row, i.e.
    /// each jump hits harder than the one before.
    pub jump_reduction: f32,
    /// FOUNDATION checkpoint 45: `Nab3`/`Fae1` ("armor penalty"/"defense reduction", integer
    /// fields) - the armour an [`CastKind::AcidBomb`] or [`CastKind::FaerieFire`] cast removes from
    /// its target for `dur` (`ahdu` on a hero). 0 means the row names none.
    pub armor_cut: f32,
    /// FOUNDATION checkpoint 45: `Nab5` ("secondary damage") - the damage of each [`CastKind::AcidBomb`]
    /// tick.
    pub tick: f32,
    /// FOUNDATION checkpoint 45: `Nab6` ("damage interval") - the seconds between two
    /// [`CastKind::AcidBomb`] ticks.
    pub tick_interval: f32,
    /// FOUNDATION checkpoint 45: `Roa1` ("damage increase percent") - the fraction an
    /// [`CastKind::HowlOfTerror`]/[`CastKind::Roar`] cast adds to the target's own attack damage
    /// while the buff lives (negative on the map's howl rows).
    pub damage_fraction: f32,
    /// FOUNDATION checkpoint 47: `Usl1` (`ABILITY_RLF_STUN_DURATION_USL1`, vendor/common.j :7841) -
    /// how long an [`CastKind::Sleep`] keeps its target asleep. 0 on every other base; the map's two
    /// rows write it and `adur`/`ahdu` to the same number.
    pub stun_duration: f32,
    /// FOUNDATION checkpoint 47: `Hbn1` (`ABILITY_RLF_MOVEMENT_SPEED_REDUCTION_PERCENT_HBN1`,
    /// vendor/common.j :9401) - the fraction a [`CastKind::Banish`] takes off the target's movement
    /// speed while it is ethereal. 0 on every other base.
    pub move_speed_slow: f32,
    /// FOUNDATION checkpoint 48: `Dda1` (`ABILITY_RLF_FULL_DAMAGE_RADIUS_DDA1`, vendor/common.j
    /// :8266) - the radius a [`CastKind::SelfDestruct`] hits at its **full** amount. 0 on every
    /// other base (`Dda1` is a field only the `Asds` rows carry).
    pub full_radius: f32,
    /// FOUNDATION checkpoint 48: `Dda3` (`ABILITY_RLF_PARTIAL_DAMAGE_RADIUS`, :8276) - the outer
    /// radius a self-destruct's partial amount reaches. 0 on every other base.
    pub partial_radius: f32,
    /// FOUNDATION checkpoint 48: `Dda4` (`ABILITY_RLF_PARTIAL_DAMAGE_AMOUNT`, :8281) - the amount
    /// between [`Self::full_radius`] and [`Self::partial_radius`]. 0 on every other base.
    pub partial_damage: f32,
    /// FOUNDATION checkpoint 52: `Hbz2` (`DataB`, "Damage") - one wave of an
    /// [`CastKind::Blizzard`]. 0 on every other base.
    pub wave_damage: f32,
    /// FOUNDATION checkpoint 52: `Hbz5` ("Damage over Time") - the blizzard's second damage term.
    pub wave_dot: f32,
    /// FOUNDATION checkpoint 52: `Hbz6` ("Max Wave Damage") - the cap a blizzard's wave damage
    /// takes across the bodies it hits. 0 means the row names none.
    pub max_wave_damage: f32,
    /// FOUNDATION checkpoint 52: `Prg4` (`DataD`, "Unit Pause Duration") - the seconds an
    /// [`CastKind::Purge`] locks a non-hero target's movement before the slow starts recovering
    /// (`Prg5`/`DataE` is the hero window; a lane row and the stage are never heroes, so the
    /// non-hero one is the only number read). 0 on every other base.
    pub pause: f32,
    /// FOUNDATION checkpoint 55: the seconds between two damage **intervals** of a periodic cast -
    /// `Ncs2` of a [`CastKind::ClusterRockets`] row, and the ability's own cast time (`acas`) for an
    /// [`CastKind::Blizzard`], which Warsmash and ScrewTheTrees agree is the inter-wave interval
    /// ("`this.waveDelay = getCastingTime(); setCastingTime(0);`" / "Value - Cast Time is the
    /// interval between waves"). 0 on every other base.
    pub interval: f32,
    /// FOUNDATION checkpoint 55: `Ncs6` ("Duration", `ABILITY_RLF_EFFECT_DURATION`) - the length of a
    /// cluster rockets' damage sequence, which is **not** the row's `adur` (that one is the stun's). 0
    /// on every other base.
    pub sequence: f32,
    /// FOUNDATION checkpoint 55: `Hbz1` ("Amount Waves") - how many waves a blizzard casts. 0 on
    /// every other base.
    pub waves: f32,
    /// FOUNDATION checkpoint 55: `Nsi3` (`ABILITY_RLF_MOVEMENT_SPEED_MODIFIER`) - the **signed**
    /// movement-speed fraction a [`CastKind::Silence`] row applies (positive = faster). 0 on every
    /// other base.
    pub move_speed_delta: f32,
    /// FOUNDATION checkpoint 55: `Nsi4` (`ABILITY_RLF_ATTACK_SPEED_MODIFIER`) - the signed
    /// attack-speed fraction of a [`CastKind::Silence`] row. 0 on every other base, and 0 on the one
    /// row this map casts.
    pub attack_speed_delta: f32,
    /// FOUNDATION checkpoint 48: `Sds1` (`ABILITY_RLF_BUILDING_DAMAGE_FACTOR_SDS1`, :8286) - the
    /// factor a self-destruct's damage takes on a building. 0 on every other base; a `Sds1` the row
    /// leaves unwritten is 0, and the cast arm refuses rather than pricing a building at nothing.
    pub building_factor: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CastSpec {
    pub kind: CastKind,
    pub order: String,
    /// `amsp` when the map sets it (a missile ability's travel speed).
    pub missile_speed: Option<f32>,
    pub levels: Vec<CastLevel>,
}

/// The `war3map.w3a` base of every metamorphosis row (`AEme`, the Demon Hunter's Metamorphosis).
/// FOUNDATION checkpoint 27: the base whose `metamorphosis` order swaps a unit's type.
pub const MORPH_BASE: &str = "AEme";

/// The order string an `AEme` row answers. The map overrides `aord` on none of its 15 rows, and
/// `metamorphosis` is the order `OrderId("metamorphosis")`/`IssueImmediateOrder(u,"metamorphosis")`
/// name at all 10 of the script's cast sites (`:5288`, `:11084`, `:19439`, `:25195`, `:25371`,
/// `:30869`, `:52436`, `:64678`, `:70151`, `:76829`).
pub const MORPH_ORDER: &str = "metamorphosis";

/// One level of an `AEme` row: the two unit types it swaps between and its timing.
///
/// Field ids (`war3map.w3a`): `Eme1` is the row's **normal** form unit and `Emeu` its **alternate**
/// form (`docs/engine-external-evidence.md`, `engine-external:metamorphosis-forms`), `ahdu`/`adur`
/// its "Duration - Hero"/"Duration - Normal" numbers and `amcs` its mana cost (`Eme2` is the morph
/// flags, `Eme3` the altitude-adjustment duration, `Eme4` the landing delay and `Eme5` the alternate
/// form's hit-point bonus).
///
/// A cast swaps to whichever of the pair the caster is not: from the normal form it becomes the
/// alternate form, and from the alternate form it is the revert. Both sides are what the map's own
/// table holds (`Zco` `:13080-:13106`, `Co` `:85544-:85550`, a symmetric pair), and the map's forms
/// carry the row on both sides, which is why the symmetric swap is all the port needs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MorphLevel {
    /// `Eme1`@level: the normal form unit.
    pub normal: i32,
    /// `Emeu`@level: the alternate form unit.
    pub alternate: i32,
    /// `ahdu`@level: how long the other form lasts; 0 means until the ability is used again
    /// (`engine-external:metamorphosis-forms`).
    pub duration: f32,
    /// `adur`@level: the take-off hold - how long the unit stands before the swap takes effect. The
    /// map's 15 rows all set it to 0 (instant).
    pub take_off: f32,
    /// `amcs`@level: mana the cast costs.
    pub cost: f32,
}

/// One `AEme` ability: its order string and its per-level rows.
#[derive(Debug, Clone, PartialEq)]
pub struct MorphSpec {
    pub order: String,
    pub levels: Vec<MorphLevel>,
}

/// The `war3map.w3a` base of every berserk row (`Absk`; the CASC `AbilityData.slk` row's comments
/// read `Beserk`). FOUNDATION checkpoint 31.
pub const BERSERK_BASE: &str = "Absk";

/// The order string an `Absk` row answers. The map issues it at all four of its sites
/// (`:21011`, `:52287`, `:58499`, `:64830`) as `IssueImmediateOrder(u,"berserk")`, and no site uses
/// the id form.
pub const BERSERK_ORDER: &str = "berserk";

/// The `war3map.w3a` base of every dummy aura row the port models (`AOae`, the CASC `AbilityData.slk`
/// row whose comments read `Chieftain - Endurance Aura`). FOUNDATION checkpoint 31.
pub const AURA_BASE: &str = "AOae";

/// FOUNDATION checkpoint 54: the `war3map.w3a` base of the friendly **life-regeneration** aura a
/// script dummy carries - `AUau`, the CASC `AbilityData.slk` comment "Death Knight - Unholy Aura"
/// (`scratch/cp31/AbilityData.slk`, the sheet `engine-external:ability-data-rows` registers; its
/// `targs1` is `air,ground,friend,self,vuln,invu`).
///
/// Its payload is the pair `Uau1`/`Uau2`, named verbatim by the vendored 1.31 JASS hints
/// (`ABILITY_RLF_MOVEMENT_SPEED_INCREASE_PERCENT_UAU1` = `Uau1`,
/// `ABILITY_RLF_LIFE_REGENERATION_INCREASE_PERCENT` = `Uau2`, `scratch/cp31/common.lua`), so the
/// row's life term is an **increase percent** of the body's own regeneration rate - the rate the
/// port already holds per type (`MapData::spell_life`'s `uhpr` through the parent chain). The map's
/// `A10K` (`h08M`) writes `Uau1` 0 and `Uau2` 2.0; `docs/engine-external-evidence.md`
/// `engine-external:regen-auras` is the decision record.
pub const LIFE_REGEN_AURA_BASE: &str = "AUau";

/// FOUNDATION checkpoint 54: `Uau1` - the movement-speed increase percent of an
/// [`LIFE_REGEN_AURA_BASE`] row. 0 on every row this map admits, so no friendly movement aura.
pub const LIFE_AURA_MOVE_FIELD: &str = "Uau1";

/// FOUNDATION checkpoint 54: `Uau2` (`ABILITY_RLF_LIFE_REGENERATION_INCREASE_PERCENT`) - the life
/// regeneration increase percent of a [`LIFE_REGEN_AURA_BASE`] row, as a fraction (`2.0` = +200 %).
pub const LIFE_AURA_FIELD: &str = "Uau2";

/// FOUNDATION checkpoint 54: the `war3map.w3a` base of the friendly **mana-regeneration** aura a
/// script dummy carries - ``AHab``, the CASC `AbilityData.slk` comment "Arch Mage - Brilliance
/// Aura" (`targs1` `air,ground,friend,self,vuln,invu`). Its payload is `Hab1`,
/// `ABILITY_RLF_MANA_REGENERATION_INCREASE` in the vendored JASS hints - a **flat** mana per second
/// added to the bodies the aura covers. The map's `A10M` (`h08M`) writes `Hab1` 1.75.
pub const MANA_REGEN_AURA_BASE: &str = "AHab";

/// FOUNDATION checkpoint 54: `Hab1` (`ABILITY_RLF_MANA_REGENERATION_INCREASE`) - the mana per second
/// a [`MANA_REGEN_AURA_BASE`] row adds to its carrier and the bodies it covers.
pub const MANA_AURA_FIELD: &str = "Hab1";

/// FOUNDATION checkpoint 54: `AInv` - the stock "Inventory" ability (`AbilityData.slk` comment
/// "Inventory", with no per-level data column at all), which grants a unit the item-carrying slots
/// the object editor calls its inventory. The port models no item and no inventory state (no
/// `UnitAddItem` of this map's handlers reaches a script dummy; checkpoint 34's item-charge store is
/// the map's counters, not an item), so a body carrying the row carries no number with it. The map's
/// `h067`/`h0AF` carry it beside `Avul`. `docs/engine-external-evidence.md`
/// `engine-external:inventory-row`.
pub const INVENTORY_ROW: &str = "AInv";

/// FOUNDATION checkpoint 46: the `war3map.w3a` base of the **third** kind of dummy aura - `ACac`,
/// the CASC `AbilityData.slk` comment "Command Aura". Its payload is `Cac1` at the row's own level,
/// the fraction of damage dealt its allies gain inside `aare` (`episode::data`'s `DataAura` reads
/// the same field for the One Piece grants `A0KR`/`A0WQ`). The aura's own map rows split by sign and
/// by `atar`: a positive `Cac1` on `friend`/`self` is a buff to the carrier's side, a negative one
/// on `enemies` is a reduction of theirs. Only the first shape is a number this port computes (an
/// enemy lane row's own attack damage is not), so only it is admitted.
pub const COMMAND_AURA_BASE: &str = "ACac";

/// FOUNDATION checkpoint 38: the `war3map.w3a` base of the **second** kind of dummy aura - `AHad`,
/// the CASC `AbilityData.slk` comment "Paladin - Devotion Aura" (`scratch/cp31/AbilityData.slk`, the
/// sheet `engine-external:ability-data-rows` registers). Its payload is `Had1`, the armour the
/// carrier's side gains (positive) or its enemies lose (negative), inside `aare` for whichever
/// bodies the row's `atar` names.
///
/// The map's five `AHad` rows are all the negative shape: `Had1` -10 to -20, `atar`
/// `air,enemies,ground`, carried by the effect dummies `e03D` (`A0GU`), `e05Q` (`A05Y`) and `h076`
/// (`A0DF`) and written onto the `h0F5` carrier dummies of `p6o` (`:64066`, `A0GN`), `SVo`
/// (`:27581`, `A0H9`) and `p6o`'s second branch. `docs/engine-external-evidence.md`
/// `engine-external:armor-aura` is the decision record.
pub const ARMOR_AURA_BASE: &str = "AHad";

/// FOUNDATION checkpoint 47: the `war3map.w3a` base of **Bash** - `AHbh` (CASC `AbilityData.slk`
/// comment "Mountain King - Bash"). Its payload is a roll on the carrier's own swing: with
/// probability `Hbh1` (`ABILITY_RLF_CHANCE_TO_BASH`, vendor/common.j :8021) the swing lands
/// `Hbh3` (`ABILITY_RLF_DAMAGE_BONUS_HBH3`, :8031) extra damage, is scaled by `1 + Hbh2`
/// (`ABILITY_RLF_DAMAGE_MULTIPLIER_HBH2`, :8026) and stuns the target for `adur`/`ahdu`.
/// Warsmash's `generalPassives.json` entry for `AHbh`/`AOcr`/`ANdb` is the source for the shape:
/// an attack pre-damage listener that rolls `randomBoundedFloat(100) < DataA`, then
/// `addDamageDealtMultiplier(DataB)` when it is non-zero, `addBonusDamageDealt(DataC)`, and
/// `addStunBuff(attacked unit, first buff id, getAbilityDuration(target))`. Sources:
/// `docs/engine-external-evidence.md` `engine-external:bash`.
pub const BASH_BASE: &str = "AHbh";

/// FOUNDATION checkpoint 50: the `war3map.w3a` base of the **orb** row a script dummy carries -
/// `AIcb`, the CASC `AbilityData.slk` comment "Orb of Corruption". Its payload rides on the
/// carrier's own attack: `Idic` (`ABILITY_ILF_...`, the field `AbilityMetaData.slk` names "Data" at
/// index 1, comment "damage" in Tasyen's field test) is a flat bonus to the swing, `Iarp`
/// (`ABILITY_ILF_ARMOR_PENALTY_IARP`, wc3-ts-declarations; "Armor", int, `useSpecific` exactly
/// `AIcb`) is the armour **penalty** the struck body takes for `adur`/`ahdu`, and `Iob5` is the
/// attack index the effect is attached to. The orb does not stack - a new hit only refreshes the
/// duration (Hive 340840) - and, being an orb effect, it lands only on a swing the unit was
/// **ordered** to make, not on one its own acquisition picked (same thread). Sources:
/// `docs/engine-external-evidence.md` `engine-external:orb-corruption`.
pub const ORB_BASE: &str = "AIcb";

/// One `AIcb` row: the swing's bonus damage and the armour penalty it leaves.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OrbSpec {
    /// `Idic` - flat damage added to the swing (base row 5; every map row writes 0).
    pub damage: f32,
    /// `Iarp` (`ABILITY_ILF_ARMOR_PENALTY_IARP`) - the armour the struck body loses, applied as a
    /// `-Iarp` delta for the row's duration. 0 on a row that would leave no armour term.
    pub armor: f32,
    /// `adur` - seconds on a non-hero body (the base row's `Dur1` 5).
    pub duration: f32,
    /// `ahdu` - seconds on a hero body (the base row's `HeroDur1` 5).
    pub hero_duration: f32,
}

/// FOUNDATION checkpoint 50: the two **visibility** bases a script dummy's kit carries - `Agho`
/// (CASC `AbilityData.slk` comment "Ghost") and `Apiv` ("Permanent Invisibility"). Neither is a
/// `war3map.w3a` row this map defines (`Agho` is the stock code itself), so they are named here
/// rather than read out of the map's table.
///
/// Their whole payload is the three boolean level fields `Gho1`/`Gho2`/`Gho3`
/// (`AbilityMetaData.slk` `data` 1/2/3, `type` bool; `Gho1`'s `useSpecific` is exactly `Agho,Apiv`)
/// and, on `Apiv`, the duration (`Dur1`/`HeroDur1` 2 on the base row - a fade time). The map's own
/// `common.j` names all three: `Gho1` `ABILITY_BLF_AUTO_ACQUIRE_ATTACK_TARGETS` (:10340), `Gho2`
/// `ABILITY_BLF_IMMUNE_TO_MORPH_EFFECTS_GHO2` (:10345), `Gho3` `ABILITY_BLF_DO_NOT_BLOCK_BUILDINGS`
/// (:10350). The port models no visibility state (no native reads one and no body of the map ever
/// targets a script dummy), and of the three fields the one the port *does* price is `Gho1`: whether
/// the engine picks targets for the body on its own ([`ArmedDummy::auto_acquire`]). Sources:
/// `docs/engine-external-evidence.md` `engine-external:ghost-rows`.
pub const GHOST_BASE: &str = "Agho";

/// `Apiv`, "Permanent Invisibility" - the second visibility base ([`GHOST_BASE`]).
pub const PERMANENT_INVIS_BASE: &str = "Apiv";

/// `Gho1` - the boolean level field `ABILITY_BLF_AUTO_ACQUIRE_ATTACK_TARGETS` (vendor/common.j
/// :10340) both [`GHOST_BASE`] and [`PERMANENT_INVIS_BASE`] rows carry.
pub const AUTO_ACQUIRE_FIELD: &str = "Gho1";

/// One `AHbh` row: the roll's four numbers.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BashSpec {
    /// `Hbh1`: the chance, in **percent** (the engine rolls `0..100` against it).
    pub chance: f32,
    /// `Hbh2`: a damage multiplier added to the swing (`1 + Hbh2`), 0 when the row leaves it alone.
    pub multiplier: f32,
    /// `Hbh3`: flat damage added to the swing.
    pub bonus: f32,
    /// `adur`: the stun's seconds on a non-hero target.
    pub duration: f32,
    /// `ahdu`: the stun's seconds on a hero target.
    pub hero_duration: f32,
}

impl BashSpec {
    /// Whether the row is a **pure stun** - no bonus damage and no multiplier. The map's `A0CX` is
    /// the shape the census's `UnitAddAbility` wall names; a row that also carries damage is priced
    /// by the same proc (the swing's own attack type and damage type), but only the pure shape is
    /// admitted as a *write* in this checkpoint, because the bonus number's own damage type is the
    /// carrier's attack and no map row exercises the other shape through a write.
    pub fn pure_stun(&self) -> bool {
        self.bonus == 0.0 && self.multiplier == 0.0
    }
}

/// FOUNDATION checkpoint 47: the `war3map.w3a` base of **Phoenix Fire** - `Apxf` (CASC
/// `AbilityData.slk` comment "Blood Mage - Phoenix Fire"). It is not an order: the carrier fires by
/// itself. Warsmash's `CAbilityPhoenixFire.onTick` fires every `Cooldown` at **every** unit inside
/// `Area of Effect` that `targetsAllowed` allows and `canReach` covers, launching the carrier's
/// first attack at it for `Initial Damage` (`pxf1`); `Damage Per Second` (`pxf2`) is loaded but not
/// used by that implementation, and the map's row leaves it at 0. Sources:
/// `docs/engine-external-evidence.md` `engine-external:phoenix-fire`.
pub const PHOENIX_FIRE_BASE: &str = "Apxf";

/// One `Apxf` row: the self-fired bolt's numbers.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PhoenixFireSpec {
    /// `pxf1` (`ABILITY_RLF_INITIAL_DAMAGE_PXF1`, vendor/common.j :9441).
    pub initial_damage: f32,
    /// `pxf2` (`ABILITY_RLF_DAMAGE_PER_SECOND_PXF2`, :9446). The engine's own field; Warsmash's
    /// implementation does not use it, and only a row with 0 is admitted.
    pub damage_per_second: f32,
    /// `aare`: how far from the carrier a body may stand to be hit.
    pub radius: f32,
    /// `acdn`: seconds between two volleys.
    pub cooldown: f32,
    /// `adur`/`ahdu`. The implementation above does not read it; carried so the record is exact.
    pub duration: f32,
}

/// One level of an `Absk` row.
///
/// The field names are the vendored 1.31 JASS hints this repository already cites for `AEme`
/// (`https://github.com/Leginion/wc3-131-jass-hints-for-lua` `common.lua`, fetched 2026-11-16),
/// verbatim:
///
/// ```text
/// ABILITY_RLF_MOVEMENT_SPEED_INCREASE_BSK1 = ConvertAbilityRealLevelField('bsk1')
/// ABILITY_RLF_ATTACK_SPEED_INCREASE_BSK2 = ConvertAbilityRealLevelField('bsk2')
/// ABILITY_RLF_DAMAGE_TAKEN_INCREASE = ConvertAbilityRealLevelField('bsk3')
/// ```
///
/// The stock row they describe is the WC3 Berserk: `AbilityData.slk` `Absk` carries `DataA1` 0.2,
/// `DataB1` 0.5 and `DataC1` 0.5, and `DataC1` is the number this repository already holds as
/// `A11Z_DAMAGE_TAKEN` (`episode.rs`, 0.5). `bsk1`/`bsk2`/`bsk3` are `DataA`/`DataB`/`DataC` by
/// `AbilityMetaData.slk`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BerserkLevel {
    /// `bsk1`: movement-speed delta.
    pub move_speed: f32,
    /// `bsk2`: attack-speed delta.
    pub attack_speed: f32,
    /// `bsk3`: damage-taken delta, added to `1` while the buff lives.
    pub damage_taken: f32,
    /// `adur`: seconds on a non-hero caster.
    pub dur: f32,
    /// `ahdu`: seconds on a hero caster.
    pub hero_dur: f32,
}

/// One `Absk` row: its order string, its buff and its levels.
#[derive(Debug, Clone, PartialEq)]
pub struct BerserkSpec {
    pub order: String,
    /// `abuf`, 0 when the row names none.
    pub buff: i32,
    pub levels: Vec<BerserkLevel>,
}

/// One `AOae` row a script dummy may carry: the enemy movement slow the map's dummy carriers are.
/// `MapData::spell_dummy_auras` admits only rows of that shape (a negative `Oae1`, a zero `Oae2`
/// and an `atar` that names `enemies`); everything else stays unmodelled rather than approximated.
///
/// FOUNDATION checkpoint 38 adds the [`ARMOR_AURA_BASE`] rows to the same type: one of the two
/// payload channels is non-zero on every admitted row, the other two are 0.
///
/// FOUNDATION checkpoint 46 adds the [`COMMAND_AURA_BASE`] rows: `Cac1` is a **damage-dealt
/// fraction** the aura's allies receive (`episode::data` reads the same field for the One Piece
/// grants), so an admitted row's payload is [`AuraSpec::damage`] and the other three are 0.
///
/// FOUNDATION checkpoint 54 adds two more shapes: an `AOae` row whose `Oae1` is 0 and whose `Oae2`
/// is positive with a `friend`/`self` `atar` (a **friendly attack-speed** aura, [`Self::attack_speed`]
/// non-zero), and the [`LIFE_REGEN_AURA_BASE`]/[`MANA_REGEN_AURA_BASE`] rows, whose payload is
/// [`Self::life_regen`] and [`Self::mana_regen`] and whose other deltas are 0.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AuraSpec {
    /// `aare`, else the base row's `Area1` 900.
    pub radius: f32,
    /// `Oae1` - negative for every enemy-slow row (a movement slow); 0 on a friendly attack-speed
    /// row and on the two regeneration bases.
    pub move_speed: f32,
    /// `Oae2` - the attack-speed fraction a friendly row grants its carrier's side (the map's
    /// `A0J8` 0.45, `A10J` 0.3, `A0D1` 0.15); 0 on an enemy slow and on the regeneration bases.
    pub attack_speed: f32,
    /// `abuf`.
    pub buff: i32,
    /// FOUNDATION checkpoint 38: `Had1` of an [`ARMOR_AURA_BASE`] row - the armour the aura adds
    /// (or, negative, removes) on the bodies its `atar` names. 0 on every `AOae` row.
    pub armor: f32,
    /// FOUNDATION checkpoint 46: `Cac1` of a [`COMMAND_AURA_BASE`] row at the aura's own level -
    /// the **fraction of damage dealt** the carrier's allies gain while inside `aare`. 0 on every
    /// `AOae`/`AHad` row. It is the same channel [`crate::spell::BuffKind::Damage`] carries for a
    /// `Acht`/`Aroa` howl, read where the port computes an army body's own attack.
    pub damage: f32,
    /// FOUNDATION checkpoint 54: `Uau2` of a [`LIFE_REGEN_AURA_BASE`] row - the fraction by which
    /// the covered body's own regeneration rate is increased (`2.0` = three times the base rate).
    /// 0 on every other base.
    pub life_regen: f32,
    /// FOUNDATION checkpoint 54: `Hab1` of a [`MANA_REGEN_AURA_BASE`] row - the mana per second the
    /// covered body gains. 0 on every other base.
    pub mana_regen: f32,
}

/// FOUNDATION checkpoint 44: a script dummy type whose payload is its **own auto-attack**
/// ([`crate::episode::spell_armed_dummies`]).
///
/// The numbers are the type's weapon, resolved through its `w3u` parent chain, so a swing is priced
/// exactly the way a lane body's auto-attack is (`ua1b` + `ua1d` rolls of `ua1s`, every `ua1c`
/// seconds, at `ua1r`). `attack_speed` is `1 + Σ Isx1` over the `AIsx` rows the type carries - the
/// same fraction `crate::episode::attack_interval` adds for the army, so the dummy's interval is
/// `cd / attack_speed`.
#[derive(Debug, Clone, PartialEq)]
pub struct ArmedDummy {
    /// `ua1b` through the parent chain.
    pub dmg: i64,
    /// `ua1d` dice count.
    pub dice: i64,
    /// `ua1s` dice sides.
    pub sides: i64,
    /// `ua1c` seconds between swings, before `attack_speed`.
    pub cd: f64,
    /// `ua1r`, the range the swing needs to a world body.
    pub range: f64,
    /// `uacq` (else the `hrif` base row's 600): the acquisition radius `GetUnitAcquireRange` answers
    /// for the dummy, which `fPt` (:5228) reads to turn an attacker's order into a target check.
    pub acquire: f32,
    /// `1 + Σ Isx1` (1.0 for a type with no `AIsx` row).
    pub attack_speed: f64,
    /// FOUNDATION checkpoint 50: whether the engine's own acquisition picks a target for this body
    /// at all - the `Gho1` boolean ([`AUTO_ACQUIRE_FIELD`]) of an [`GHOST_BASE`]/[`PERMANENT_INVIS_BASE`]
    /// row the type carries. `true` for a type that carries no such row (the engine's own default,
    /// the base rows' `Gho1` 1). A type whose row writes 0 stands and fights only when ordered,
    /// which is what the map's `h04O` (`A0DA`, `Apiv` with `Gho1` 0) is.
    pub auto_acquire: bool,
    /// The rows the type carries that the port models beside the weapon - the aura rows
    /// [`crate::spell::Effect::Aura`] reads and the stat-free/order-only rows no number comes from.
    pub abilities: Vec<i32>,
    /// Checkpoint 56: the base row's `targs1` ([`crate::unit::BASE_WEAPON_TARGETS`]) - the bodies
    /// this weapon may be aimed at. The engine's own acquisition asks the weapon what it can hit
    /// (`unit.canBeTargetedBy(..., attack.getTargetsAllowed())`), so a body the list excludes is
    /// not a candidate; an empty list is the `_` row (no restriction).
    pub targets: Vec<String>,
}

impl ArmedDummy {
    /// The interval between two swings: `ua1c / (1 + Σ Isx1)`, the engine's attack-speed fraction
    /// applied the way the lane's army model applies an item's (`attack_interval`).
    pub fn interval(&self) -> f64 {
        self.cd / self.attack_speed.max(0.01)
    }
}

/// A transient aura a script dummy carries (FOUNDATION checkpoint 31): the point the dummy stands
/// at, the row's radius and deltas, and when its timed life runs out. The engine re-applies an aura
/// to whatever is inside `aare` while the carrier lives, so the port keeps the *area*, not a buff on
/// the units that happened to be inside it at the cast.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AuraSource {
    pub x: f64,
    pub y: f64,
    pub radius: f64,
    pub move_speed: f64,
    pub attack_speed: f64,
    /// FOUNDATION checkpoint 38: the `Had1` armour delta of an [`ARMOR_AURA_BASE`] row, 0 for an
    /// `AOae` one. It is read where the port computes a body's armour inside the aura.
    pub armor: f64,
    /// FOUNDATION checkpoint 46: the `Cac1` damage-dealt fraction of a [`COMMAND_AURA_BASE`] row, 0
    /// for the two other bases. It is read where the port computes an attack on the carrier's own
    /// side (an army body's, or a script dummy's swing).
    pub damage: f64,
    /// FOUNDATION checkpoint 54: the `Uau2` life-regeneration increase percent of an
    /// [`LIFE_REGEN_AURA_BASE`] row, as a fraction of the covered body's own regeneration rate
    /// ([`crate::spell::AuraSpec::life_regen`]). 0 for every other base, and the reader multiplies
    /// the body's own `uhpr` rate by `1 + it`.
    pub life_regen: f64,
    /// FOUNDATION checkpoint 54: the `Hab1` mana per second of a [`MANA_REGEN_AURA_BASE`] row, added
    /// to the covered body's own `umpr` rate. 0 for every other base.
    pub mana_regen: f64,
    /// `abuf` buff rawcode id (`0` for synthetic test sources).
    pub buff: i32,
    pub until: f64,
}

impl AuraSource {
    pub fn active(&self, now: f64) -> bool {
        now < self.until
    }

    /// Whether a unit at `(x, y)` is inside the aura at `now`.
    pub fn covers(&self, x: f64, y: f64, now: f64) -> bool {
        self.active(now) && (self.x - x).powi(2) + (self.y - y).powi(2) <= self.radius * self.radius
    }
}

/// A body's live morph: the type it now is and when it goes back (`None` = until used again).
///
/// FOUNDATION checkpoint 27. The episode keeps one per world key and presents the form instead of
/// the body's own type while it is live ([`crate::episode::EpisodeState::spell_morph_raw`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MorphForm {
    pub type_id: i32,
    /// The type the body is again when this expires.
    pub back_to: i32,
    pub until: Option<f64>,
}

impl MorphForm {
    pub fn active(&self, now: f64) -> bool {
        self.until.is_none_or(|until| now < until)
    }
}

/// A timed buff a dummy cast left on a world unit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BuffKind {
    Stun,
    FrostArmor { armor: f32 },
    Bloodlust { attack_speed: f32 },
    /// Movement and attack speed reduction fractions.
    Slow { move_speed: f32, attack_speed: f32 },
    /// FOUNDATION checkpoint 31: an `Absk` row's buff - the damage-taken increase the row's `bsk3`
    /// names, added to `1` while it lives. A row with a movement or attack-speed delta is refused at
    /// the cast (`WorldHost::berserk`), so neither is carried here.
    Berserk { damage_taken: f32 },
    /// FOUNDATION checkpoint 45: an armour delta on the body the buff lands on - `ANab`'s `Nab3` and
    /// `Afae`'s `Fae1`, which the engine applies as a negative armour buff for the ability's
    /// duration. Negative on every map row (an armour break); the port reads it wherever it prices
    /// the body's armour.
    Armor { delta: f32 },
    /// FOUNDATION checkpoint 45: a **damage-dealt** fraction on the body the buff lands on - `Acht`'
    /// and `Aroa`'s `Roa1`, the number the object editor calls "damage increase percent". Negative
    /// on the map's howl rows (a reduction) and positive on its roar row. The port reads it where it
    /// computes an army body's own attack (`crate::episode::combat`); a lane row's attack damage is
    /// not a number the port holds, which is recorded as a residual rather than applied.
    Damage { fraction: f32 },
    /// FOUNDATION checkpoint 47: an `AUsl` row's **sleep** - a stun for `Usl1` seconds that ends the
    /// moment the sleeping body takes any damage (Warsmash `CUnitDefaultSleepListener`). It is read
    /// by every reader [`Self::Stun`] is read by (the lane walk, the army's own attack gate), and
    /// the wake rule is applied where the port lands damage on the body (`EpisodeState::note_hit`).
    Sleep,
    /// FOUNDATION checkpoint 52: an `Aprg` row's **purge** - the initial movement reduction
    /// (`initial`, a fraction of the body's speed) held as a full stop for `pause` seconds and then
    /// recovering linearly to 0 over the rest of the buff's own window (`engine-external:purge`).
    /// Read by the lane walk (movement), the one reader [`Self::Slow`] has.
    Purge { initial: f32, pause: f32 },
    /// FOUNDATION checkpoint 47: an `AHbn` row's **ethereal** state - the movement-speed reduction
    /// `Hbn1`, no attack, and the `EtherealDamageBonus` table's multiplier on spells and magic
    /// (Warsmash `CUnitDefaultEtherealDamageModListener`). Read by the lane walk (movement), the
    /// army's attack gate (the body below cannot attack) and every site that prices a hit on the
    /// body (`EpisodeState::spell_ethereal_scale`).
    Ethereal { move_speed: f32 },
    /// FOUNDATION checkpoint 55: an `ANsi` row's **speed** payload - the signed fractions
    /// `Nsi3`/`Nsi4` of a [`CastKind::Silence`] cast, held for `adur`/`ahdu`. A positive fraction is
    /// a speedup (the map's `A0YU` is `Nsi3` 0.2), a negative one a slow; the lane walk adds it to
    /// the speed it already computes, so it composes with a `Slow`/`Ethereal` reduction instead of
    /// replacing it.
    Speed { move_speed: f32, attack_speed: f32 },
    /// FOUNDATION checkpoint 55: an `ANbr` row's **flat** attack-damage increase (`Nbr1`) - not a
    /// fraction: the engine adds it to the body's own swing damage. Read where the port prices an
    /// army body's own attack (`crate::episode::combat`), beside the `Damage` fraction.
    FlatDamage { amount: f32 },
}

impl BuffKind {
    /// Polarity for `UnitRemoveBuffs` (engine-approx: no engine-external table lists buff
    /// polarity; a stun is the target's harm, the other two are cast on friends). A berserk buff is
    /// harm on the body it lands on, and the map's own `N3o` (:20994-:21014) does exactly this: it
    /// strips the body's negative buffs and then re-orders `berserk`.
    pub fn negative(self) -> bool {
        match self {
            // FOUNDATION checkpoint 55: a signed speed/attack-speed fraction and a flat damage
            // amount are harm only when the number is below zero - the map's `A0YU` (+0.2 speed)
            // and `A0SL` (+70,000 damage) are buffs on the caster's own side.
            Self::Speed { move_speed, attack_speed } => move_speed < 0.0 || attack_speed < 0.0,
            Self::FlatDamage { amount } => amount < 0.0,
            _ => matches!(self, Self::Stun | Self::Slow { .. } | Self::Berserk { .. } | Self::Armor { .. } | Self::Damage { .. } | Self::Sleep | Self::Ethereal { .. } | Self::Purge { .. }),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Buff {
    pub kind: BuffKind,
    pub level: i32,
    /// When it lands (a missile's arrival) and when it expires, on the game clock.
    pub from: f64,
    pub until: f64,
}

impl Buff {
    pub fn active(&self, now: f64) -> bool {
        self.from <= now && now < self.until
    }
}

/// The abilities in a `uabi` string at level 1 (FOUNDATION checkpoint 30): the `uabi` list a unit
/// type carries is the set of abilities a unit of that type starts with, each at level 1. An empty
/// entry and a `_` are skipped.
pub fn uabi_levels(uabi: &str) -> BTreeMap<i32, i32> {
    uabi.split(',')
        .map(str::trim)
        .filter(|entry| !entry.is_empty() && *entry != "_" && entry.len() == 4)
        .map(|entry| (type_id(entry), 1))
        .collect()
}

/// One army unit type's on-attack handler.
#[derive(Debug, Clone)]
pub struct OnAttackHandler {
    pub unit: String,
    pub func: FnId,
    pub name: String,
    /// `function` line in `war3map-recovered.j`.
    pub line: usize,
    /// Why the handler is not executed (empty = ported).
    pub missing: Vec<String>,
    /// World natives the handler can reach.
    pub world: Vec<String>,
    /// FOUNDATION checkpoint 22: the same reasons against [`world_natives_cp22`], i.e. what the
    /// handler would need with every checkpoint-22 native on. Reporting only: the dispatch gate
    /// reads `missing` and [`SAMPLED_CLEAN`].
    pub missing_cp22: Vec<String>,
    /// FOUNDATION checkpoint 23: the same reasons against [`world_natives_cp23`]. Reporting only.
    pub missing_cp23: Vec<String>,
    /// FOUNDATION checkpoint 24: the same reasons against [`world_natives_cp24`]. Reporting only.
    pub missing_cp24: Vec<String>,
    /// FOUNDATION checkpoint 25: the same reasons against [`world_natives_cp25`]. Reporting only.
    pub missing_cp25: Vec<String>,
    /// FOUNDATION checkpoint 26: the same reasons against [`world_natives_cp26`]. Reporting only.
    pub missing_cp26: Vec<String>,
}

impl OnAttackHandler {
    pub fn ported(&self) -> bool {
        self.missing.is_empty()
    }

    /// Statically complete under [`Caps::CP22`] (reporting only; a superset of [`Self::ported`]).
    pub fn ported_cp22(&self) -> bool {
        self.missing_cp22.is_empty()
    }

    /// Statically complete under [`Caps::CP23`] (reporting only; a superset of [`Self::ported_cp22`]).
    pub fn ported_cp23(&self) -> bool {
        self.missing_cp23.is_empty()
    }

    /// Statically complete under [`Caps::CP24`] (reporting only; a superset of [`Self::ported_cp23`]).
    pub fn ported_cp24(&self) -> bool {
        self.missing_cp24.is_empty()
    }

    /// Statically complete under [`Caps::CP25`] (reporting only; a superset of [`Self::ported_cp24`]).
    pub fn ported_cp25(&self) -> bool {
        self.missing_cp25.is_empty()
    }

    /// Statically complete under [`Caps::CP26`] (reporting only; a superset of [`Self::ported_cp25`]).
    pub fn ported_cp26(&self) -> bool {
        self.missing_cp26.is_empty()
    }
}

/// The parsed program, the post-`main` snapshot and the on-attack handler table.
#[derive(Debug)]
pub struct SpellLayer {
    pub prog: Program,
    pub init: Arc<VmState>,
    pub handlers: BTreeMap<String, OnAttackHandler>,
    /// `EVENT_PLAYER_UNIT_ATTACKED` (common.j `ConvertPlayerUnitEvent(18)`).
    pub attacked: i32,
    /// `EVENT_UNIT_DAMAGED` (common.j `ConvertUnitEvent(52)`): the event every stage body's
    /// `TriggerRegisterUnitEvent` in the spawn functions subscribes to (`Z7F` :34055).
    pub damaged: i32,
    /// Natives the permissive initialisation host answered, with call counts.
    pub init_natives: BTreeMap<String, u32>,
    /// `GetRectCenterX/Y(Oc)`: where `Z7F` (`:34048`) creates the stage body.
    pub stage_xy: (f32, f32),
    /// Triggers registered for `EVENT_PLAYER_UNIT_ATTACKED` on `Player(5)` and `Player(6)` after
    /// `main` (`ILt` `:85273-:85278`), in registration order.
    pub attack_triggers: [Vec<u32>; 2],
    /// Every literal `CreateUnit*` type in the script that is inert (see `MapData::spell_inert`).
    pub inert_types: BTreeSet<i32>,
    /// FOUNDATION checkpoint 17: castable dummy abilities by id (`MapData::spell_casts`).
    pub casts: BTreeMap<i32, CastSpec>,
    /// Dummy types whose own `uabi` holds castable abilities and otherwise only what an inert
    /// dummy may hold (`MapData::spell_dummy_kits`): type -> those abilities (level 1).
    pub dummy_kits: BTreeMap<i32, Vec<i32>>,
    /// FOUNDATION checkpoint 27: every `war3map.w3a` `AEme` row by ability id
    /// (`MapData::spell_morphs`): the two units it swaps between and its `ahdu`/`adur`/`amcs`.
    pub morphs: BTreeMap<i32, MorphSpec>,
    /// FOUNDATION checkpoint 27: the own `uabi` of every unit type an `AEme` row names, at level 1
    /// (`MapData::spell_morph_forms`). A morph presents the form's own abilities, the way a
    /// `CreateUnit` of that type starts with them.
    pub forms: BTreeMap<i32, BTreeMap<i32, i32>>,
    /// FOUNDATION checkpoint 29: the `alev` of every ability a dispatch may level on a world body
    /// (`A04M` 76, `A04N` 11, `A04O` 11, `A04P` 41, `A04Q` 41, `A04R` 26, `A11S` 46), from `war3map.w3a` via [`LayerTables`]. It is
    /// the `max_level` every host clamps a `SetUnitAbilityLevel` to.
    pub body_ability_levels: BTreeMap<i32, i32>,
    /// Precomputed `body_ability_levels` with `A04Q` clamped to `story::A04Q_LEVELS`, avoiding a
    /// map-wide `BTreeMap` clone on every stage spawn and stage-damaged event.
    pub stage_ability_levels: BTreeMap<i32, i32>,
    /// Precomputed `UNIT_TYPE_*` enum map read from `common.j` globals once at layer construction.
    pub unit_types: BTreeMap<i32, &'static str>,
    /// Precomputed plain lane-creep ability maps (`{ A901: 0 }` and `{ A901: 1 }`), shared via `Arc`
    /// across all unbuffed regular creeps.
    pub plain_lane_abilities: [crate::jass_vm::AbilityMap; 2],
    /// FOUNDATION checkpoint 31: every `war3map.w3a` `Absk` row by ability id
    /// (`MapData::spell_berserks`): the fields a `berserk` cast needs.
    pub berserks: BTreeMap<i32, BerserkSpec>,
    /// FOUNDATION checkpoint 47: every `war3map.w3a` `AHbh` row by ability id
    /// (`MapData::spell_bashes`): the four numbers a swing's proc rolls.
    pub bashes: BTreeMap<i32, BashSpec>,
    /// FOUNDATION checkpoint 50: every `war3map.w3a` `AIcb` row by ability id
    /// (`MapData::spell_orbs`): the swing's bonus damage and the armour penalty it leaves.
    pub orbs: BTreeMap<i32, OrbSpec>,
    /// FOUNDATION checkpoint 47: every `war3map.w3a` `Apxf` row by ability id
    /// (`MapData::spell_phoenix_fires`): the self-fired bolt's numbers.
    pub phoenix_fires: BTreeMap<i32, PhoenixFireSpec>,
    /// FOUNDATION checkpoint 31: the `AOae` rows an admitted dummy aura can be
    /// (`MapData::spell_dummy_auras`): an enemy movement slow, by ability id.
    pub auras: BTreeMap<i32, AuraSpec>,
    /// FOUNDATION checkpoint 52: the `AOae` rows whose only payload is an attack-speed gain on the
    /// **carrier itself** (`MapData::spell_self_auras`, [`Caps::self_attack_aura`]): row -> `Oae2`
    /// per level. A carrier's own swing interval is `ua1c / (1 + Σ Isx1) / (1 + Oae2)`.
    pub self_auras: BTreeMap<i32, Vec<f32>>,
    /// FOUNDATION checkpoint 32: every unit type's collision size in game units
    /// (`MapData::spell_collisions`), the radius `IsUnitInRangeLoc` adds to its distance test.
    pub collisions: BTreeMap<i32, f32>,
    /// FOUNDATION checkpoint 34: every unit type's movement speed (`MapData::spell_speeds`), the
    /// type's own `umvs` or its parent's `UnitBalance.slk` `spd` row
    /// ([`crate::unit::BASE_SPEED_ROWS`]).
    pub speeds: BTreeMap<i32, f32>,
    /// FOUNDATION checkpoint 32: dummy types whose kit carries an order-only active
    /// (`MapData::spell_order_only_kits`): type -> its rows, at level 1.
    pub order_only_kits: BTreeMap<i32, Vec<i32>>,
    /// FOUNDATION checkpoint 32: the order string of every [`ORDER_ONLY_BASES`] row, by ability id
    /// (`MapData::spell_order_only_rows`). An order naming one of these is refused.
    pub order_only_rows: BTreeMap<i32, String>,
    /// FOUNDATION checkpoint 34: dummy types whose kit carries only stat-free `AId1` rows
    /// (`MapData::spell_noop_kits`).
    pub noop_kits: BTreeMap<i32, Vec<i32>>,
    /// FOUNDATION checkpoint 35: every rawcode the map defines as an upgrade (`MapData::spell_upgrades`),
    /// i.e. the tech ids a `GetPlayerTechCount`/`GetPlayerTechResearched` read may answer for.
    pub upgrades: BTreeSet<i32>,
    /// FOUNDATION checkpoint 32: the configuration the layer dispatches with ([`LAYER_CAPS`]).
    pub caps: Caps,
    /// FOUNDATION checkpoint 44: script dummy types whose payload is their own auto-attack
    /// ([`ArmedDummy`], `MapData::spell_armed_dummies`). A `CreateUnit` of one is admitted and an
    /// `attack` order from one becomes [`Effect::ScriptAttack`]; a type outside this table keeps the
    /// checkpoint-43 refusal.
    pub armed: BTreeMap<i32, ArmedDummy>,
    /// FOUNDATION checkpoint 25: every order id the script can compute, decoded back to the string
    /// it was computed from ([`order_names`]). An id outside this table is one the port cannot name,
    /// so an `Issue*OrderById` of it rolls back instead of guessing.
    pub order_names: BTreeMap<i32, String>,
}
