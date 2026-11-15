use or_ordr_core::episode::MapData;
use std::path::Path;

#[ignore = "manual diagnostic; run with --ignored"]

#[test]
fn diag_recipe_a1rc() {
    let unpack = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../scratch/ab_frozen/waves/ordr-2331-rules/unpack"
    );
    let map = MapData::load(Path::new(unpack)).expect("unpack");
    let parsed = or_ordr_core::fusion::parse_recipes(&map.script).expect("recipes");
    println!("parsed recipes: {}", parsed.len());
    for key in ["A12C", "TEST", "A0CI", "A0MA"] {
        match parsed.get(key) {
            Some(recipe) => println!(
                "{key}: results={:?} req={:?}",
                recipe.results,
                recipe
                    .req
                    .iter()
                    .map(|r| (r.kind.clone(), r.value.clone(), r.count))
                    .collect::<Vec<_>>()
            ),
            None => println!("{key}: NOT PARSED"),
        }
    }
    let with_h0bc: Vec<&String> = parsed
        .iter()
        .filter(|(_, r)| r.results.iter().any(|(raw, _)| raw == "h0BC"))
        .map(|(k, _)| k)
        .collect();
    println!("recipes producing h0BC: {with_h0bc:?}");
}