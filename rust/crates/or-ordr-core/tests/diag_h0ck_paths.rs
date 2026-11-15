use or_ordr_core::episode::MapData;

#[ignore = "manual diagnostic; run with --ignored"]

#[test]
fn find_every_recipe_that_yields_h0ck() {
    let dir = std::path::PathBuf::from(
        "C:/Users/123/OmO Projects/ord-lab/scratch/ab_frozen/waves/ordr-2331-rules/unpack",
    );
    let map = MapData::load(&dir).expect("map");
    let mut total = 0;
    for (ability, recipe) in map.recipes.iter().chain(map.gated_recipes.iter()) {
        total += 1;
        if recipe.results.iter().any(|(raw, _)| raw == "h0CK") || ability == "A0K6" {
            println!("{ability}: results={:?} req={:?}", recipe.results, recipe.req);
        }
    }
    println!("total recipes: {total}");
    let mut users = 0;
    for (ability, recipe) in map.recipes.iter().chain(map.gated_recipes.iter()) {
        if recipe.req.iter().any(|r| format!("{r:?}").contains("h0CK")) {
            users += 1;
            println!("USES h0CK -> {ability}: results={:?}", recipe.results);
        }
    }
    println!("recipes using h0CK: {users}");
}
