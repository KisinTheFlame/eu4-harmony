//! Thin core-side re-export shim over [`eu4_harmony_core_speed`], keeping
//! `crate::speed::*` paths unchanged across the core while `core/speed`
//! compiles as an independent workspace crate.

pub(crate) use eu4_harmony_core_speed::{
    ai_strategy, army_checks, country_knowledge, daily_strength, loading, loading_times, modifier_sums, on_world_reset, opinion_cache, pops, regiment_upkeep,
    saving, settlement_growth, support_checks, threat_queries, trade_range,
};

#[cfg(test)]
mod tests {
    use eu4_harmony_core_base::zip;

    #[test]
    fn the_frameworks_reader_reads_what_was_compressed() {
        let gamestate: Vec<u8> = (0..2000).flat_map(|i| format!("province={i}\n{{\n\towner=\"FRA\"\n}}\n").into_bytes()).collect();
        let gamestate = [b"EU4txt\n".to_vec(), gamestate].concat();
        let files = [("meta", b"EU4txt\ndate=1444.11.11\n".to_vec()), ("gamestate", gamestate), ("ai", b"EU4txt\nai={ }\n".to_vec())];
        let entries: Vec<(zip::Entry, &[u8])> = files
            .iter()
            .map(|(n, d)| (zip::Entry { time: 0x6a2b, date: 0x5b64, attributes: 0x20, ..zip::Entry::stored(n.as_bytes(), d) }, d.as_slice()))
            .collect();
        let raw = zip::write(entries.iter().map(|(e, d)| (e, *d)));
        let packed = super::saving::background::compact(&raw).unwrap().unwrap();
        let dir = std::env::temp_dir().join(format!("eu4harmony-background-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("test.eu4");
        std::fs::write(&path, &packed).unwrap();
        let header = crate::session::saves::file::read(&path).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(header.date.is_some());
    }
}
