use or_ordr_core::episode::MapData;

#[ignore = "manual diagnostic; run with --ignored"]

#[test]
fn print_a00c_and_a10v_requirements() {
    let dir = std::path::PathBuf::from(
        "C:/Users/123/OmO Projects/ord-lab/scratch/ab_frozen/waves/ordr-2331-rules/unpack",
    );
    let map = MapData::load(&dir).expect("map");
    for target in ["A00C", "A10V", "A0K6"] {
        if let Some((_, recipe)) = map.recipes.iter().find(|(id, _)| id == target) {
            println!("{target}: results={:?}", recipe.results);
            for req in &recipe.req {
                println!("   req {:?} count={} value={}", req.kind, req.count, req.value);
            }
        } else {
            println!("{target}: not in recipes");
        }
    }
    let h023_users: Vec<&String> = map
        .recipes
        .iter()
        .filter(|(_, r)| r.req.iter().any(|q| q.value == "h023"))
        .map(|(id, _)| id)
        .collect();
    println!("recipes needing h023: {h023_users:?}");
    let h083_users: Vec<&String> = map
        .recipes
        .iter()
        .filter(|(_, r)| r.req.iter().any(|q| q.value == "h083"))
        .map(|(id, _)| id)
        .collect();
    println!("recipes needing h083: {h083_users:?}");
}
