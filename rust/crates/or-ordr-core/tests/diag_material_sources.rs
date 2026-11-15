use or_ordr_core::episode::MapData;

#[ignore = "manual diagnostic; run with --ignored"]

#[test]
fn who_produces_the_a00c_materials() {
    let dir = std::path::PathBuf::from(
        "C:/Users/123/OmO Projects/ord-lab/scratch/ab_frozen/waves/ordr-2331-rules/unpack",
    );
    let map = MapData::load(&dir).expect("map");
    for material in ["h00R", "h019", "h00S", "h023"] {
        let producers: Vec<String> = map
            .recipes
            .iter()
            .filter(|(_, recipe)| recipe.results.iter().any(|(raw, _)| raw == material))
            .map(|(id, recipe)| {
                let needs: Vec<String> = recipe
                    .req
                    .iter()
                    .map(|q| format!("{}:{}x{}", q.kind, q.value, q.count))
                    .collect();
                format!("{id} <- {}", needs.join(" + "))
            })
            .collect();
        println!("{material} producers ({}): {producers:?}", producers.len());
    }
}
