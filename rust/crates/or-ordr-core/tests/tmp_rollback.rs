use or_ordr_core::spell::SpellLayer;

#[test]
fn dump_init_natives() {
    let Some(_) = std::env::var_os("ORDR_PROBE") else {
        return;
    };
    let layer = SpellLayer::enabled(0);
    let mut rows: Vec<_> = layer.init_natives.iter().collect();
    rows.sort_by(|a, b| b.1.cmp(a.1));
    println!("=== init_natives: {} distinct ===", rows.len());
    for (name, count) in rows {
        println!("{count:>6}  {name}");
    }
    println!("=== handlers: {} ===", layer.handlers.len());
    println!("attack_triggers: {:?}", layer.attack_triggers);
}
