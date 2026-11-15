//! Diagnostic: does the simulator's parsed `A00C` match the map's eight requirements?
//!
//! The map block for `A00C` (`Hj=$41303043`) carries eight `SaveInteger(qj,...)` rows before the
//! next recipe head: `h00R`, `h019`, `h00S` as UNIT and `h02R`, `h02X`, `h039`, `h03L`, `h0CK` as
//! UPUN. `fusion.rs` also asserts `A00C` has exactly one requirement worth 5,000 gold, so either
//! that assertion reads a hand-built block rather than the shipped map, or the parser drops seven
//! rows here. This prints the parsed requirement list so the difference is a measurement.

use or_ordr_core::fusion::parse_recipes;
use std::path::Path;

#[test]
#[ignore = "manual diagnostic; run with --ignored"]
fn diag_a00c_requirements() {
    let path = Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../scratch/ab_frozen/waves/ordr-2331-rules/unpack/war3map-recovered.j"
    ));
    let text = std::fs::read_to_string(path).expect("script");
    let recipes = parse_recipes(&text).expect("parse");
    for key in ["A00C", "A0K6"] {
        match recipes.get(key) {
            Some(recipe) => {
                println!("\n{key}: results {:?}", recipe.results);
                for req in &recipe.req {
                    println!("   kind={} value={} count={}", req.kind, req.value, req.count);
                }
            }
            None => println!("\n{key}: absent from the parsed table"),
        }
    }
    println!("\ntotal recipes parsed: {}", recipes.len());
}
