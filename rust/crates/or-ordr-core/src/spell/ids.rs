//! Rawcode, type-id, and order-id conversion, including the engine order ids the map's
//! `String2OrderIdBJ` path needs.

use super::*;

pub fn rawcode(id: i32) -> String {
    String::from_utf8_lossy(&id.to_be_bytes()).into_owned()
}

pub fn type_id(raw: &str) -> i32 {
    raw.bytes().fold(0u32, |acc, b| (acc << 8) | u32::from(b)) as i32
}

/// `UnitId(s)` / `FourCC(s)` (common.j): the first four bytes big-endian, 0 when shorter.
///
/// common.j documents `UnitId2String(FourCC("hfoo")) --> "footman"`, and `UnitId` is the same
/// encoding: one unit-type id is exactly the type's four rawcode bytes.
pub fn unit_id(raw: &str) -> i32 {
    let b = raw.as_bytes();
    if b.len() < 4 {
        return 0;
    }
    i32::from_be_bytes([b[0], b[1], b[2], b[3]])
}

/// The engine's own order ids for the orders this map issues or compares, verbatim from
/// `docs/engine-external-evidence.md` `engine-external:jassdoc-order-ids` (jassdoc `common.j`,
/// fetched 2026-11-10): `stop` 851972, `holdposition` 851993, `move` 851986, `smart` 851971,
/// `patrol` 851990, `attack` 851983. The same note records `OrderId("humanbuild") == 851995`,
/// which is what shows these are engine-table values rather than the string's bytes.
pub(crate) const ENGINE_ORDER_IDS: [(&str, i32); 6] = [
    ("stop", 851_972),
    ("holdposition", 851_993),
    ("move", 851_986),
    ("smart", 851_971),
    ("patrol", 851_990),
    ("attack", 851_983),
];

/// `OrderId(s)`: the engine's id where `engine-external:jassdoc-order-ids` registers it, and a
/// 32-bit id that keeps two different strings apart everywhere else.
///
/// What the script does with the value is only ever equality against another `OrderId(...)` or
/// against `GetIssuedOrderId()` (`:5233`, `:11857` ... 217 call sites) and passing it to
/// `IssueTargetOrderById` (`:11883`); no site compares it with a literal
/// (`grep -c '8519[0-9][0-9]' war3map-recovered.j` is 0). The six generic orders above are the only
/// ids the registered source gives, so the ~30 ability order strings this map also names
/// (`bloodlust`, `slow`, `firebolt`, ...) fall through to FNV-1a over the whole string.
///
/// The first four bytes are not a usable fallback: `attack` and `attackonce` share `atta`, so a
/// FourCC reads the same id for two orders the script issues and compares separately, and any order
/// name shorter than four bytes would read 0, which every `GetIssuedOrderId()` comparison would then
/// match. (Checkpoint 22 correction: this doc used to say `slow` was three bytes and read 0. `slow`
/// is four characters and reads `0x736C6F77`; the collision above is the reason that survives, and it
/// was measured over the map's 34 order strings.) The hash is deterministic, dependency-free, never 0
/// and distinct for every order string in this map (test
/// `order_ids_never_merge_two_different_orders`).
///
/// This is an approximation of the engine's *values* for the ability orders only, and it cannot be
/// avoided without an ability order-id table. Nothing outside an equality comparison can observe
/// the difference.
pub fn order_id(raw: &str) -> i32 {
    if let Some((_, id)) = ENGINE_ORDER_IDS.iter().find(|(name, _)| *name == raw) {
        return *id;
    }
    let mut hash: u32 = 0x811c_9dc5;
    for byte in raw.as_bytes() {
        hash ^= u32::from(*byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    hash as i32
}

/// `Blizzard.j` `String2OrderIdBJ` (the vendored `Blizzard.j:7636-7653`): the order id, else the
/// unit id, else 0. The script's order strings are all generic orders, so the unit-id step is the
/// engine's documented fallback rather than a live path here.
pub fn string2_order_id(raw: &str) -> i32 {
    let id = order_id(raw);
    if id != 0 {
        return id;
    }
    unit_id(raw)
}

/// The order string an engine order id names, for the ids [`ENGINE_ORDER_IDS`] registers.
///
/// FOUNDATION checkpoint 25: the `Issue*OrderById` natives take the id form, and the port is the
/// thing that produced the id, so this is the inverse of [`order_id`] over the six generic orders
/// the registered source lists. Every other id - the ~30 ability orders the map names, and the
/// unit-id form (`IssueImmediateOrderById(barracks, FourCC("hfoo"))`, common.j :19053's own
/// example) - has no order string here; [`SpellLayer::order_names`] covers the ability orders the
/// map itself writes, and anything else rolls back instead of being guessed.
pub fn order_name(id: i32) -> Option<&'static str> {
    ENGINE_ORDER_IDS.iter().find(|(_, value)| *value == id).map(|(name, _)| *name)
}

/// [`order_id`] over every string literal the script carries, so an id the map itself computed can
/// be decoded (FOUNDATION checkpoint 25). The six engine orders are inserted first, so a hash
/// collision with a script string can never shadow them; otherwise the first literal wins.
pub fn order_names(script: &str) -> BTreeMap<i32, String> {
    let mut out = BTreeMap::new();
    for (name, id) in ENGINE_ORDER_IDS {
        out.insert(id, name.to_owned());
    }
    for text in crate::jass_vm::string_literals(script) {
        out.entry(order_id(&text)).or_insert(text);
    }
    out
}
