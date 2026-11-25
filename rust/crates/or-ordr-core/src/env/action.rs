//! The action vocabulary: the oracle's token strings, the three autonomous order tokens,
//! [`Action`]'s parser and canonical token, and the error a bad token returns.

use super::*;

/// The action families the map exposes (`env.py:1149-1371`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ActionKind {
    Wait,
    Noop,
    Advance,
    /// One step of the army's damage against the live story body (`story_track != off`). The
    /// stage body is the map's own HP pool (`EpisodeState::damage_story_at`, `episode.rs:3784`),
    /// so this family pays the stage reward and spawns the next stage through that handler.
    StoryAttack,
    BuySupply,
    BuyH0Ax,
    BuyH0Aw,
    BuyWood,
    BuyRare,
    Fortune,
    BuyH0Az,
    BuyH06F,
    BuyH0Al,
    Gamble,
    Fuse,
    Research,
    SelectWisp,
    SellShip,
    Recycle,
    Sell,
    Search,
    Dig,
    OpenWisp,
    /// `A0VO` ascend: spend four trait points (the `FOOD_USED` counter, `episode.rs:2974`) to place a
    /// top-tier body at the player start (`EZt` :10340-:10360, registered by `Kdt(12,$4130564f,D2)`
    /// at :81964).
    Ascend,
    OpenEvolution,
    OpenE017,
    OpenE019,
    OpenE016,
    OpenE015,
    OpenE01A,
    Trait,
    Navigate,
    Move,
    Stop,
    /// Player-issued order surface: `attack:<x>:<y>`, `patrol:<x>:<y>`, `smart:<x>:<y>`.
    /// Only the movement component is modelled (see `episode::issue_army_order`).
    AttackOrder,
    PatrolOrder,
    SmartOrder,
    Reroll,
    Wildcard,
    WildcardBoard,
    Exchange,
    Warehouse,
    BerryShop,
    /// `oit` `:63174-:63244`: decompose one special/rare own unit into its recipe ingredients.
    Alchemy,
    /// `Uyo` `:30898-:30931`: spend one unique-dig stack and draw from the 10-item unique pool.
    UniqueDig,
    /// `o9F` (`:62547-:62595`): open the live `h075` chest the bounty roll creates (its only
    /// carrier of `A0KQ`).
    OpenChest,
    /// `uyo` (`:23214-:23246`): open one 꾸러미상자 by consuming its `A149` cast, which takes one
    /// entry out of the unique pool (`:23223`), bumps `hv` (`:23239`) and pays 4 lumber
    /// (`:23276`). The box body is `entity::H0BR_RAW`, the only `A149` carrier in `war3map.w3u`.
    OpenBundle,
    /// `xao` (`:77108-:77160`): the 포네그리프 decode channel, entered through region `ei`
    /// (`:81332`) and admitted only once `jj` is set.
    ParseGlyph,
    /// `Kdt(12,...)` `:83279-:83289`: the 도움소's player casts. `kc_cast:<ability>:<x>:<y>` for the
    /// point casts, `kc_cast:<ability>` for the self cast.
    KcCast,
    /// `mission:<ticket>`: buy one of the 미션 shop `h07A`'s seven 단발 tickets (`H0AO`..`H0AU`,
    /// `crate::mission`). The ticket body is free (`ugol=0`), one in stock (`usma=1`), and the
    /// purchase spawns the ticket's boss into the buyer's line rect for 60 s (`YZo` :8561-:8614).
    Mission,
    Quest,
    QuestSwap,
    Hidden,
    IsekaiGamble,
    /// `RCF` `:25858-:25895`: the 이세계 리롤 (`A0YZ`) on one owned carrier. `isekai_reroll:<uid>`
    /// spends one 행운의 토큰 (`h06G`) unless 리스크헷지 (`pv==2`), consumes the carrier and redraws
    /// the 이세계 pool until the result differs from the carrier's own raw.
    IsekaiReroll,
    TraitEngineering,
    /// FOUNDATION checkpoint 57: `cast:<uid>` / `cast:<uid>:<ability>` - the player orders one army
    /// body to cast an order-only active it carries (`MapData::army_actives`). The engine runs an
    /// ability from an order (`engine-external:order-only-ability`) and the map's own script never
    /// orders a player's body, so this token is the action the agent - the player - presses.
    Cast,
    /// `dvF :49677-:49751`: `A0K9` Lucky Token combine (3x `h06G` -> 80% `e016` / 20% `e019`).
    CombineToken,
    /// `lcF :58903-:58929`: lumber-gamble pad (1 `e0IX` -> `EJ += 1`, 67% +1 lumber / 33% `75*round` gold).
    LumberGamble,
    /// `Mpo :20893-:20925`: `A0KP` convert 4 normal dig stacks into 1 unique dig stack.
    ConvertDig,
    /// `Nbo :21630-:21642`: `A0KA` open bundle box for random gold (`15000..=30000`) + lumber (`14..=20`).
    BundleGold,
    /// `Wvo`/`cvo`/`Qvo`/`Jvo`/`Bpo`: activate held one-shot dig item (`AI11`/`AI12`/`AI16`/`AI17`/`AI21`).
    UseItem,
}

/// One decoded agent action. The token is the oracle string, the kind is the dispatch family.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Action {
    pub token: String,
    pub kind: ActionKind,
}

/// `env.MOVE_TARGETS` (`env.py:345`).
pub const MOVE_TARGETS: [&str; 4] = ["entry", "exit", "oc", "start"];

/// Parse `<family>:<x>:<y>` into a finite world point.
pub(crate) fn parse_order_point(token: &str) -> Option<(f64, f64)> {
    let mut parts = token.split(':');
    parts.next()?;
    let x: f64 = parts.next()?.parse().ok()?;
    let y: f64 = parts.next()?.parse().ok()?;
    if parts.next().is_some() || !x.is_finite() || !y.is_finite() {
        return None;
    }
    Some((x, y))
}

/// World points the autonomous mask offers to `attack`/`patrol`/`smart`: `Dc`'s centre
/// (`:81241` `set Dc=Rect(-5024.,5600.,-4896.,5664.)`), the lane hold `lc`
/// (`:81242`), the player-0 story entry `Sc` (`:81290`) and the start location
/// (`:84095` `call DefineStartLocation(0,-3776.,4480.)`). All four centres sit in the lane
/// walk-ok component (`pathing`); the exit/`Oc` side is excluded because no walk-ok BFS reaches it.
pub const ARMY_ORDER_POINTS: [(f64, f64); 4] = [
    (-4960.0, 5632.0),
    (-4992.0, 3456.0),
    (-3232.0, 4992.0),
    (-3776.0, 4480.0),
];

impl Action {
    /// Decode one token from the oracle's action vocabulary.
    pub fn from_token(token: &str) -> Result<Self, ActionError> {
        let kind = if token == "wait" {
            ActionKind::Wait
        } else if token == "noop" {
            ActionKind::Noop
        } else if token == "advance" {
            ActionKind::Advance
        } else if token == "story_attack" {
            ActionKind::StoryAttack
        } else if token == "buy_supply" {
            ActionKind::BuySupply
        } else if token == "buy_h0ax" {
            ActionKind::BuyH0Ax
        } else if token == "buy_h0aw" {
            ActionKind::BuyH0Aw
        } else if token == "buy_wood" {
            ActionKind::BuyWood
        } else if token == "buy_rare" {
            ActionKind::BuyRare
        } else if token == "fortune" {
            ActionKind::Fortune
        } else if token == "buy_h0az" {
            ActionKind::BuyH0Az
        } else if token == "buy_h06f" {
            ActionKind::BuyH06F
        } else if token == "buy_h0al" {
            ActionKind::BuyH0Al
        } else if matches!(
            token,
            "gamble" | "gamble_h06B" | "gamble_h06C" | "gamble_h06D" | "gamble_h069"
        ) {
            ActionKind::Gamble
        } else if token == "isekai_gamble" {
            ActionKind::IsekaiGamble
        } else if token == "fuse" || token.starts_with("fuse:") {
            ActionKind::Fuse
        } else if token.starts_with("research:") {
            ActionKind::Research
        } else if token == "select_wisp" || token.starts_with("select_wisp:") {
            ActionKind::SelectWisp
        } else if token == "sell_ship" {
            ActionKind::SellShip
        } else if token == "recycle" || token.starts_with("recycle:") {
            ActionKind::Recycle
        } else if token.starts_with("sell:") {
            ActionKind::Sell
        } else if token == "search" {
            ActionKind::Search
        } else if token == "dig" {
            ActionKind::Dig
        } else if token == "open_wisp" {
            ActionKind::OpenWisp
        } else if token == "ascend" {
            ActionKind::Ascend
        } else if token == "open_evolution" {
            ActionKind::OpenEvolution
        } else if token == "open_e017" {
            ActionKind::OpenE017
        } else if token == "open_e019" {
            ActionKind::OpenE019
        } else if token == "open_e016" {
            ActionKind::OpenE016
        } else if token == "open_e015" {
            ActionKind::OpenE015
        } else if token.starts_with("open_e01A:") {
            ActionKind::OpenE01A
        } else if token == "trait_engineering" {
            ActionKind::TraitEngineering
        } else if token.starts_with("cast:") {
            ActionKind::Cast
        } else if token.starts_with("trait:") {
            ActionKind::Trait
        } else if token.starts_with("navi:") {
            ActionKind::Navigate
        } else if token.starts_with("attack:") {
            ActionKind::AttackOrder
        } else if token.starts_with("patrol:") {
            ActionKind::PatrolOrder
        } else if token.starts_with("smart:") {
            ActionKind::SmartOrder
        } else if token.starts_with("move:") {
            ActionKind::Move
        } else if token == "move_to" || token.starts_with("move_to:") {
            return Err(ActionError::Unknown(token.to_owned()));
        } else if token.starts_with("stop:") {
            ActionKind::Stop
        } else if token.starts_with("isekai_reroll:") {
            ActionKind::IsekaiReroll
        } else if token.starts_with("reroll:") {
            ActionKind::Reroll
        } else if token.starts_with("wildcard:") {
            ActionKind::Wildcard
        } else if token.starts_with("wildcard_board:") {
            ActionKind::WildcardBoard
        } else if token.starts_with("exchange:") {
            ActionKind::Exchange
        } else if token.starts_with("warehouse:") {
            ActionKind::Warehouse
        } else if token.starts_with("berry_shop:") {
            ActionKind::BerryShop
        } else if token.starts_with("alchemy:") {
            ActionKind::Alchemy
        } else if token == "unique_dig" {
            ActionKind::UniqueDig
        } else if token == "open_chest" {
            ActionKind::OpenChest
    } else if token.starts_with("open_bundle:") {
        ActionKind::OpenBundle
        } else if token == "parse_glyph" {
            ActionKind::ParseGlyph
        } else if token.starts_with("kc_cast:") {
            ActionKind::KcCast
        } else if let Some(ticket) = token.strip_prefix("mission:") {
            // Only the seven `war3map.w3u` `useu` rawcodes name a store row; any other fourcc is
            // not an action.
            if crate::mission::mission_for(ticket).is_none() {
                return Err(ActionError::Unknown(token.to_owned()));
            }
            ActionKind::Mission
        } else if token.starts_with("quest:") {
            ActionKind::Quest
        } else if token.starts_with("quest_swap:") {
            ActionKind::QuestSwap
        } else if token.starts_with("hidden:") {
            ActionKind::Hidden
        } else if token == "combine_token" {
            ActionKind::CombineToken
        } else if token == "lumber_gamble" {
            ActionKind::LumberGamble
        } else if token == "convert_dig" {
            ActionKind::ConvertDig
        } else if token == "bundle_gold" {
            ActionKind::BundleGold
        } else if token.starts_with("use_item:") {
            ActionKind::UseItem
        } else {
            return Err(ActionError::Unknown(token.to_owned()));
        };

        match kind {
            ActionKind::Cast => {
                let parts: Vec<&str> = token.split(':').collect();
                let uid = parts
                    .get(1)
                    .and_then(|uid| uid.parse::<UnitId>().ok())
                    .filter(|uid| *uid != 0);
                if uid.is_none() || parts.len() > 3 {
                    return Err(ActionError::MissingArgument { action: "cast" });
                }
            }
            ActionKind::Move => {
                let parts: Vec<&str> = token.split(':').collect();
                if parts.len() != 3 {
                    return Err(ActionError::MissingArgument { action: "move" });
                }
                let uid: UnitId = parts[1]
                    .parse()
                    .map_err(|_| ActionError::MissingArgument { action: "move" })?;
                if uid == 0 || !MOVE_TARGETS.contains(&parts[2]) {
                    return Err(ActionError::MissingArgument { action: "move" });
                }
            }
            ActionKind::AttackOrder | ActionKind::PatrolOrder | ActionKind::SmartOrder => {
                if parse_order_point(token).is_none() {
                    return Err(ActionError::MissingArgument {
                        action: match kind {
                            ActionKind::AttackOrder => "attack",
                            ActionKind::PatrolOrder => "patrol",
                            _ => "smart",
                        },
                    });
                }
            }
            ActionKind::Stop
            | ActionKind::Reroll
            | ActionKind::Wildcard
            | ActionKind::Sell
            | ActionKind::Trait
            | ActionKind::Research
            | ActionKind::SelectWisp
            | ActionKind::UseItem => {
                if token.ends_with(':') {
                    return Err(ActionError::MissingArgument {
                        action: match kind {
                            ActionKind::Stop => "stop",
                            ActionKind::Reroll => "reroll",
                            ActionKind::Wildcard => "wildcard",
                            ActionKind::Sell => "sell",
                            ActionKind::Trait => "trait",
                            ActionKind::Research => "research",
                            ActionKind::UseItem => "use_item",
                            _ => "select_wisp",
                        },
                    });
                }
            }
            _ => {}
        }
        Ok(Self {
            token: token.to_owned(),
            kind,
        })
    }

    /// The uid in `move:<uid>:<target>`, `stop:<uid>`, `reroll:<uid>`, `wildcard:<uid>`.
    pub fn uid_argument(&self) -> Option<UnitId> {
        let mut parts = self.token.split(':');
        let family = parts.next()?;
        match family {
            "move" | "stop" | "reroll" | "isekai_reroll" | "wildcard" | "trait" | "cast" => {
                parts.next()?.parse().ok()
            }
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ActionError {
    #[error("unrecognised action {0:?}")]
    Unknown(String),
    #[error("action {action:?} is missing its argument")]
    MissingArgument { action: &'static str },
}
