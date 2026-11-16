use or_ordr_core::episode::MapData;
use or_ordr_core::unit::UnitBuilder;

const WIKI_RANGES: &[(&str, i64, i64)] = &[
    ("h00C", 172, 178),
    ("h00D", 112, 118),
    ("h00F", 207, 213),
    ("h00G", 172, 178),
    ("h00L", 142, 148),
    ("h00E", 132, 138),
    ("h00K", 127, 133),
    ("h00I", 122, 128),
    ("h00J", 122, 128),
    ("h00M", 177, 183),
    ("h00N", 222, 228),
    ("h021", 4302, 4308),
    ("h024", 4202, 4208),
    ("h025", 2502, 2508),
    ("h029", 4002, 4008),
];

#[ignore = "manual diagnostic; run with --ignored"]

#[test]
fn attack_range_follows_the_parent_weapon_row() {
    let dir = std::path::PathBuf::from(
        "C:/Users/123/OmO Projects/ord-lab/scratch/ab_frozen/waves/ordr-2331-rules/unpack",
    );
    let map = MapData::load(&dir).expect("map");
    let mut builder = UnitBuilder::new(&map.entries, &map.base);

    let mut failures = Vec::new();
    for (raw, wiki_low, wiki_high) in WIKI_RANGES {
        let attacker = builder.make(raw).expect(raw);
        let low = attacker.dmg + attacker.dice;
        let high = attacker.dmg + attacker.dice * attacker.sides;
        if low != *wiki_low || high != *wiki_high {
            failures.push(format!(
                "{raw}: simulator {low}-{high}, tmo.gg {wiki_low}-{wiki_high} (dice={}, sides={})",
                attacker.dice, attacker.sides
            ));
        }
    }

    assert!(
        failures.is_empty(),
        "ua1d/ua1s must inherit from the w3u parent row:\n{}",
        failures.join("\n")
    );
}
