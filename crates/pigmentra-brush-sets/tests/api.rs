//! 公開の API だけで試す（もとはソースの中の試験）。

mod src {
    use pigmentra_brush_sets::*;
    use sha2::{Digest, Sha256};
    use std::collections::BTreeMap;
    use std::path::Path;

    fn sums() -> BTreeMap<String, String> {
        KRITA4_SHA256SUMS
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(|l| {
                let (hash, name) = l.split_once(' ').expect("sha256sum の行");
                let name = name.trim().trim_start_matches('*');
                (
                    name.strip_prefix("brushes/").unwrap_or(name).to_string(),
                    hash.to_string(),
                )
            })
            .collect()
    }

    #[test]
    fn every_file_is_listed_and_nothing_extra_is_shipped() {
        let listed: Vec<&str> = KRITA4.iter().map(|t| t.file).collect();
        let sums = sums();
        assert_eq!(
            listed,
            sums.keys().map(String::as_str).collect::<Vec<_>>(),
            "表と SHA256SUMS"
        );
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("data/krita4/brushes");
        let mut on_disk: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        on_disk.sort();
        assert_eq!(on_disk, listed, "フォルダーと表");
    }

    #[test]
    fn every_file_is_the_unmodified_upstream_file() {
        let sums = sums();
        for tip in &KRITA4 {
            let actual: String = Sha256::digest(tip.bytes)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect();
            assert_eq!(actual, sums[tip.file], "{}", tip.file);
        }
    }

    #[test]
    fn the_licence_statement_and_the_source_stay_with_the_files() {
        assert!(KRITA4_META.contains("CC-0"));
        assert!(KRITA4_README.contains("CC0 1.0"));
        assert!(KRITA4_README
            .contains("4180f474052305e9de6eaac1d832c1ddeb0654142bcde2eb2460629cf23796d0"));
    }

    #[test]
    fn the_table_is_in_ordinal_order() {
        let names: Vec<&str> = KRITA4.iter().map(|t| t.file).collect();
        let mut sorted = names.clone();
        sorted.sort();
        assert_eq!(names, sorted);
    }
}
