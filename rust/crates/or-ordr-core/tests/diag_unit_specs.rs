use or_ordr_core::episode::MapData;

#[ignore = "manual diagnostic; run with --ignored"]

#[test]
fn dump_unit_specs_for_the_wiki_comparison() {
    let dir = std::path::PathBuf::from(
        "C:/Users/123/OmO Projects/ord-lab/scratch/ab_frozen/waves/ordr-2331-rules/unpack",
    );
    let map = MapData::load(&dir).expect("map");
    let raws = "h001 h002 h003 h004 h005 h006 h007 h008 h009 h00B h00C h00D h00E h00F h00G h00I h00J h00K h00L h00M h00N h00O h00Q h00R h00S h00T h00U h00V h00W h00X h00Y h00Z h010 h012 h013 h014 h015 h017 h018 h019 h01B h01C h01G h01H h01I h01J h01K h01M h01O h01P h01Q h01R h01S h01T h01W h01X h01Y h01Z h020 h021 h022 h023 h024 h025 h026 h028 h029 h02F h02G h02I h02J h02L h0C8 h0CK";
    let mut out = String::from("raw\tname\tbase\tdice\tsides\tlo\thi\tuhpm\tuacq\tsite\n");
    for raw in raws.split(' ') {
        let name = map.text(raw, "unam");
        let base = map.real_or(raw, "ua1b", 0.0);
        let dice = map.real_or(raw, "ua1d", 1.0);
        let sides = map.real_or(raw, "ua1s", 1.0);
        let lo = base + dice;
        let hi = base + dice * sides;
        let hp = map.real_or(raw, "uhpm", 0.0);
        let acq = map.real_or(raw, "uacq", 0.0);
        let site: String = raw.chars().rev().collect::<String>().to_lowercase();
        out.push_str(&format!(
            "{raw}\t{name}\t{base}\t{dice}\t{sides}\t{lo}\t{hi}\t{hp}\t{acq}\t{site}\n"
        ));
    }
    std::fs::write(
        "C:/Users/123/OmO Projects/ord-lab/scratch/unit_specs_ours.tsv",
        out,
    )
    .expect("write");
}
