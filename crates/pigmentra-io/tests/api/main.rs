//! 公開の API だけで試す（もとはソースの中の試験）。

/// C2F の組み立て（`tests/brushes` と共通）。
#[allow(dead_code)]
#[path = "../brush_files/c2f.rs"]
mod c2f_fixture;

mod archive {
    use pigmentra_io::archive::*;
    #[allow(unused_imports)]
    use {
        pigmentra_io::{check, check_budget, hash, is_hash, valid_id, Error, Result},
        std::{
            collections::BTreeMap,
            io::{Read, Write},
            sync::Arc,
        },
    };
    #[test]
    fn zip64_and_missing_data_descriptor_are_refused() {
        for descriptor in [false, true] {
            let mut b = sample().to_bytes().unwrap();
            let central = u32at(&b, b.len() - 6).unwrap() as usize;
            if descriptor {
                b[6..8].copy_from_slice(&8u16.to_le_bytes());
                b[central + 8..central + 10].copy_from_slice(&8u16.to_le_bytes());
            } else {
                b[4..6].copy_from_slice(&45u16.to_le_bytes());
                b[central + 6..central + 8].copy_from_slice(&45u16.to_le_bytes());
            }
            assert!(Archive::read(&b).is_err());
        }
        assert!(check_extra(&[1, 0, 0, 0]).is_err());
        assert!(check_extra(&[2, 0, 3, 0]).is_err());
    }
    fn sample() -> Archive {
        Archive::from_entries(BTreeMap::from([
            ("document.utpaint".into(), vec![42; 256]),
            ("unknown.bin".into(), vec![0, 1, 2, 3]),
        ]))
        .unwrap()
    }
    #[test]
    fn zip_and_manifest_roundtrip() {
        let a = sample();
        let b = Archive::read(&a.to_bytes().unwrap()).unwrap();
        assert_eq!(a.files, b.files);
        assert_eq!(a.manifest, b.manifest);
    }
    #[test]
    fn unknown_manifest_version_is_refused() {
        let mut a = sample();
        a.manifest = Arc::from(
            String::from_utf8(a.manifest.to_vec())
                .unwrap()
                .replace("PGT-3", "PGT-4")
                .into_bytes(),
        );
        assert!(Archive::read(&a.to_bytes().unwrap())
            .unwrap_err()
            .to_string()
            .contains("未対応"));
    }
    #[test]
    fn unknown_or_missing_manifest_entries_are_refused() {
        let mut a = sample();
        a.files.insert("extra.bin".into(), Arc::from([1u8]));
        assert!(Archive::read(&a.to_bytes().unwrap()).is_err());
        let mut a = sample();
        a.files.remove("unknown.bin");
        assert!(Archive::read(&a.to_bytes().unwrap()).is_err());
    }
    #[test]
    fn manifest_hash_length_duplicate_and_budget_are_checked() {
        let a = sample();
        let text = std::str::from_utf8(&a.manifest).unwrap();
        let line = text.lines().nth(1).unwrap();
        for bad in [
            text.replace(&hash(&a.files["document.utpaint"]), &"0".repeat(64)),
            text.replace(" 256 ", " 255 "),
            text.replace(" 256 ", " 536870913 "),
            format!("{text}{line}\n"),
            text.replace(" 256 ", " -1 "),
        ] {
            let mut a = a.clone();
            a.manifest = Arc::from(bad.into_bytes());
            assert!(Archive::read(&a.to_bytes().unwrap()).is_err());
        }
    }
    #[test]
    fn crc_is_checked_independently_of_manifest() {
        let mut b = sample().to_bytes().unwrap();
        let end = b.len() - 22;
        let central = u32at(&b, end + 16).unwrap() as usize;
        b[14..18].copy_from_slice(&0u32.to_le_bytes());
        b[central + 16..central + 20].copy_from_slice(&0u32.to_le_bytes());
        assert!(Archive::read(&b).unwrap_err().to_string().contains("CRC"));
    }
    #[test]
    fn dangerous_names_and_limits_are_refused() {
        for n in [
            "../bad",
            ".hidden",
            "a..b",
            "/absolute",
            "sets/BAD/document.utpaint",
            "resources/nested/x.png",
            "composite/../x.png",
            "a\\b",
            "mimetype",
            "manifest.sha256",
        ] {
            let mut f = BTreeMap::from([("document.utpaint".into(), vec![1])]);
            f.insert(n.into(), vec![1]);
            assert!(Archive::from_entries(f).is_err(), "{n}");
        }
        let mut a = sample();
        for i in 0..1000 {
            a.files.insert(format!("x{i}"), Arc::from([0]));
        }
        assert!(Archive::build(a.files, 3, "application/x-pigmentra", "PIGMENTRA-PGT-").is_err());
    }
    #[test]
    fn local_header_and_truncated_zip_are_refused() {
        let b = sample().to_bytes().unwrap();
        for n in 0..b.len() {
            assert!(Archive::read(&b[..n]).is_err(), "{n}");
        }
        for (offset, val) in [(8, 8), (26, 9), (28, 1)] {
            let mut bad = b.clone();
            bad[offset] = val;
            assert!(Archive::read(&bad).is_err());
        }
    }
    #[test]
    fn oversized_declared_entry_is_refused_before_inflation() {
        let mut b = sample().to_bytes().unwrap();
        let end = b.len() - 22;
        let mut at = u32at(&b, end + 16).unwrap() as usize;
        at += 46 + u16at(&b, at + 28).unwrap() as usize;
        at += 46 + u16at(&b, at + 28).unwrap() as usize;
        let local = u32at(&b, at + 42).unwrap() as usize;
        let size = (MAX_ENTRY_BYTES as u32 + 1).to_le_bytes();
        b[at + 24..at + 28].copy_from_slice(&size);
        b[local + 22..local + 26].copy_from_slice(&size);
        let error = Archive::read(&b).unwrap_err();
        assert!(matches!(error, Error::Budget(_)), "{error:?}");
        assert!(error.to_string().contains("予算"));
    }

    // ───────────── 壊れた・偽った ZIP を作るツールと、書いた ZIP を読むツール ─────────────

    /// 試験の間、このスレッドが 1 回で求めた確保の最大の大きさを測る。宣言の大きさだけで先に確保しないことの確認に使う。
    mod alloc_probe {
        use std::alloc::{GlobalAlloc, Layout, System};
        use std::cell::Cell;
        thread_local! { static LARGEST: Cell<usize> = const { Cell::new(0) }; }
        pub struct Probe;
        fn note(n: usize) {
            let _ = LARGEST.try_with(|c| {
                if n > c.get() {
                    c.set(n)
                }
            });
        }
        // SAFETY: 確保そのものは System にそのまま渡し、大きさを覚えるだけ。
        unsafe impl GlobalAlloc for Probe {
            unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
                note(layout.size());
                unsafe { System.alloc(layout) }
            }
            unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
                note(layout.size());
                unsafe { System.alloc_zeroed(layout) }
            }
            unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
                note(new_size);
                unsafe { System.realloc(ptr, layout, new_size) }
            }
            unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
                unsafe { System.dealloc(ptr, layout) }
            }
        }
        #[global_allocator]
        static ALLOCATOR: Probe = Probe;
        /// `f` を実行し、その間に 1 回で求められた確保の最大のバイト数を返す。
        pub fn largest_request<T>(f: impl FnOnce() -> T) -> (T, usize) {
            LARGEST.with(|c| c.set(0));
            let value = f();
            (value, LARGEST.with(|c| c.replace(0)))
        }
    }
    use alloc_probe::largest_request;
    /// ZIP が小さいときに、読みが求めてよい 1 回の確保の上限（宣言の大きさに釣られていない目安）。
    const SMALL_REQUEST: usize = 1 << 20;
    /// 探りが生きている（`#[global_allocator]` が効き、大きな確保を捉える）ことの陽性対照。これが無いと、探りが壊れても
    /// 「確保が小さい」の断言がすべて素通りで通る。新しい確保（0 初期化も）・伸ばす確保・確保の無い処理の 3 通りを見る。
    #[test]
    fn the_allocation_probe_sees_large_requests() {
        use std::hint::black_box;
        const BIG: usize = 4 << 20;
        let (v, largest) = largest_request(|| black_box(vec![1u8; BIG]));
        assert_eq!(v.len(), BIG);
        assert!(largest >= BIG, "新しい確保: {largest}");
        let (v, largest) = largest_request(|| black_box(vec![0u8; BIG]));
        assert_eq!(v.len(), BIG);
        assert!(largest >= BIG, "0 初期化の確保: {largest}");
        let (v, largest) = largest_request(|| {
            let mut v = Vec::<u8>::with_capacity(16);
            v.resize(black_box(BIG), 1);
            v
        });
        assert_eq!(v.len(), BIG);
        assert!(largest >= BIG, "伸ばす確保: {largest}");
        // 小さな処理は小さいまま（測りは前の回の値を引きずらない）
        let (_, largest) = largest_request(|| black_box(vec![1u8; 1024]));
        assert!((1024..SMALL_REQUEST).contains(&largest), "{largest}");
    }

    /// 固定の種の乱数（splitmix64）。
    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let mut z = self.0;
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            z ^ (z >> 31)
        }
        fn below(&mut self, n: usize) -> usize {
            (self.next() % n as u64) as usize
        }
    }
    fn noise(len: usize, seed: u64) -> Vec<u8> {
        let mut rng = Rng(seed);
        (0..len).map(|_| rng.next() as u8).collect()
    }
    /// PNG の署名の後ろが 0 だけ（圧縮すればよく縮むが、名前が .png なので無圧縮で入るはず）。
    fn fake_png(len: usize) -> Vec<u8> {
        let mut b = vec![0u8; len];
        b[..8].copy_from_slice(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]);
        b
    }
    const NATIVE: &str = "document.utpaint";
    const MIME: &str = "application/x-pigmentra";
    fn full_sample() -> BTreeMap<String, Vec<u8>> {
        BTreeMap::from([
            (NATIVE.into(), noise(3000, 1)),
            ("composite/Color.png".into(), fake_png(2000)),
            (
                "notes.txt".into(),
                "compressible text ".repeat(200).into_bytes(),
            ),
        ])
    }
    fn small_sample() -> BTreeMap<String, Vec<u8>> {
        BTreeMap::from([
            (NATIVE.into(), noise(120, 2)),
            ("composite/Color.png".into(), fake_png(40)),
            ("notes.txt".into(), "abc ".repeat(60).into_bytes()),
        ])
    }
    fn archive_of(files: &BTreeMap<String, Vec<u8>>) -> Archive {
        Archive::from_entries(files.clone()).unwrap()
    }
    fn line(name: &str, data: &[u8]) -> String {
        format!("{} {} {}", hash(data), data.len(), name)
    }
    fn manifest_bytes(header: &str, lines: &[String]) -> Vec<u8> {
        let mut text = format!("{header}\n");
        for l in lines {
            text.push_str(l);
            text.push('\n');
        }
        text.into_bytes()
    }
    fn file_lines(files: &BTreeMap<String, Vec<u8>>) -> Vec<String> {
        files.iter().map(|(n, d)| line(n, d)).collect()
    }
    const DOS_DATE: u16 = (1 << 5) | 1;

    #[derive(Clone)]
    struct Entry {
        name: String,
        data: Vec<u8>,
        payload: Vec<u8>,
        extra: Vec<u8>,
        method: u16,
        flags: u16,
        crc: u32,
        csize: u32,
        usize_: u32,
        /// `Some(署名つきか)` ならデータ記述子（ビット 3）で書く。
        descriptor: Option<bool>,
    }
    impl Entry {
        fn stored(name: &str, data: &[u8]) -> Self {
            Self {
                name: name.into(),
                data: data.to_vec(),
                payload: data.to_vec(),
                extra: Vec::new(),
                method: 0,
                flags: if name.is_ascii() { 0 } else { 0x800 },
                crc: crc32fast::hash(data),
                csize: data.len() as u32,
                usize_: data.len() as u32,
                descriptor: None,
            }
        }
        /// raw deflate で入れる。`force` でなければ、縮まないときは無圧縮にする（`to_bytes` と同じ）。
        fn deflated(name: &str, data: &[u8], force: bool) -> Self {
            let mut e = Self::stored(name, data);
            let mut encoder =
                flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
            encoder.write_all(data).unwrap();
            let packed = encoder.finish().unwrap();
            if force || packed.len() < data.len() {
                e.csize = packed.len() as u32;
                e.payload = packed;
                e.method = 8;
            }
            e
        }
    }
    /// 壊れた・偽った ZIP を作る最小の組み立て。実体の並び（`entries`）と中央ディレクトリの並び（`central_order`）を別々に決められ、
    /// 方式・CRC・宣言する大きさ・拡張フィールドを自由に偽れる。`hidden` は中央ディレクトリに載せないローカルエントリで、先頭に置く。
    #[derive(Default)]
    struct ZipBuilder {
        entries: Vec<Entry>,
        hidden: Vec<Entry>,
        central_order: Option<Vec<usize>>,
    }
    impl ZipBuilder {
        fn index(&self, name: &str) -> usize {
            self.entries.iter().position(|e| e.name == name).unwrap()
        }
        fn write_local(out: &mut Vec<u8>, e: &Entry) {
            let flags = if e.descriptor.is_some() {
                e.flags | 8
            } else {
                e.flags
            };
            put32(out, 0x04034b50);
            for n in [20, flags, e.method, 0, DOS_DATE] {
                put16(out, n);
            }
            let (crc, csize, usize_) = if e.descriptor.is_some() {
                (0, 0, 0)
            } else {
                (e.crc, e.csize, e.usize_)
            };
            for n in [crc, csize, usize_] {
                put32(out, n);
            }
            put16(out, e.name.len() as u16);
            put16(out, e.extra.len() as u16);
            out.extend(e.name.as_bytes());
            out.extend(&e.extra);
            out.extend(&e.payload);
            if let Some(signed) = e.descriptor {
                if signed {
                    put32(out, 0x08074b50);
                }
                for n in [e.crc, e.csize, e.usize_] {
                    put32(out, n);
                }
            }
        }
        fn build(&self) -> Vec<u8> {
            let mut out = Vec::new();
            for e in &self.hidden {
                Self::write_local(&mut out, e);
            }
            let mut offsets = Vec::new();
            for e in &self.entries {
                offsets.push(out.len() as u32);
                Self::write_local(&mut out, e);
            }
            let start = out.len() as u32;
            let order: Vec<usize> = self
                .central_order
                .clone()
                .unwrap_or_else(|| (0..self.entries.len()).collect());
            for &i in &order {
                let e = &self.entries[i];
                let flags = if e.descriptor.is_some() {
                    e.flags | 8
                } else {
                    e.flags
                };
                put32(&mut out, 0x02014b50);
                for n in [20, 20, flags, e.method, 0, DOS_DATE] {
                    put16(&mut out, n);
                }
                for n in [e.crc, e.csize, e.usize_] {
                    put32(&mut out, n);
                }
                put16(&mut out, e.name.len() as u16);
                for _ in 0..4 {
                    put16(&mut out, 0);
                }
                put32(&mut out, 0);
                put32(&mut out, offsets[i]);
                out.extend(e.name.as_bytes());
            }
            let length = out.len() as u32 - start;
            put32(&mut out, 0x06054b50);
            for n in [0, 0, order.len() as u16, order.len() as u16] {
                put16(&mut out, n);
            }
            put32(&mut out, length);
            put32(&mut out, start);
            put16(&mut out, 0);
            out
        }
    }
    /// `to_bytes` と同じ並び（mimetype・manifest・名前順）の .pgt を組み立てで作る。壊すのは呼び出し側。
    fn standard_pgt(files: &BTreeMap<String, Vec<u8>>) -> ZipBuilder {
        standard_pgt_with(files, "PIGMENTRA-PGT-3", &file_lines(files))
    }
    fn standard_pgt_with(
        files: &BTreeMap<String, Vec<u8>>,
        header: &str,
        lines: &[String],
    ) -> ZipBuilder {
        let mut z = ZipBuilder::default();
        z.entries.push(Entry::stored("mimetype", MIME.as_bytes()));
        z.entries.push(Entry::deflated(
            MANIFEST,
            &manifest_bytes(header, lines),
            false,
        ));
        for (name, data) in files {
            z.entries.push(if name.ends_with(".png") {
                Entry::stored(name, data)
            } else {
                Entry::deflated(name, data, false)
            });
        }
        z
    }

    #[derive(Debug)]
    struct Header {
        name: String,
        method: u16,
        flags: u16,
        time: u16,
        date: u16,
        crc: u32,
        csize: u32,
        usize_: u32,
        offset: usize,
        data_offset: usize,
        local_offset: usize,
        extra: usize,
        comment: usize,
    }
    /// ファイルの先頭からローカルヘッダーを順にたどる（実体の並び）。
    fn local_headers(zip: &[u8]) -> Vec<Header> {
        let mut result = Vec::new();
        let mut at = 0;
        while at + 30 <= zip.len() && u32at(zip, at).unwrap() == 0x04034b50 {
            let name_len = u16at(zip, at + 26).unwrap() as usize;
            let extra = u16at(zip, at + 28).unwrap() as usize;
            let h = Header {
                name: String::from_utf8(zip[at + 30..at + 30 + name_len].to_vec()).unwrap(),
                method: u16at(zip, at + 8).unwrap(),
                flags: u16at(zip, at + 6).unwrap(),
                time: u16at(zip, at + 10).unwrap(),
                date: u16at(zip, at + 12).unwrap(),
                crc: u32at(zip, at + 14).unwrap(),
                csize: u32at(zip, at + 18).unwrap(),
                usize_: u32at(zip, at + 22).unwrap(),
                offset: at,
                data_offset: at + 30 + name_len + extra,
                local_offset: at,
                extra,
                comment: 0,
            };
            at = h.data_offset + h.csize as usize;
            result.push(h);
        }
        result
    }
    /// 末尾の終端レコード（コメント無し）から中央ディレクトリを読む。
    fn central_headers(zip: &[u8]) -> Vec<Header> {
        let end = zip.len() - 22;
        assert_eq!(u32at(zip, end).unwrap(), 0x06054b50);
        let count = u16at(zip, end + 10).unwrap() as usize;
        let mut at = u32at(zip, end + 16).unwrap() as usize;
        let mut result = Vec::new();
        for _ in 0..count {
            assert_eq!(u32at(zip, at).unwrap(), 0x02014b50);
            let name_len = u16at(zip, at + 28).unwrap() as usize;
            let extra = u16at(zip, at + 30).unwrap() as usize;
            let comment = u16at(zip, at + 32).unwrap() as usize;
            result.push(Header {
                name: String::from_utf8(zip[at + 46..at + 46 + name_len].to_vec()).unwrap(),
                method: u16at(zip, at + 10).unwrap(),
                flags: u16at(zip, at + 8).unwrap(),
                time: u16at(zip, at + 12).unwrap(),
                date: u16at(zip, at + 14).unwrap(),
                crc: u32at(zip, at + 16).unwrap(),
                csize: u32at(zip, at + 20).unwrap(),
                usize_: u32at(zip, at + 24).unwrap(),
                offset: at,
                data_offset: 0,
                local_offset: u32at(zip, at + 42).unwrap() as usize,
                extra,
                comment,
            });
            at += 46 + name_len + extra + comment;
        }
        result
    }
    /// 標準の CRC-32（試験の独立した実装。crc32fast を使わない）。
    fn crc32_bitwise(data: &[u8]) -> u32 {
        let mut crc = 0xffff_ffffu32;
        for &b in data {
            crc ^= b as u32;
            for _ in 0..8 {
                crc = if crc & 1 != 0 {
                    0xedb8_8320 ^ (crc >> 1)
                } else {
                    crc >> 1
                };
            }
        }
        !crc
    }
    fn refusal(bytes: &[u8]) -> Error {
        Archive::read(bytes).unwrap_err()
    }
    #[track_caller]
    fn assert_invalid(bytes: &[u8], reason: &str) {
        let error = refusal(bytes);
        assert!(
            matches!(error, Error::InvalidData(_)),
            "{reason}: {error:?}"
        );
        assert!(error.to_string().contains(reason), "{reason}: {error}");
    }

    // ───────────── 書き方: 並び・識別子・圧縮・整合 ─────────────

    #[test]
    fn mimetype_is_the_first_stored_entry_so_the_magic_sits_at_offset_38() {
        let zip = archive_of(&full_sample()).to_bytes().unwrap();
        assert_eq!(
            u32at(&zip, 0).unwrap(),
            0x04034b50,
            "local header signature"
        );
        assert_eq!(u16at(&zip, 8).unwrap(), 0, "method: stored");
        assert_eq!(
            u32at(&zip, 18).unwrap() as usize,
            MIME.len(),
            "compressed size"
        );
        assert_eq!(
            u32at(&zip, 22).unwrap() as usize,
            MIME.len(),
            "uncompressed size"
        );
        assert_eq!(u16at(&zip, 26).unwrap(), 8, "name length");
        assert_eq!(u16at(&zip, 28).unwrap(), 0, "no extra field (ODF)");
        assert_eq!(&zip[30..38], b"mimetype");
        assert_eq!(&zip[38..38 + MIME.len()], MIME.as_bytes());
    }
    #[test]
    fn entries_are_written_mimetype_manifest_then_name_order_in_both_directories() {
        let mut files = full_sample();
        files.insert("Zeta.bin".into(), vec![1]);
        files.insert("alpha.bin".into(), vec![2]);
        let zip = archive_of(&files).to_bytes().unwrap();
        let mut expected = vec!["mimetype".to_string(), MANIFEST.to_string()];
        let mut names: Vec<String> = files.keys().cloned().collect();
        names.sort_by(|a, b| a.as_bytes().cmp(b.as_bytes()));
        expected.extend(names);
        let local: Vec<String> = local_headers(&zip).into_iter().map(|h| h.name).collect();
        let central: Vec<String> = central_headers(&zip).into_iter().map(|h| h.name).collect();
        assert_eq!(local, expected, "実体の並び");
        assert_eq!(central, expected, "中央ディレクトリの並び");
        // 大文字は小文字より前（バイト順）
        assert!(
            expected.iter().position(|n| n == "Zeta.bin")
                < expected.iter().position(|n| n == "alpha.bin")
        );
    }
    #[test]
    fn png_is_stored_compressible_is_deflated_incompressible_is_stored() {
        let mut files = full_sample();
        files.insert("noise.bin".into(), noise(4096, 9));
        files.insert("empty.bin".into(), Vec::new());
        files.insert("one.bin".into(), vec![7]);
        let zip = archive_of(&files).to_bytes().unwrap();
        let local: BTreeMap<String, Header> = local_headers(&zip)
            .into_iter()
            .map(|h| (h.name.clone(), h))
            .collect();
        let png = &local["composite/Color.png"];
        assert_eq!(
            png.method, 0,
            "PNG は圧縮済みなので、よく縮む中身でも無圧縮"
        );
        assert_eq!(png.csize as usize, files["composite/Color.png"].len());
        let text = &local["notes.txt"];
        assert_eq!(text.method, 8, "縮む物は deflate");
        assert!((text.csize as usize) < files["notes.txt"].len());
        let random = &local["noise.bin"];
        assert_eq!(random.method, 0, "deflate が膨らませる中身は無圧縮");
        assert_eq!(random.csize, 4096);
        for tiny in ["empty.bin", "one.bin"] {
            assert_eq!(local[tiny].method, 0, "{tiny}");
            assert_eq!(local[tiny].csize, local[tiny].usize_, "{tiny}");
        }
        assert_eq!(local["mimetype"].method, 0);
        // どの方式で書いても読み直せて同じ中身
        let read = Archive::read(&zip).unwrap();
        for (name, data) in &files {
            assert_eq!(read.files[name].as_ref(), data.as_slice(), "{name}");
        }
    }
    /// 他の ZIP 実装が読めるよう、CRC・大きさ・オフセットが独立に計算した値と合い、ローカルヘッダーと中央ディレクトリが食い違わないこと。
    #[test]
    fn written_zip_is_internally_consistent_for_other_zip_readers() {
        assert_eq!(
            crc32_bitwise(b"123456789"),
            0xcbf4_3926,
            "テストの CRC-32 が標準の確認値と合う"
        );
        let mut files = full_sample();
        files.insert("noise.bin".into(), noise(777, 3));
        let archive = archive_of(&files);
        let zip = archive.to_bytes().unwrap();
        assert_eq!(
            zip,
            archive.to_bytes().unwrap(),
            "同じ中身はいつも同じバイト列"
        );
        assert_eq!(zip, archive_of(&files).to_bytes().unwrap());
        let local = local_headers(&zip);
        let central = central_headers(&zip);
        assert_eq!(local.len(), central.len());
        let mut expected_content: BTreeMap<String, Vec<u8>> = files.clone();
        expected_content.insert("mimetype".into(), MIME.as_bytes().to_vec());
        expected_content.insert(MANIFEST.into(), archive.manifest().to_vec());
        let mut next_offset = 0;
        for (l, c) in local.iter().zip(&central) {
            assert_eq!(l.name, c.name);
            assert_eq!(c.local_offset, l.offset, "{}", l.name);
            assert_eq!(l.offset, next_offset, "{}: 実体の間に隙間がない", l.name);
            next_offset = l.data_offset + l.csize as usize;
            assert_eq!(
                (c.method, c.crc, c.csize, c.usize_, c.flags, c.time, c.date),
                (l.method, l.crc, l.csize, l.usize_, l.flags, l.time, l.date),
                "{}",
                l.name
            );
            assert_eq!(
                (l.extra, c.extra, c.comment),
                (0, 0, 0),
                "{}: 追加の欄・コメントなし",
                l.name
            );
            assert_eq!(l.flags & 8, 0, "{}: データ記述子を使わない", l.name);
            let payload = &zip[l.data_offset..l.data_offset + l.csize as usize];
            let content = if l.method == 0 {
                payload.to_vec()
            } else {
                assert_eq!(l.method, 8, "{}", l.name);
                let mut v = Vec::new();
                flate2::read::DeflateDecoder::new(payload)
                    .read_to_end(&mut v)
                    .unwrap();
                v
            };
            assert_eq!(content, expected_content[&l.name], "{}", l.name);
            assert_eq!(l.crc, crc32_bitwise(&content), "{} の CRC-32", l.name);
            assert_eq!(l.usize_ as usize, content.len(), "{}", l.name);
            let (month, day) = ((l.date >> 5) & 15, l.date & 31);
            assert!(
                (1..=12).contains(&month) && (1..=31).contains(&day),
                "{}: 日付",
                l.name
            );
        }
        // 終端レコードは末尾の 22 バイト（コメントなし・後ろに何も足さない）。中央ディレクトリは実体の直後
        let end = zip.len() - 22;
        assert_eq!(u32at(&zip, end).unwrap(), 0x06054b50);
        assert_eq!(u16at(&zip, end + 8).unwrap() as usize, local.len());
        assert_eq!(u16at(&zip, end + 10).unwrap() as usize, local.len());
        assert_eq!(u32at(&zip, end + 16).unwrap() as usize, next_offset);
        assert_eq!(u32at(&zip, end + 12).unwrap() as usize + next_offset, end);
    }
    #[test]
    fn manifest_lists_hash_length_and_name_of_every_entry_in_order() {
        let mut files = full_sample();
        files.insert("Zeta.bin".into(), vec![1, 2, 3]);
        let archive = archive_of(&files);
        let mut names: Vec<&String> = files.keys().collect();
        names.sort_by(|a, b| a.as_bytes().cmp(b.as_bytes()));
        let mut expected = String::from("PIGMENTRA-PGT-3\n");
        for name in names {
            expected.push_str(&line(name, &files[name]));
            expected.push('\n');
        }
        assert_eq!(std::str::from_utf8(archive.manifest()).unwrap(), expected);
        // ZIP の中の manifest も同じバイト列
        let read = Archive::read(&archive.to_bytes().unwrap()).unwrap();
        assert_eq!(read.manifest(), expected.as_bytes());
    }
    #[test]
    fn longest_allowed_names_and_a_thousand_entries_round_trip() {
        let mut files = BTreeMap::from([(NATIVE.to_string(), vec![1u8])]);
        files.insert(format!("composite/{}", "c".repeat(86)), vec![2]); // 96 文字ちょうど
        files.insert("r".repeat(96), vec![3]);
        files.insert(format!("resources/{}", "s".repeat(86)), vec![4]);
        let mut i = 0;
        while files.len() < 1000 {
            files.insert(format!("e{i}"), vec![i as u8]);
            i += 1;
        }
        let zip = archive_of(&files).to_bytes().unwrap();
        let read = Archive::read(&zip).unwrap();
        assert_eq!(read.files.len(), 1000);
        for (name, data) in &files {
            assert_eq!(read.files[name].as_ref(), data.as_slice(), "{name}");
        }
        assert_eq!(local_headers(&zip).len(), 1002);
    }

    // ───────────── 書き出しの拒否 ─────────────

    /// 英数字と . - _ 以外・フォルダー・長すぎる名前など、書いても読んでも断る名前。
    fn unsafe_names() -> Vec<String> {
        let mut names: Vec<String> = [
            "../x",
            "/abs",
            "a\\b",
            "日本語.bin",
            "café.bin",
            ".hidden",
            "composite/.hidden",
            "sub/x.bin",
            "composite/",
            "composite/sub/x.png",
            "composite/../x",
            "composite//x.png",
            "a..b",
            " ",
            "a b",
            "a:b",
            "a\nb",
            "a\0b",
            "a\tb",
            "C:x",
            "x/",
            "./x",
            "COMPOSITE/x.png",
            "resources/",
            "resources/a/b",
            "resources/.x",
            "sets/X/document.utpaint",
            "sets/00000000-0000-0000-0000-000000000000/x",
        ]
        .map(String::from)
        .to_vec();
        names.push("n".repeat(97));
        names.push(format!("composite/{}", "c".repeat(87)));
        names
    }
    #[test]
    fn write_refuses_a_missing_native_document() {
        assert!(Archive::from_entries(BTreeMap::new()).is_err());
        // 名前は大文字・小文字を区別する
        let files = BTreeMap::from([("Document.utpaint".to_string(), vec![1u8])]);
        let error = Archive::from_entries(files).unwrap_err();
        assert!(matches!(error, Error::InvalidData(_)), "{error:?}");
        assert!(error.to_string().contains("正本"));
        // 正本は根かテクスチャセットの下にあればよい
        let set = "sets/01234567-89ab-cdef-0123-456789abcdef/document.utpaint";
        assert!(Archive::from_entries(BTreeMap::from([(set.to_string(), vec![1u8])])).is_ok());
    }
    #[test]
    fn write_refuses_every_unsafe_name() {
        for name in unsafe_names() {
            let mut files = full_sample();
            files.insert(name.clone(), vec![1]);
            let error = Archive::from_entries(files).unwrap_err();
            assert!(
                matches!(error, Error::InvalidData(_)),
                "{name:?}: {error:?}"
            );
            assert!(
                error.to_string().contains("不正なエントリ名"),
                "{name:?}: {error}"
            );
        }
    }
    // ───────────── 読みの拒否: ZIP として壊れている ─────────────

    #[test]
    fn things_that_are_not_zips_are_refused() {
        let inputs: Vec<Vec<u8>> = vec![
            Vec::new(),
            vec![0x50, 0x4b],
            noise(1000, 4),
            MIME.as_bytes().to_vec(),
            fake_png(64),
            vec![0; 22],
            b"PK\x03\x04".to_vec(),
            b"PK\x05\x06".to_vec(),
            [b"PK\x05\x06".as_slice(), &[0; 18]].concat(),
        ];
        for bytes in inputs {
            let error = refusal(&bytes);
            assert!(
                matches!(error, Error::InvalidData(_) | Error::Budget(_)),
                "長さ {}: {error:?}",
                bytes.len()
            );
        }
    }
    #[test]
    fn an_empty_zip_is_refused() {
        assert!(matches!(
            refusal(&ZipBuilder::default().build()),
            Error::InvalidData(_)
        ));
    }
    #[test]
    fn every_truncation_of_a_written_zip_is_refused_with_a_kind_the_screen_can_name() {
        let zip = archive_of(&small_sample()).to_bytes().unwrap();
        for n in 0..zip.len() {
            let error = refusal(&zip[..n]);
            assert!(
                matches!(error, Error::InvalidData(_) | Error::Budget(_)),
                "{n}: {error:?}"
            );
        }
    }

    // ───────────── 読みの拒否: mimetype ─────────────

    #[test]
    fn the_test_builder_makes_files_the_reader_accepts() {
        let files = full_sample();
        let read = Archive::read(&standard_pgt(&files).build()).unwrap();
        assert_eq!(read.files.len(), files.len());
        for (name, data) in &files {
            assert_eq!(read.files[name].as_ref(), data.as_slice(), "{name}");
        }
        // 書き手が作る ZIP と中身（manifest も）が同じ
        assert_eq!(read.manifest(), archive_of(&files).manifest());
    }
    #[test]
    fn a_missing_mimetype_is_refused() {
        let mut z = standard_pgt(&full_sample());
        z.entries.remove(0);
        assert_invalid(&z.build(), "mimetype");
    }
    #[test]
    fn a_mimetype_that_is_not_first_is_refused() {
        let mut z = standard_pgt(&full_sample());
        let mime = z.entries.remove(0);
        z.entries.insert(2, mime);
        assert_invalid(&z.build(), "mimetype");
    }
    #[test]
    fn a_wrong_mimetype_is_refused() {
        for mime in [
            "application/zip",
            "application/x-pigmentra\n",
            "APPLICATION/X-PIGMENTRA",
            "application/x-pigmentra2",
            "application/x-pigmentrs",
            "",
        ] {
            let mut z = standard_pgt(&full_sample());
            z.entries[0] = Entry::stored("mimetype", mime.as_bytes());
            assert_invalid(&z.build(), "mimetype");
        }
    }
    #[test]
    fn a_second_mimetype_is_refused() {
        let mut z = standard_pgt(&full_sample());
        z.entries.push(Entry::stored("mimetype", MIME.as_bytes()));
        assert_invalid(&z.build(), "重複");
    }
    /// 先頭の mimetype は、識別（38 バイト目）の確認が先に宣言の長さを見る。偽の宣言は、予算ではなく「先頭に無圧縮の
    /// mimetype が無い」として、確保せずに断られる。
    #[test]
    fn a_first_mimetype_with_a_false_declared_size_is_not_the_stored_mimetype() {
        for declared in [300u32, 1 << 20, u32::MAX] {
            let mut z = standard_pgt(&full_sample());
            z.entries[0].usize_ = declared;
            let bytes = z.build();
            let (result, largest) = largest_request(|| Archive::read(&bytes));
            let error = result.unwrap_err();
            assert!(
                matches!(&error, Error::InvalidData(why) if why.contains("先頭に無圧縮のmimetype")),
                "{declared}: {error:?}"
            );
            assert!(largest < SMALL_REQUEST, "{declared}: 確保 {largest}");
        }
    }
    /// 2 つ目の mimetype（物理的に先頭ではない）には 256 バイトの上限がある。宣言だけ大きくても、確保せずに予算超過で断る。
    /// 257 は、上限が mimetype 専用の 256 でなく一般の項目の上限だったら通ってしまう境目（その場合は別の理由で断られ、予算超過にならない）。
    #[test]
    fn a_second_mimetype_declared_larger_than_its_budget_is_refused_without_allocating() {
        for declared in [257u32, 300, 1 << 20, u32::MAX] {
            let mut z = standard_pgt(&full_sample());
            let mut second = Entry::stored("mimetype", MIME.as_bytes());
            second.usize_ = declared;
            z.entries.push(second);
            let bytes = z.build();
            let (result, largest) = largest_request(|| Archive::read(&bytes));
            let error = result.unwrap_err();
            assert!(matches!(error, Error::Budget(_)), "{declared}: {error:?}");
            assert!(largest < SMALL_REQUEST, "{declared}: 確保 {largest}");
        }
        // 上限ちょうどの 256 は予算では断らない（重複として断る）
        let mut z = standard_pgt(&full_sample());
        let mut second = Entry::stored("mimetype", &[b'x'; 256]);
        second.usize_ = 256;
        z.entries.push(second);
        assert_invalid(&z.build(), "重複");
    }
    /// 識別は ODF / OpenRaster と同じく「先頭 30 バイト目に無圧縮・拡張フィールド無しの mimetype、38 バイト目に中身」。
    /// 中央ディレクトリの並びだけ先頭でも、実体が先頭でない・圧縮されている・拡張フィールドがあるファイルは .pgt ではない。
    #[test]
    fn files_whose_magic_is_not_at_offset_38_are_refused() {
        for variant in [
            "deflated",
            "extra-field",
            "not-physically-first",
            "data-before-mimetype",
        ] {
            let mut z = standard_pgt(&full_sample());
            match variant {
                "deflated" => z.entries[0] = Entry::deflated("mimetype", MIME.as_bytes(), true),
                "extra-field" => z.entries[0].extra = vec![0xfe, 0xca, 4, 0, 1, 2, 3, 4],
                "not-physically-first" => {
                    let first = z.entries.remove(0);
                    z.entries.push(first);
                    let n = z.entries.len();
                    z.central_order = Some(std::iter::once(n - 1).chain(0..n - 1).collect());
                }
                _ => z
                    .hidden
                    .push(Entry::stored("hidden.bin", b"not listed anywhere")),
            }
            let bytes = z.build();
            assert_ne!(
                bytes.get(38..38 + MIME.len()),
                Some(MIME.as_bytes()),
                "{variant}: 組んだ物に識別子が無い"
            );
            assert_invalid(&bytes, "mimetype");
        }
    }

    // ───────────── 読みの拒否: manifest ─────────────

    #[test]
    fn a_missing_manifest_is_refused() {
        let mut z = standard_pgt(&full_sample());
        z.entries.remove(1);
        assert_invalid(&z.build(), "manifest");
    }
    #[test]
    fn a_newer_or_unknown_manifest_header_is_refused() {
        for header in [
            "",
            "DOTPAINT-MANIFEST-1",
            "pigmentra-pgt-1",
            "PIGMENTRA-PGT-0",
            "PIGMENTRA-PGT-03",
            "PIGMENTRA-PGT-+3",
            "PIGMENTRA-PGT--1",
            "PIGMENTRA-PGT-3 ",
            "PIGMENTRA-PGT-4",
            "PIGMENTRA-PGT-99999999999",
            "PIGMENTRA-SMART-3",
        ] {
            let files = full_sample();
            let z = standard_pgt_with(&files, header, &file_lines(&files));
            let error = refusal(&z.build());
            assert!(
                matches!(error, Error::InvalidData(_)),
                "{header:?}: {error:?}"
            );
            assert!(
                error.to_string().contains("manifest"),
                "{header:?}: {error}"
            );
        }
    }
    #[test]
    fn a_manifest_without_the_native_document_is_refused() {
        let mut files = full_sample();
        files.remove(NATIVE);
        assert_invalid(&standard_pgt(&files).build(), "正本");
    }
    #[test]
    fn malformed_manifest_lines_are_refused() {
        let templates = [
            "{h} {l}",
            "{h} {l} {n} extra",
            "{h}0 {l} {n}",
            "{h7} {l} {n}",
            "{hx} {l} {n}",
            "{h} -1 {n}",
            "{h} x {n}",
            "{h} +5 {n}",
            "{h} {l}x {n}",
            "{h} 536870913 {n}",
            "{h} 99999999999999999999999 {n}",
            "{h} {l} {n}\n{h} {l} {n}",
            "{h} {l} mimetype",
            "{h} {l} manifest.sha256",
            "{h} {l} ../{n}",
            "{h}  {l} {n}",
            "{H} {l} {n}",
        ];
        for template in templates {
            let files = full_sample();
            let doc = &files[NATIVE];
            let h = hash(doc);
            let text = template
                .replace("{hx}", &format!("z{}", &h[1..]))
                .replace("{h7}", &h[1..])
                .replace("{H}", &h.to_uppercase())
                .replace("{h}", &h)
                .replace("{l}", &doc.len().to_string())
                .replace("{n}", NATIVE);
            let mut lines: Vec<String> = files
                .iter()
                .filter(|(n, _)| n.as_str() != NATIVE)
                .map(|(n, d)| line(n, d))
                .collect();
            lines.push(text);
            let error = refusal(&standard_pgt_with(&files, "PIGMENTRA-PGT-3", &lines).build());
            assert!(
                matches!(error, Error::InvalidData(_) | Error::Budget(_)),
                "{template:?}: {error:?}"
            );
        }
    }
    #[test]
    fn a_manifest_that_is_not_utf8_is_refused() {
        let files = full_sample();
        let mut text = manifest_bytes("PIGMENTRA-PGT-3", &file_lines(&files));
        text.extend([0xff, 0xfe, b'\n']);
        let mut z = standard_pgt(&files);
        z.entries[1] = Entry::stored(MANIFEST, &text);
        assert_invalid(&z.build(), "UTF-8");
    }
    #[test]
    fn manifest_totals_and_declared_sizes_above_the_budget_are_refused() {
        let files = full_sample();
        // 合計の宣言が 768 MiB を超える（1 つずつは 512 MiB 以下）
        let mut lines = file_lines(&files);
        let empty = hash(&[]);
        lines.push(format!("{empty} 419430400 big1.bin"));
        lines.push(format!("{empty} 419430400 big2.bin"));
        let error = refusal(&standard_pgt_with(&files, "PIGMENTRA-PGT-3", &lines).build());
        assert!(matches!(error, Error::Budget(_)), "{error:?}");
        // manifest 自体が 1 MiB を超えると宣言する
        for declared in [2 * 1024 * 1024, u32::MAX] {
            let mut z = standard_pgt(&files);
            z.entries[1].usize_ = declared;
            let bytes = z.build();
            let (result, largest) = largest_request(|| Archive::read(&bytes));
            assert!(
                matches!(result, Err(Error::Budget(_))),
                "{declared}: {result:?}"
            );
            assert!(largest < SMALL_REQUEST, "{declared}: 確保 {largest}");
        }
    }

    // ───────────── 読みの拒否: 中身 ─────────────

    #[test]
    fn a_flipped_byte_inside_a_stored_entry_is_refused_naming_the_entry() {
        let zip = archive_of(&full_sample()).to_bytes().unwrap();
        let png = local_headers(&zip)
            .into_iter()
            .find(|h| h.name == "composite/Color.png")
            .unwrap();
        assert_eq!(png.method, 0);
        let mut bad = zip;
        bad[png.data_offset + 20] ^= 0x40;
        let error = refusal(&bad);
        assert!(matches!(error, Error::InvalidData(_)), "{error:?}");
        assert!(error.to_string().contains("composite/Color.png"), "{error}");
    }
    #[test]
    fn a_flipped_byte_inside_a_deflated_entry_is_refused_as_invalid_data() {
        let zip = archive_of(&full_sample()).to_bytes().unwrap();
        let notes = local_headers(&zip)
            .into_iter()
            .find(|h| h.name == "notes.txt")
            .unwrap();
        assert_eq!(notes.method, 8);
        for at in 0..notes.csize as usize {
            let mut bad = zip.clone();
            bad[notes.data_offset + at] ^= 0x10;
            let error = refusal(&bad);
            // 壊れた deflate が「ファイルの読み書きの失敗」（Io）に見えない: 壊れたデータとして断る
            assert!(
                matches!(error, Error::InvalidData(_)),
                "byte {at}: {error:?}"
            );
        }
    }
    #[test]
    fn a_wrong_zip_crc_is_refused_even_when_the_content_matches_the_manifest() {
        let mut z = standard_pgt(&full_sample());
        let i = z.index(NATIVE);
        z.entries[i].crc ^= 1;
        assert_invalid(&z.build(), "CRC");
    }
    #[test]
    fn duplicate_names_in_the_zip_are_refused() {
        for name in [NATIVE, MANIFEST, "composite/Color.png"] {
            let mut z = standard_pgt(&full_sample());
            let original = z.entries[z.index(name)].clone();
            z.entries.push(Entry::stored(name, &original.data));
            assert_invalid(&z.build(), "重複");
        }
    }
    #[test]
    fn unsafe_names_in_the_zip_are_refused() {
        for name in unsafe_names() {
            let files = full_sample();
            let mut z = standard_pgt(&files);
            let data = [1u8, 2, 3];
            z.entries.push(Entry::stored(&name, &data));
            // manifest にも載せて「載っていない」で落ちないようにする（空白・改行を含む名前は manifest の行に書けない）
            let listed = !name.contains(' ') && !name.contains('\n');
            if listed {
                let mut lines = file_lines(&files);
                lines.push(line(&name, &data));
                z.entries[1] =
                    Entry::deflated(MANIFEST, &manifest_bytes("PIGMENTRA-PGT-3", &lines), false);
            }
            let error = refusal(&z.build());
            assert!(
                matches!(error, Error::InvalidData(_)),
                "{name:?}: {error:?}"
            );
            let expected = if listed {
                "不正なエントリ名"
            } else {
                "manifest"
            };
            assert!(error.to_string().contains(expected), "{name:?}: {error}");
        }
    }
    #[test]
    fn an_unsupported_method_or_flag_is_refused() {
        for method in [1u16, 6, 9, 12, 14, 93, 95, 98, 99] {
            let mut z = standard_pgt(&full_sample());
            let i = z.index(NATIVE);
            z.entries[i].method = method;
            assert_invalid(&z.build(), "未対応");
        }
        // 暗号化・強い暗号化・ヘッダーのマスク・拡張した deflate
        for flags in [0x0001u16, 0x0040, 0x2000, 0x0010] {
            let mut z = standard_pgt(&full_sample());
            let i = z.index(NATIVE);
            z.entries[i].flags = flags;
            assert_invalid(&z.build(), "未対応");
        }
    }
    /// 詰め直したツール（Info-ZIP・7-Zip）は deflate の圧縮の水準の目安（ビット 1・2）を立てる。C# は旗を無視して読むので、
    /// Rust も deflate の項目では受け入れる（無圧縮の項目では意味の無い旗なので断る）。
    #[test]
    fn deflate_level_hints_are_accepted_for_deflated_entries_only() {
        for hint in [0x0002u16, 0x0004, 0x0006, 0x0806] {
            let files = full_sample();
            let mut z = standard_pgt(&files);
            for e in z.entries.iter_mut().filter(|e| e.method == 8) {
                e.flags = hint;
            }
            assert!(z.entries.iter().any(|e| e.method == 8));
            let read = Archive::read(&z.build()).unwrap_or_else(|e| panic!("{hint:#06x}: {e}"));
            for (name, data) in &files {
                assert_eq!(
                    read.files[name].as_ref(),
                    data.as_slice(),
                    "{hint:#06x} {name}"
                );
            }
        }
        // 水準の目安以外の旗（ビット 0・4・5・6・13 など）は deflate でも断る
        for flags in [0x0001u16, 0x0010, 0x0020, 0x0040, 0x2000, 0x0002 | 0x0001] {
            let mut z = standard_pgt(&full_sample());
            let i = z.index("notes.txt");
            assert_eq!(z.entries[i].method, 8);
            z.entries[i].flags = flags;
            assert_invalid(&z.build(), "未対応");
        }
        // 無圧縮の項目に水準の目安を立てたファイルは断る
        for hint in [0x0002u16, 0x0004, 0x0006] {
            let mut z = standard_pgt(&full_sample());
            let i = z.index("composite/Color.png");
            assert_eq!(z.entries[i].method, 0);
            z.entries[i].flags = hint;
            assert_invalid(&z.build(), "未対応");
        }
    }
    #[test]
    fn stored_bytes_longer_than_declared_are_refused() {
        let mut z = standard_pgt(&full_sample());
        let i = z.index("composite/Color.png");
        let mut payload = z.entries[i].data.clone();
        payload.extend([0u8; 100]);
        z.entries[i].csize = payload.len() as u32;
        z.entries[i].payload = payload;
        assert_invalid(&z.build(), "無圧縮");
    }
    #[test]
    fn a_zip_written_with_data_descriptors_is_read_and_a_wrong_descriptor_is_refused() {
        let files = full_sample();
        let mut z = standard_pgt(&files);
        // 先頭の mimetype は識別のために長さを前に書く（記述子は使えない）。残りは署名つき・なしを交互に
        for (i, e) in z.entries.iter_mut().enumerate().skip(1) {
            e.descriptor = Some(i % 2 == 0);
        }
        let read = Archive::read(&z.build()).unwrap();
        for (name, data) in &files {
            assert_eq!(read.files[name].as_ref(), data.as_slice(), "{name}");
        }
        // 記述子の CRC・大きさが中央ディレクトリと食い違えば断る（ローカルヘッダーの 0 を信用しない）
        let mut broken = standard_pgt(&files);
        for e in broken.entries.iter_mut().skip(1) {
            e.descriptor = Some(true);
        }
        // 記述子の中身は Entry の値で書くので、中央ディレクトリ側だけ変えるには組んだあとのバイト列を直す
        let bytes = broken.build();
        let headers = central_headers(&bytes);
        let doc = headers.iter().find(|h| h.name == NATIVE).unwrap();
        let descriptor = doc.local_offset + 30 + NATIVE.len() + doc.csize as usize;
        let mut bad = bytes;
        assert_eq!(u32at(&bad, descriptor).unwrap(), 0x08074b50);
        bad[descriptor + 4] ^= 1;
        assert_invalid(&bad, "データ記述子");
    }

    // ───────────── 展開爆弾・宣言を信用しない ─────────────

    /// 小さく宣言して大きく膨らむ（zip bomb）。宣言どおりの長さとそのハッシュを manifest に書いても通らず、宣言の長さを超えて展開しない。
    #[test]
    fn an_entry_that_inflates_far_beyond_its_declared_size_is_stopped_early() {
        let huge = vec![0u8; 16 * 1024 * 1024];
        let declared = huge[..64].to_vec();
        let mut files = full_sample();
        files.insert(NATIVE.into(), declared.clone());
        let mut z = standard_pgt(&files);
        let mut bomb = Entry::deflated(NATIVE, &huge, true);
        assert!(bomb.payload.len() < 64 * 1024, "組んだ圧縮データは小さい");
        bomb.crc = crc32fast::hash(&declared);
        bomb.usize_ = 64;
        let i = z.index(NATIVE);
        z.entries[i] = bomb;
        let bytes = z.build();
        let (result, largest) = largest_request(|| Archive::read(&bytes));
        let error = result.unwrap_err();
        assert!(matches!(error, Error::InvalidData(_)), "{error:?}");
        assert!(error.to_string().contains("Deflate"), "{error}");
        assert!(
            largest < SMALL_REQUEST,
            "16 MiB まで展開せず途中で止める: 確保 {largest}"
        );
    }
    /// 宣言より 1 バイト多く・少なく展開する物は断り、ちょうどの物は通る（境目）。
    #[test]
    fn inflating_one_byte_more_or_less_than_declared_is_refused_and_exact_is_read() {
        for (actual, accepted) in [(63usize, false), (64, true), (65, false)] {
            let declared = vec![5u8; 64];
            let mut files = full_sample();
            files.insert(NATIVE.into(), declared.clone());
            let mut z = standard_pgt(&files);
            let mut entry = Entry::deflated(NATIVE, &vec![5u8; actual], true);
            entry.usize_ = 64;
            entry.crc = crc32fast::hash(&declared);
            let i = z.index(NATIVE);
            z.entries[i] = entry;
            assert_eq!(Archive::read(&z.build()).is_ok(), accepted, "{actual}");
        }
    }
    /// 中身は 10 バイトなのに中央ディレクトリと manifest で大きく宣言する（予算内の嘘）。数百バイトのファイルで、
    /// 宣言どおりの大きさを先に確保させられない（宣言を信用しない）。
    #[test]
    fn a_tiny_entry_with_a_large_declared_size_does_not_preallocate() {
        for declared in [32u32 << 20, 400 << 20] {
            for deflate in [false, true] {
                let data = [9u8; 10];
                let mut files = full_sample();
                files.insert(NATIVE.into(), data.to_vec());
                let mut lines = file_lines(&files);
                *lines.iter_mut().find(|l| l.ends_with(NATIVE)).unwrap() =
                    format!("{} {declared} {NATIVE}", hash(&data));
                let mut z = standard_pgt_with(&files, "PIGMENTRA-PGT-3", &lines);
                let i = z.index(NATIVE);
                z.entries[i] = if deflate {
                    Entry::deflated(NATIVE, &data, true)
                } else {
                    Entry::stored(NATIVE, &data)
                };
                z.entries[i].usize_ = declared;
                let bytes = z.build();
                assert!(bytes.len() < 16 * 1024);
                let (result, largest) = largest_request(|| Archive::read(&bytes));
                let error = result.unwrap_err();
                assert!(
                    matches!(error, Error::InvalidData(_)),
                    "{declared} {deflate}: {error:?}"
                );
                assert!(
                    largest < SMALL_REQUEST,
                    "{declared} {deflate}: {} バイトの ZIP で確保 {largest}",
                    bytes.len()
                );
            }
        }
    }
    #[test]
    fn a_manifest_that_inflates_beyond_its_budget_is_stopped_early() {
        let files = full_sample();
        let mut z = standard_pgt(&files);
        let mut manifest = manifest_bytes("PIGMENTRA-PGT-3", &file_lines(&files));
        manifest.extend(std::iter::repeat_n(b'\n', 3 * 1024 * 1024));
        let mut bomb = Entry::deflated(MANIFEST, &manifest, true);
        bomb.usize_ = 1000;
        z.entries[1] = bomb;
        let bytes = z.build();
        let (result, largest) = largest_request(|| Archive::read(&bytes));
        let error = result.unwrap_err();
        assert!(matches!(error, Error::InvalidData(_)), "{error:?}");
        assert!(error.to_string().contains("Deflate"), "{error}");
        assert!(largest < SMALL_REQUEST, "確保 {largest}");
    }

    // ───────────── 壊れ方の網羅: 拒むか、同じ中身を返すか ─────────────

    /// 壊した ZIP を読み、拒む（`InvalidData`・`Budget`）か、元と同じ中身を返すかのどちらかであること。
    /// 違う中身を黙って返す・ほかの種類の失敗（Io など）・パニック・巨大な確保は、問題として溜める。
    fn judge(
        bad: &[u8],
        original: &Archive,
        what: impl Fn() -> String,
        problems: &mut Vec<String>,
    ) {
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            largest_request(|| Archive::read(bad))
        }));
        match outcome {
            Err(_) => problems.push(format!("{}: パニック", what())),
            Ok((result, largest)) => {
                if largest >= SMALL_REQUEST {
                    problems.push(format!("{}: 確保 {largest}", what()));
                }
                match result {
                    Ok(read) => {
                        if read.files != original.files
                            || read.manifest != original.manifest
                            || read.level != original.level
                        {
                            problems.push(format!("{}: 違う中身で受理", what()));
                        }
                    }
                    Err(Error::InvalidData(_) | Error::Budget(_)) => {}
                    Err(other) => problems.push(format!("{}: {other:?}", what())),
                }
            }
        }
        // 流して読む新しい読み手（`Package`）も、今の形のファイルには同じ判定をする（受けるなら同じ中身、断るなら壊れた・予算の種類）
        let old = Archive::read(bad).ok();
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            largest_request(|| {
                pigmentra_io::Package::read_bytes(bad, &pigmentra_io::Limits::default())
            })
        }));
        match outcome {
            Err(_) => problems.push(format!("{}: 新しい読み手がパニック", what())),
            Ok((result, largest)) => {
                if largest >= SMALL_REQUEST {
                    problems.push(format!("{}: 新しい読み手の確保 {largest}", what()));
                }
                match (result, old) {
                    (Ok(read), Some(old)) => {
                        let same = read.level == old.level
                            && read.read_manifest() == Some(&old.manifest[..])
                            && read.files.len() == old.files.len()
                            && read.files.iter().all(|(k, v)| {
                                old.files
                                    .get(k)
                                    .is_some_and(|o| v.in_memory() == Some(&o[..]))
                            });
                        if !same {
                            problems.push(format!("{}: 新しい読み手が違う中身で受理", what()));
                        }
                    }
                    (Ok(_), None) => problems.push(format!("{}: 新しい読み手だけが受理", what())),
                    (Err(e), Some(_)) => {
                        problems.push(format!("{}: 新しい読み手だけが拒否 {e:?}", what()))
                    }
                    (Err(Error::InvalidData(_) | Error::Budget(_)), None) => {}
                    (Err(other), None) => {
                        problems.push(format!("{}: 新しい読み手 {other:?}", what()))
                    }
                }
            }
        }
    }
    fn assert_no_problems(problems: &[String], started: std::time::Instant) {
        assert!(
            problems.is_empty(),
            "{} 件: {:?}",
            problems.len(),
            &problems[..problems.len().min(10)]
        );
        assert!(
            started.elapsed() < std::time::Duration::from_secs(10),
            "{:?}",
            started.elapsed()
        );
    }
    /// `PGT-4`（zip64 の位置と終端の記録つき）の壊し方の網羅: 1 バイトずつ・極端な値・乱数の複数バイト。断るか、同じ中身で読むか
    /// で、パニック・大きな確保・壊れたもの以外の種類の断りは無い。
    #[test]
    fn every_damage_of_a_pgt_4_zip64_file_is_refused_or_harmless() {
        let started = std::time::Instant::now();
        let t = pigmentra_io::Thresholds {
            classic_total_bytes: 10,
            zip64_offset_at: 64,
            zip64_count_above: 2,
            ..pigmentra_io::Thresholds::REAL
        };
        let files: pigmentra_io::package::Files = small_sample()
            .into_iter()
            .map(|(k, v)| (k, pigmentra_io::Blob::from(v)))
            .collect();
        let zip = t.scoped(|| {
            pigmentra_io::Package::build(files, 3)
                .unwrap()
                .to_bytes()
                .unwrap()
        });
        assert!(
            zip.windows(4).any(|w| w == b"PK\x06\x06"),
            "zip64 の終端がある"
        );
        let limits = pigmentra_io::Limits::default();
        let original = pigmentra_io::Package::read_bytes(&zip, &limits).unwrap();
        assert_eq!(original.manifest_version(), 4);
        let mut problems = Vec::new();
        let (mut accepted, mut refused) = (0usize, 0usize);
        let mut judge4 = |bad: &[u8], what: &dyn Fn() -> String| {
            let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                largest_request(|| pigmentra_io::Package::read_bytes(bad, &limits))
            }));
            match outcome {
                Err(_) => problems.push(format!("{}: パニック", what())),
                Ok((result, largest)) => {
                    if largest >= SMALL_REQUEST {
                        problems.push(format!("{}: 確保 {largest}", what()));
                    }
                    match result {
                        Ok(read) => {
                            accepted += 1;
                            let same = read.read_manifest() == original.read_manifest()
                                && read.files.len() == original.files.len()
                                && read.files.iter().all(|(k, v)| {
                                    original
                                        .files
                                        .get(k)
                                        .is_some_and(|o| v.in_memory() == o.in_memory())
                                });
                            if !same {
                                problems.push(format!("{}: 違う中身で受理", what()));
                            }
                        }
                        Err(Error::InvalidData(_) | Error::Budget(_)) => refused += 1,
                        Err(other) => problems.push(format!("{}: {other:?}", what())),
                    }
                }
            }
        };
        for mask in [0xffu8, 0x01, 0x80] {
            for i in 0..zip.len() {
                let mut bad = zip.clone();
                bad[i] ^= mask;
                judge4(&bad, &|| format!("offset {i} ^ {mask:#x}"));
            }
        }
        let patterns: [&[u8]; 4] = [
            &[0xff, 0xff, 0xff, 0xff],
            &[0, 0, 0, 0],
            &[0xff; 8],
            &[0; 8],
        ];
        for pattern in patterns {
            for i in 0..=zip.len() - pattern.len() {
                let mut bad = zip.clone();
                bad[i..i + pattern.len()].copy_from_slice(pattern);
                judge4(&bad, &|| format!("offset {i} {pattern:02x?}"));
            }
        }
        let mut rng = Rng(20_261_005);
        for round in 0..3000 {
            let mut bad = zip.clone();
            for _ in 0..1 + rng.below(6) {
                let i = rng.below(bad.len());
                bad[i] = rng.next() as u8;
            }
            judge4(&bad, &|| format!("乱数 {round}"));
        }
        for n in 0..zip.len() {
            judge4(&zip[..n], &|| format!("切れた {n}"));
        }
        // 網羅が読み手を通っている（ほとんどを断り、時刻の欄などの無害な変更は受ける）
        assert!(
            refused > 10_000 && accepted > 10,
            "断った {refused}、受けた {accepted}"
        );
        assert_no_problems(&problems, started);
    }
    /// 全バイト位置の網羅（上の 3 本）が対象にする ZIP の大きさ。「小さな ZIP」の主張を測った範囲に結びつけ、
    /// 見本を大きくして網羅が重くなったり、網羅の意味（全位置）が薄まったりしたら気づく。
    #[test]
    fn the_zip_swept_byte_by_byte_stays_about_a_kilobyte() {
        let zip = archive_of(&small_sample()).to_bytes().unwrap();
        assert!((512..=1024).contains(&zip.len()), "{} バイト", zip.len());
    }
    /// 1 バイトをどこで変えても、拒むか同じ中身を返すか。時刻や属性など中身に関わらない欄は変えても読めてよい。
    #[test]
    fn every_single_byte_change_is_refused_or_harmless() {
        let started = std::time::Instant::now();
        let original = archive_of(&small_sample());
        let zip = original.to_bytes().unwrap();
        let mut problems = Vec::new();
        for mask in [0xffu8, 0x01, 0x80] {
            for i in 0..zip.len() {
                let mut bad = zip.clone();
                bad[i] ^= mask;
                judge(
                    &bad,
                    &original,
                    || format!("offset {i} ^ {mask:#x}"),
                    &mut problems,
                );
            }
        }
        assert_no_problems(&problems, started);
    }
    /// どの位置にも、大きさ・オフセット・個数の欄で問題になりやすい値（0、zip64 の印 0xFFFFFFFF、符号の境目）を書き込む。
    #[test]
    fn extreme_field_values_anywhere_are_refused_or_harmless() {
        let started = std::time::Instant::now();
        let original = archive_of(&small_sample());
        let zip = original.to_bytes().unwrap();
        let patterns: [&[u8]; 6] = [
            &[0xff, 0xff, 0xff, 0xff],
            &[0, 0, 0, 0],
            &[0xff, 0xff, 0xff, 0x7f],
            &[0, 0, 0, 0x80],
            &[0xff, 0xff],
            &[0, 0],
        ];
        let mut problems = Vec::new();
        for pattern in patterns {
            for i in 0..=zip.len() - pattern.len() {
                let mut bad = zip.clone();
                bad[i..i + pattern.len()].copy_from_slice(pattern);
                judge(
                    &bad,
                    &original,
                    || format!("offset {i} {pattern:02x?}"),
                    &mut problems,
                );
            }
        }
        assert_no_problems(&problems, started);
    }
    /// 固定の種で、1〜6 バイトを同時に変えた版を 3000 通り読む。
    #[test]
    fn random_multi_byte_damage_is_refused_or_harmless() {
        let started = std::time::Instant::now();
        let original = archive_of(&small_sample());
        let zip = original.to_bytes().unwrap();
        let mut rng = Rng(20_261_002);
        let mut problems = Vec::new();
        for round in 0..3000 {
            let mut bad = zip.clone();
            let mut at = Vec::new();
            for _ in 0..1 + rng.below(6) {
                let i = rng.below(bad.len());
                bad[i] = rng.next() as u8;
                at.push(i);
            }
            judge(
                &bad,
                &original,
                || format!("round {round} at {at:?}"),
                &mut problems,
            );
        }
        assert_no_problems(&problems, started);
    }
    /// 書いた全項目の入った大きめの ZIP（deflate・無圧縮・PNG の混在）でも、同じ方針で数を絞って壊す。
    #[test]
    fn random_damage_of_a_larger_zip_is_refused_or_harmless() {
        let started = std::time::Instant::now();
        let original = archive_of(&full_sample());
        let zip = original.to_bytes().unwrap();
        let mut rng = Rng(7);
        let mut problems = Vec::new();
        for round in 0..300 {
            let mut bad = zip.clone();
            for _ in 0..1 + rng.below(4) {
                let i = rng.below(bad.len());
                bad[i] = rng.next() as u8;
            }
            judge(&bad, &original, || format!("round {round}"), &mut problems);
        }
        assert_no_problems(&problems, started);
    }
}

mod atomic {
    use pigmentra_io::atomic::*;
    #[allow(unused_imports)]
    use {
        std::borrow::Cow,
        std::cell::Cell,
        std::fmt,
        std::fs::{self, File, OpenOptions},
        std::io::{self, Read},
        std::path::{Path, PathBuf},
        std::sync::atomic::{AtomicU64, Ordering},
        std::time::Duration,
    };

    struct Scratch(PathBuf);
    impl Scratch {
        fn new(tag: &str) -> Scratch {
            let p = std::env::temp_dir().join(format!(
                "pigmentra-io-atomic-{tag}-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir_all(&p).unwrap();
            Scratch(p)
        }
        fn names(&self) -> Vec<String> {
            let mut names: Vec<String> = fs::read_dir(&self.0)
                .unwrap()
                .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .collect();
            names.sort();
            names
        }
    }
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn replacing_writes_the_bytes_and_leaves_no_temp_file() {
        let s = Scratch::new("ok");
        let path = s.0.join("a.conf");
        replace_bytes(&path, b"one").unwrap();
        replace_bytes(&path, b"two").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"two");
        assert_eq!(s.names(), ["a.conf"]);
        // フォルダが無ければ、選んだときだけ作る
        let nested = s.0.join("x/y/b.conf");
        assert!(replace_bytes(&nested, b"b").is_err());
        let opts = ReplaceOptions {
            create_dirs: true,
            ..Default::default()
        };
        replace_with(&nested, &opts, |f| io::Write::write_all(f, b"b")).unwrap();
        assert_eq!(fs::read(&nested).unwrap(), b"b");
    }

    #[test]
    fn a_failure_midway_keeps_the_old_file_and_leaves_no_temp_file() {
        let s = Scratch::new("fail");
        let path = s.0.join("a.conf");
        replace_bytes(&path, b"old").unwrap();
        // 書く途中の失敗（`?` で抜ける）
        let error = replace_with(&path, &ReplaceOptions::default(), |f| {
            io::Write::write_all(f, b"half")?;
            Err(io::Error::other("書けない"))
        })
        .unwrap_err();
        assert_eq!(error.to_string(), "書けない");
        // 置き換える前の失敗
        assert!(failing(|| replace_bytes(&path, b"new")).is_err());
        assert!(
            replace_bytes(&path, b"after").is_ok(),
            "失敗させるのは f の間だけ"
        );
        assert_eq!(fs::read(&path).unwrap(), b"after");
        assert_eq!(s.names(), ["a.conf"]);
    }

    #[test]
    fn a_false_verify_or_an_oversized_file_does_not_replace() {
        let s = Scratch::new("verify");
        let path = s.0.join("a.bin");
        replace_bytes(&path, b"old").unwrap();
        let seen = std::cell::RefCell::new(Vec::new());
        let check = |read: &[u8]| {
            seen.borrow_mut().push(read.to_vec());
            read == b"good"
        };
        let opts = ReplaceOptions {
            limit: Some(8),
            verify: Some(&check),
            create_dirs: false,
        };
        let error = replace_with(&path, &opts, |f| io::Write::write_all(f, b"bad")).unwrap_err();
        assert_eq!(rejected(&error), Some(Rejected::Mismatch));
        let error =
            replace_with(&path, &opts, |f| io::Write::write_all(f, b"too large!")).unwrap_err();
        assert_eq!(rejected(&error), Some(Rejected::TooLarge));
        assert_eq!(fs::read(&path).unwrap(), b"old");
        assert_eq!(s.names(), ["a.bin"]);
        replace_with(&path, &opts, |f| io::Write::write_all(f, b"good")).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"good");
        assert_eq!(
            seen.borrow().as_slice(),
            [b"bad".to_vec(), b"good".to_vec()]
        );
        assert_eq!(rejected(&io::Error::other("x")), None);
    }

    #[test]
    fn two_writers_in_one_process_do_not_collide_on_the_temp_name() {
        let s = Scratch::new("two");
        let path = s.0.join("same.conf");
        // 1 つ目の一時ファイルを開いたまま、2 つ目を書き切る
        let inner = replace_with(&path, &ReplaceOptions::default(), |f| {
            io::Write::write_all(f, b"outer")?;
            replace_bytes(&path, b"inner")
        });
        inner.unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"outer", "後に確定した方");
        assert_eq!(s.names(), ["same.conf"]);
        // スレッドから同時に
        let threads: Vec<_> = (0..8)
            .map(|i| {
                let path = path.clone();
                std::thread::spawn(move || replace_bytes(&path, format!("{i}").as_bytes()))
            })
            .collect();
        for t in threads {
            t.join().unwrap().unwrap();
        }
        assert_eq!(s.names(), ["same.conf"]);
    }

    /// 共有違反を模す失敗（本物の判定は Windows の OS のエラー番号。ここでは種類で見分ける）。
    fn pretend_busy() -> io::Error {
        io::Error::from(io::ErrorKind::PermissionDenied)
    }
    fn is_pretend_busy(e: &io::Error) -> bool {
        e.kind() == io::ErrorKind::PermissionDenied
    }

    #[test]
    fn a_busy_replace_is_retried_until_it_goes_through_or_the_budget_runs_out() {
        let s = Scratch::new("busy");
        let path = s.0.join("a.conf");
        replace_bytes(&path, b"old").unwrap();
        // 3 回掴まれてから通る
        let (mut left, mut slept) = (3, Vec::new());
        replace_with_seams(
            &path,
            &ReplaceOptions::default(),
            |f| io::Write::write_all(f, b"new"),
            &mut Seams {
                rename: &mut |from, to| {
                    if left > 0 {
                        left -= 1;
                        Err(pretend_busy())
                    } else {
                        fs::rename(from, to)
                    }
                },
                busy: &is_pretend_busy,
                sleep: &mut |d| slept.push(d),
            },
        )
        .unwrap();
        assert_eq!(slept, [10, 20, 40].map(Duration::from_millis));
        assert_eq!(fs::read(&path).unwrap(), b"new");
        // ずっと掴まれている: 待ちの合計は予算ちょうどで、その失敗を返す。前のファイルのまま、一時ファイルも残らない
        let mut slept = Vec::new();
        let error = replace_with_seams(
            &path,
            &ReplaceOptions::default(),
            |f| io::Write::write_all(f, b"never"),
            &mut Seams {
                rename: &mut |_, _| Err(pretend_busy()),
                busy: &is_pretend_busy,
                sleep: &mut |d| slept.push(d),
            },
        )
        .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
        assert_eq!(slept.iter().sum::<Duration>(), BUSY_BUDGET);
        assert_eq!(fs::read(&path).unwrap(), b"new");
        assert_eq!(s.names(), ["a.conf"]);
        // 本物の判定は Windows の共有違反・ロック違反・アクセス拒否だけ
        let os = |code| io::Error::from_raw_os_error(code);
        assert_eq!(
            [os(5), os(32), os(33), os(2)].map(|e| is_busy(&e)),
            [cfg!(windows), cfg!(windows), cfg!(windows), false]
        );
    }

    #[test]
    fn leftover_names_are_told_apart_from_other_files() {
        let name = pending_name("a.conf");
        assert!(is_leftover_name("a.conf", &name), "{name}");
        assert_eq!(leftover_target(&name), Some("a.conf"));
        assert_eq!(
            leftover_target(".pigmentra-1.2.3-x.exe.12-3.pending~"),
            Some("pigmentra-1.2.3-x.exe")
        );
        for other in [
            "a.conf",
            ".a.conf.12.pending~",
            ".a.conf.x-3.pending~",
            "a.conf.12-3.pending~",
            ".a.conf.12-3.pending",
            "..12-3.pending~",
        ] {
            assert_eq!(leftover_target(other), None, "{other}");
            assert!(!is_leftover_name("a.conf", other), "{other}");
        }
    }

    /// 置き先の名前の長さ（255 バイトまで）によらず、一時ファイルの名前が OS の上限に収まり、片付けの見分けも通る。
    #[test]
    fn a_long_target_name_gets_a_temp_name_within_the_os_limit() {
        // 200 バイトちょうどまではそのまま、超えたら切る
        let exact = "a".repeat(STEM_MAX - 5) + ".conf";
        assert_eq!(exact.len(), STEM_MAX);
        assert!(pending_name(&exact).starts_with(&format!(".{exact}.")));
        let over = "a".repeat(STEM_MAX - 4) + ".conf";
        assert!(!pending_name(&over).starts_with(&format!(".{over}.")));
        // ASCII と、3 バイトの文字（切る位置が文字の途中に当たる）で、上限いっぱいの名前
        let ascii = "a".repeat(250) + ".conf";
        let wide = "あ".repeat(83) + ".conf";
        let wide_shifted = "x".to_string() + &"あ".repeat(83) + ".conf";
        for name in [&ascii, &wide, &wide_shifted] {
            assert!(name.len() <= 255, "{}", name.len());
            let temp = pending_name(name);
            // pid・通し番号が最も長い形でも 255 に収まる
            let widest = format!(".{}.{}-{}.pending~", stem(name), u32::MAX, u64::MAX);
            assert!(temp.len() <= 255 && widest.len() <= 255, "{}", widest.len());
            assert!(is_leftover_name(name, &temp), "{temp}");
            assert_eq!(leftover_target(&temp), Some(&*stem(name)));
        }
        // 先頭が同じでも、別の置き先の一時ファイルは取り違えない（短い名前の一時ファイルも）
        let sibling = "a".repeat(250) + ".bak";
        assert!(!is_leftover_name(&ascii, &pending_name(&sibling)));
        assert!(!is_leftover_name(&ascii, &pending_name("a.conf")));
        assert!(!is_leftover_name("a.conf", &pending_name(&ascii)));
    }

    /// 前は一時ファイルの名前が 255 バイトを超え、置き先は作れるのに書けなかった名前（ほかの OS・ファイルシステムの上限は確かめていない）。
    #[cfg(unix)]
    #[test]
    fn a_target_name_near_the_os_limit_can_be_replaced() {
        let s = Scratch::new("long");
        for name in ["a".repeat(250) + ".conf", "あ".repeat(83) + ".conf"] {
            let path = s.0.join(&name);
            replace_bytes(&path, b"one").unwrap();
            replace_bytes(&path, b"two").unwrap();
            assert_eq!(fs::read(&path).unwrap(), b"two");
            let error = failing(|| replace_bytes(&path, b"three")).unwrap_err();
            assert_eq!(error.to_string(), "replace failed (test)");
            fs::remove_file(&path).unwrap();
            assert!(
                s.names().is_empty(),
                "一時ファイルが残っている: {:?}",
                s.names()
            );
        }
    }
}

mod brushes_clipstudio {
    use pigmentra_io::brushes::clipstudio::*;
    use std::time::{Duration, SystemTime};
    #[allow(unused_imports)]
    use {
        pigmentra_core::{Brush, BrushTip},
        pigmentra_io::brushes::{
            import_bytes, pretty_name, BrushImportError, FileKind, MAX_SUT_BYTES,
        },
        std::collections::VecDeque,
        std::fs::File,
        std::io::{self, Read},
        std::path::{Path, PathBuf},
    };

    fn temp_file(name: &str, bytes: &[u8]) -> PathBuf {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/clipstudio-unit-tests")
            .join(format!("{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("x.sut");
        std::fs::write(&path, bytes).unwrap();
        path
    }

    fn touch(path: &Path, offset_secs: u64) {
        let file = std::fs::OpenOptions::new().write(true).open(path).unwrap();
        file.set_modified(SystemTime::now() + Duration::from_secs(offset_secs))
            .unwrap();
    }

    #[test]
    fn a_file_that_changes_while_it_is_read_is_read_again() {
        let path = temp_file("changes", b"0123456789");
        let mut calls = 0;
        // 1 回目と 2 回目の読みの最中に、更新時刻が変わる（書き込みの途中を表す）。3 回目は静か
        let bytes = read_stable_with(&path, 1 << 20, &mut |attempt| {
            calls += 1;
            if attempt < 2 {
                touch(&path, 10 + attempt as u64);
            }
        })
        .unwrap();
        assert_eq!(bytes, b"0123456789");
        assert_eq!(calls, 3);
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn a_file_that_never_settles_is_refused_instead_of_returning_a_torn_read() {
        let path = temp_file("never", b"abc");
        let result = read_stable_with(&path, 1 << 20, &mut |attempt| {
            std::fs::write(&path, vec![b'x'; 10 + attempt]).unwrap();
        });
        match result {
            Err(BrushImportError::Io(e)) => assert_eq!(e.kind(), io::ErrorKind::ResourceBusy),
            other => panic!("ResourceBusy のはず: {other:?}"),
        }
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn a_journal_that_appears_during_the_read_is_waited_out_and_the_next_try_is_returned() {
        let path = temp_file("journal-appears", b"0123456789");
        let journal = journal_path(&path);
        let mut calls = 0;
        // 1 回目の読みの最中に書き手が書き始めてジャーナルができる（本体の大きさ・更新時刻は変わらない）。2 回目の読みの最中に終えて消える
        let bytes = read_stable_with(&path, 1 << 20, &mut |attempt| {
            calls += 1;
            match attempt {
                0 => std::fs::write(&journal, [0xd9, 1, 2, 3]).unwrap(),
                1 => std::fs::remove_file(&journal).unwrap(),
                _ => {}
            }
        })
        .unwrap();
        assert_eq!(bytes, b"0123456789");
        assert_eq!(
            calls, 3,
            "ジャーナルが残っていた 2 回は捨てて、3 回目を返す"
        );
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn only_a_journal_that_is_not_finished_counts() {
        let path = temp_file("journal-kinds", b"abc");
        let journal = journal_path(&path);
        assert!(journal.ends_with("x.sut-journal"));
        assert!(!journal_pending(&path), "無い");
        std::fs::write(&journal, b"").unwrap();
        assert!(!journal_pending(&path), "空（DELETE・TRUNCATE で終えた後）");
        std::fs::write(&journal, [0u8; 512]).unwrap();
        assert!(
            !journal_pending(&path),
            "先頭が 0（PERSIST で無効にした後）"
        );
        std::fs::write(&journal, [0xd9, 0xd5, 0x05, 0xf9]).unwrap();
        assert!(journal_pending(&path), "先頭が 0 でない");
        // ファイルでなく、開けないもの（書き手が掴んでいる場合の代わり）は、確定済みとは言えない
        std::fs::remove_file(&journal).unwrap();
        std::fs::create_dir(&journal).unwrap();
        assert!(journal_pending(&path));
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn a_file_over_the_limit_is_refused_and_one_at_the_limit_is_read() {
        let path = temp_file("grows", b"0123");
        assert!(matches!(
            read_stable(&path, 3),
            Err(BrushImportError::FileTooLarge { limit: 3 })
        ));
        assert_eq!(read_stable(&path, 4).unwrap(), b"0123");
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }
}

mod brushes_reader {
    #[allow(unused_imports)]
    use pigmentra_io::brushes::error::{Counted, Fault, PackBitsFault, Result};
    use pigmentra_io::brushes::reader::*;

    #[test]
    fn reads_stop_at_the_end_without_panicking() {
        let mut r = Reader::new(&[1, 2, 3]);
        assert_eq!(r.u16().unwrap(), 0x0102);
        assert!(matches!(r.u16(), Err(Fault::Truncated { offset: 2 })));
        r.set_position(100);
        assert!(r.u8().is_err());
        assert_eq!(r.remaining(), 0);
        assert!(
            r.bytes(0).is_err(),
            "終わりを越えた位置からは 0 バイトの読みも断る"
        );
    }

    #[test]
    fn declared_counts_must_fit_the_rest() {
        let r = Reader::new(&[0; 10]);
        assert_eq!(r.count(10, 1, Counted::PixelData).unwrap(), 10);
        assert!(r.count(11, 1, Counted::PixelData).is_err());
        assert!(r.count(6, 2, Counted::PixelData).is_err());
        assert!(
            r.count(u32::MAX, 4, Counted::PixelData).is_err(),
            "32 bit の積があふれない"
        );
    }

    #[test]
    fn packbits_matches_the_rows_of_the_published_description() {
        assert_eq!(
            decode_packbits_row(&[0x00, 255, 0xFF, 0], 3).unwrap(),
            vec![255, 0, 0]
        );
        assert_eq!(
            decode_packbits_row(&[0xFF, 0, 0x00, 128], 3).unwrap(),
            vec![0, 0, 128]
        );
        assert_eq!(
            decode_packbits_row(&[0x80, 0x00, 7], 1).unwrap(),
            vec![7],
            "-128 は何もしない"
        );
        assert!(decode_packbits_row(&[0x00, 1], 2).is_err(), "途中で終わる");
        assert!(decode_packbits_row(&[0x02, 1, 2], 2).is_err(), "幅を超える");
        assert!(
            decode_packbits_row(&[0xFE, 9], 2).is_err(),
            "繰り返しが幅を超える（3 回）"
        );
        assert!(
            decode_packbits_row(&[0xFF], 2).is_err(),
            "繰り返しの値が無い"
        );
    }

    #[test]
    fn the_budget_refuses_what_it_cannot_cover() {
        let mut b = Budget::new(10);
        b.take(6).unwrap();
        assert_eq!(b.take(5), Err(Fault::Budget));
        b.take(4).unwrap();
    }

    #[test]
    fn utf16_drops_trailing_nuls_and_replaces_broken_surrogates() {
        assert_eq!(utf16be(&[0x00, 0x41, 0x00, 0x00]), "A");
        assert_eq!(utf16be(&[0xD8, 0x00, 0x00, 0x41]), "\u{FFFD}A");
    }
}

mod brushes_sut_blob {
    use crate::brushes_sut_blob_build::*;
    use pigmentra_io::brushes::sut::blob::*;
    #[allow(unused_imports)]
    use {pigmentra_io::brushes::reader::Reader, pigmentra_io::brushes::short_text};

    #[test]
    fn effector_reads_flags_minimum_and_curves() {
        let pts: &[(f64, f64)] = &[(0.0, 0.0), (0.5, 0.8), (1.0, 1.0)];
        for header in [40usize, 44] {
            let blob = effector(header, 0x10, 25, &[pts, &[(0.0, 1.0), (1.0, 0.0)]]);
            let e = parse_effector(&blob).unwrap();
            assert_eq!(e.flags, Effector::PRESSURE);
            assert_eq!(e.minimums, [0.25, 0.0, 0.0, 0.0]);
            assert_eq!(e.curves.len(), 2);
            assert_eq!(e.curves[0], pts);
        }
        let blob = effector(44, 0x10 | 0x20 | 0x80, 0, &[]);
        let e = parse_effector(&blob).unwrap();
        assert_eq!(e.flags, 0xB0);
        assert!(e.curves.is_empty());
    }

    #[test]
    fn effector_reads_a_negative_minimum_as_signed_and_keeps_the_unsigned_one() {
        let mut blob = effector(48, 0x80, 0, &[]);
        // 7 番目の整数（ランダムの最小値）に −100、4 番目（筆圧）に 50
        blob[24..28].copy_from_slice(&(-100i32).to_be_bytes());
        blob[12..16].copy_from_slice(&50u32.to_be_bytes());
        let e = parse_effector(&blob).unwrap();
        assert_eq!(e.signed_minimums, [0.5, 0.0, 0.0, -1.0]);
        // 今の読み方（負の数は大きな正の数になり 1 に丸まる）は変えない
        assert_eq!(e.minimums, [0.5, 0.0, 0.0, 1.0]);
        assert_eq!(e.trailing, 0);
        // 範囲を超える値は丸める
        blob[24..28].copy_from_slice(&(-250i32).to_be_bytes());
        assert_eq!(parse_effector(&blob).unwrap().signed_minimums[3], -1.0);
        // 曲線の後ろに残ったバイトを数える
        let mut longer = effector(44, 0x10, 0, &[&[(0.0, 0.0), (1.0, 1.0)]]);
        longer.extend_from_slice(&[0; 44]);
        assert_eq!(parse_effector(&longer).unwrap().trailing, 44);
    }

    #[test]
    fn effector_stops_at_what_it_cannot_read_and_never_panics() {
        let pts: &[(f64, f64)] = &[(0.0, 0.0), (1.0, 1.0)];
        let blob = effector(44, 0x10, 0, &[pts]);
        assert!(parse_effector(&[]).is_none());
        assert!(parse_effector(&blob[..10]).is_none());
        // 曲線の途中で切れても、読めた所まで
        for len in 0..blob.len() {
            let _ = parse_effector(&blob[..len]);
        }
        let cut = parse_effector(&blob[..blob.len() - 5]).unwrap();
        assert!(cut.curves.is_empty());
        // 点の数が巨大・NaN の点
        let mut huge = blob.clone();
        huge[44 + 4..44 + 8].copy_from_slice(&u32::MAX.to_be_bytes());
        assert!(parse_effector(&huge).unwrap().curves.is_empty());
        let mut nan = blob.clone();
        nan[44 + 12..44 + 20].copy_from_slice(&f64::NAN.to_be_bytes());
        assert!(parse_effector(&nan).unwrap().curves.is_empty());
        // ヘッダーの長さが範囲外
        let mut bad = blob.clone();
        bad[..4].copy_from_slice(&7u32.to_be_bytes());
        assert!(parse_effector(&bad).is_none());
        bad[..4].copy_from_slice(&u32::MAX.to_be_bytes());
        assert!(parse_effector(&bad).is_none());
    }

    #[test]
    fn refs_read_each_item_with_its_strings() {
        let blob = refs(&[
            ["C:\\a\\tip1.png", "cat/uuid-1", "tip1"],
            ["tip2.png", "cat/uuid-2", "tip2"],
        ]);
        let r = parse_refs(&blob);
        assert!(r.complete);
        assert_eq!(r.items.len(), 2);
        assert_eq!(r.items[0].names, ["C:\\a\\tip1.png", "cat/uuid-1", "tip1"]);
        assert_eq!(r.items[1].names[2], "tip2");
    }

    #[test]
    fn refs_never_panic_and_report_what_was_read() {
        let blob = refs(&[["a", "b", "c"]]);
        for len in 0..blob.len() {
            let r = parse_refs(&blob[..len]);
            assert!(r.items.len() <= 1);
        }
        let mut huge = blob.clone();
        huge[4..8].copy_from_slice(&u32::MAX.to_be_bytes());
        let r = parse_refs(&huge);
        assert!(!r.complete && r.items.is_empty());
        let mut long = blob.clone();
        long[12..16].copy_from_slice(&u32::MAX.to_be_bytes());
        assert!(!parse_refs(&long).complete);
        assert!(!parse_refs(&[]).complete);
    }
}

mod brushes_sut_db {
    use pigmentra_io::brushes::sut::db::*;
    #[allow(unused_imports)]
    use {
        pigmentra_io::brushes::error::Fault,
        pigmentra_io::brushes::short_text,
        pigmentra_io::brushes::sut::{c2f, material},
        rusqlite::config::DbConfig,
        rusqlite::limits::Limit,
        rusqlite::types::ValueRef,
        rusqlite::{Connection, Statement},
        std::collections::HashMap,
        std::sync::atomic::{AtomicU32, AtomicU64, Ordering},
        std::sync::Arc,
        std::time::{Duration, Instant},
    };

    /// `Variant` に番号だけの行が `rows` 個ある（番号の列に索引は無いので、引くたびに全部を見る）データベースの中身。
    fn scan_file(rows: u32) -> Vec<u8> {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(&format!(
            "CREATE TABLE Variant (VariantID INTEGER, BrushSize REAL);
             WITH RECURSIVE c(x) AS (SELECT 1 UNION ALL SELECT x + 1 FROM c WHERE x < {rows})
             INSERT INTO Variant SELECT x, 10 FROM c;"
        ))
        .unwrap();
        conn.serialize("main").unwrap().to_vec()
    }

    fn open(rows: u32, limits: Limits) -> Database {
        Database::open_with(&scan_file(rows), limits).unwrap()
    }

    #[test]
    fn a_scan_that_runs_past_the_instruction_limit_is_refused_as_a_limit() {
        // 2 万行の全件の走査は 6 万命令（確かめる単位で 6 回）。上限 3 回では、引いている途中で打ち切られる
        let db = open(
            20_000,
            Limits {
                calls: 3,
                time: Duration::from_secs(3600),
            },
        );
        let mut variants = db.variants(&["brushsize"]).unwrap().unwrap();
        assert_eq!(variants.get(999_999).err(), Some(Fault::SutLimits));
        // 上限の範囲なら引ける
        let db = open(
            20_000,
            Limits {
                calls: 1000,
                time: Duration::from_secs(3600),
            },
        );
        let mut variants = db.variants(&["brushsize"]).unwrap().unwrap();
        assert!(variants.get(19_999).unwrap().is_some());
    }

    #[test]
    fn the_instruction_limit_is_a_total_over_all_queries() {
        // 1 回の走査は 6 回ぶん。上限 20 回なら、最初の数回は引けて、積み重なって打ち切られる
        let db = open(
            20_000,
            Limits {
                calls: 20,
                time: Duration::from_secs(3600),
            },
        );
        let mut variants = db.variants(&["brushsize"]).unwrap().unwrap();
        assert!(
            variants.get(999_999).unwrap().is_none(),
            "1 回ぶんは上限の中"
        );
        let mut outcome = Ok(None);
        for _ in 0..10 {
            outcome = variants.get(999_999);
            if outcome.is_err() {
                break;
            }
        }
        assert_eq!(outcome.err(), Some(Fault::SutLimits));
    }

    #[test]
    fn a_scan_that_runs_past_the_time_limit_is_refused_as_a_limit() {
        let db = open(
            20_000,
            Limits {
                calls: u32::MAX,
                time: Duration::ZERO,
            },
        );
        let mut variants = db.variants(&["brushsize"]).unwrap().unwrap();
        assert_eq!(variants.get(999_999).err(), Some(Fault::SutLimits));
    }

    #[test]
    fn time_spent_outside_the_database_does_not_count() {
        // 開いてから SQL の外で時間が過ぎても（PNG の復号など）、そのあとの問い合わせは時間の上限に数えない
        let db = open(
            20_000,
            Limits {
                calls: u32::MAX,
                time: Duration::from_millis(300),
            },
        );
        let mut variants = db.variants(&["brushsize"]).unwrap().unwrap();
        std::thread::sleep(Duration::from_millis(600));
        assert!(variants.get(19_999).unwrap().is_some());
        std::thread::sleep(Duration::from_millis(600));
        assert!(variants.get(1).unwrap().is_some());
    }

    #[test]
    fn load_extension_is_refused_from_sql() {
        // SQLite 本体には拡張を読む機能が入っているが、有効化の関数を呼ばないので SQL からは使えない
        let db = open(10, Limits::default());
        let error = db
            .conn
            .query_row("SELECT load_extension('/nonexistent/extension')", [], |r| {
                r.get::<_, i64>(0)
            })
            .unwrap_err();
        assert!(
            error.to_string().contains("not authorized"),
            "拡張を開こうとしている: {error}"
        );
        // 引数が 2 つの形も同じ
        assert!(db
            .conn
            .query_row(
                "SELECT load_extension('/nonexistent/extension', 'entry')",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap_err()
            .to_string()
            .contains("not authorized"));
    }
}

mod brushes_sut_material {
    use crate::brushes_sut_tar_build::tar;
    use pigmentra_io::brushes::sut::material::*;
    #[allow(unused_imports)]
    use pigmentra_io::brushes::sut::{c2f, tar};

    fn work() -> c2f::Work {
        c2f::Work::new()
    }

    fn png(tag: u8, size: usize) -> Vec<u8> {
        let mut v = PNG_SIGNATURE.to_vec();
        v.extend(std::iter::repeat_n(tag, size));
        v.extend_from_slice(b"\0\0\0\0IEND\xAE\x42\x60\x82");
        v
    }

    #[test]
    fn the_thumbnail_is_the_preview_and_a_full_size_png_wins_over_it() {
        let thumb = png(1, 10);
        let blob = tar(&[
            ("thumbnail/thumbnail.png", &thumb),
            ("x.layer", b"not a png"),
        ]);
        let image = extract(&blob, &work()).unwrap();
        assert!(image.preview);
        assert_eq!(image.png, thumb);
        let big = png(2, 40);
        let blob = tar(&[("thumbnail/thumbnail.png", &thumb), ("tip.png", &big)]);
        let image = extract(&blob, &work()).unwrap();
        assert!(!image.preview);
        assert_eq!(image.png, big);
    }

    #[test]
    fn a_known_placeholder_preview_is_not_taken_and_the_proprietary_image_is_reported() {
        let thumb = png(4, 10);
        let blob = tar(&[
            ("thumbnail/thumbnail.png", &thumb),
            ("data/material.layer", b"\x89C2F\r\n\x1a\nbody"),
        ]);
        let hash = pigmentra_io::hash(&thumb);
        assert!(
            extract_with(&blob, &[hash.as_str()], &work()).is_none(),
            "汎用の絵は筆先にしない"
        );
        assert!(
            extract_with(&blob, &[], &work()).is_some(),
            "知らない絵はこれまでどおりプレビューとして使う"
        );
        assert!(has_proprietary_image(&blob));
        assert!(!has_proprietary_image(&tar(&[(
            "thumbnail/thumbnail.png",
            &thumb
        )])));
        assert!(!has_proprietary_image(&thumb), "tar でないものは数えない");
    }

    #[test]
    fn a_plain_png_or_an_embedded_one_is_taken_and_anything_else_is_not() {
        let p = png(3, 5);
        assert!(!extract(&p, &work()).unwrap().preview);
        let mut wrapped = b"C2FHEADER....".to_vec();
        wrapped.extend_from_slice(&p);
        wrapped.extend_from_slice(b"trailing bytes");
        let image = extract(&wrapped, &work()).unwrap();
        assert!(image.preview);
        assert_eq!(image.png, p);
        assert!(extract(b"nothing here", &work()).is_none());
        assert!(extract(&[], &work()).is_none());
        // 画像かどうかは取り出しでは確かめない（先頭が署名なら渡し、読めるかは復号が決める）。埋め込みは IEND まで揃っているものだけ
        assert!(extract(PNG_SIGNATURE, &work()).is_some());
        let mut truncated = b"xx".to_vec();
        truncated.extend_from_slice(PNG_SIGNATURE);
        truncated.extend_from_slice(b"no end chunk");
        assert!(extract(&truncated, &work()).is_none());
    }
}

mod brushes_sut_material_kind_tests {
    use crate::brushes_sut_tar_build::tar;
    use pigmentra_io::brushes::sut::material::*;
    #[allow(unused_imports)]
    use pigmentra_io::brushes::sut::{c2f, tar};

    fn xml(tags: &[&str]) -> Vec<u8> {
        let data: String = tags.iter().map(|t| format!("<data>{t}</data>")).collect();
        format!("<infolist><info><datalist key=\"systemtag\">{data}</datalist><datalist key=\"scaling\"><data>BrushPattern</data></datalist></info></infolist>").into_bytes()
    }

    #[test]
    fn the_kind_comes_from_the_system_tags_only() {
        let of = |tags: &[&str]| kind(&tar(&[("icedata/layerData.xml", &xml(tags))]));
        assert_eq!(of(&["Resizable", "BrushPattern"]), Some(Kind::Tip));
        assert_eq!(of(&["PaperTexture"]), Some(Kind::Texture));
        assert_eq!(of(&["Resizable"]), Some(Kind::Other));
        assert_eq!(of(&["BrushPattern", "PaperTexture"]), Some(Kind::Other));
        // 別の datalist の中の BrushPattern は数えない
        assert_eq!(of(&[]), Some(Kind::Other));
        // layerData.xml が無い・systemtag が無い・tar でない
        assert_eq!(kind(&tar(&[("x.txt", b"x")])), None);
        let no_tag = tar(&[("icedata/layerData.xml", b"<infolist/>")]);
        assert_eq!(kind(&no_tag), None);
        assert_eq!(kind(b"not a tar"), None);
    }
}

mod brushes_sut_tar {
    use crate::brushes_sut_tar_build::*;
    use pigmentra_io::brushes::sut::tar::*;

    #[test]
    fn reads_regular_files_and_stops_at_the_end_blocks() {
        let data = tar(&[("thumbnail/thumbnail.png", b"abc"), ("b.txt", &[7u8; 600])]);
        assert!(looks_like_tar(&data));
        let e = entries(&data);
        assert_eq!(e.len(), 2);
        assert_eq!(e[0].name, "thumbnail/thumbnail.png");
        assert_eq!(e[0].data, b"abc");
        assert_eq!(e[1].data.len(), 600);
    }

    #[test]
    fn a_size_that_does_not_fit_or_a_bad_checksum_stops_the_reading_without_panicking() {
        let mut data = tar(&[("a", b"xyz"), ("b", b"123")]);
        // 2 つ目の大きさを巨大にする（検査の合計が合わなくなるので、2 つ目で止まる）
        data[512 + 512 + 124] = b'7';
        assert_eq!(entries(&data).len(), 1);
        // 1 つ目の大きさが残りより大きい（合計は直す）
        let mut h = header("a", 3, b'0');
        h[124..135].copy_from_slice(b"77777777777");
        for b in &mut h[148..156] {
            *b = b' ';
        }
        let sum: u32 = h.iter().map(|&b| b as u32).sum();
        h[148..155].copy_from_slice(format!("{sum:06o}\0").as_bytes());
        let mut broken = h.to_vec();
        broken.extend_from_slice(b"xyz");
        assert!(entries(&broken).is_empty());
        for len in 0..data.len() {
            let _ = entries(&data[..len]);
        }
        assert!(entries(&[]).is_empty());
        assert!(!looks_like_tar(&[0u8; 512]));
    }

    #[test]
    fn a_long_name_entry_names_the_next_file() {
        let name = "x".repeat(150);
        let mut data = Vec::new();
        data.extend_from_slice(&header("././@LongLink", name.len() + 1, b'L'));
        let mut body = name.as_bytes().to_vec();
        body.push(0);
        data.extend_from_slice(&body);
        data.resize(data.len().div_ceil(512) * 512, 0);
        data.extend_from_slice(&header("short", 2, b'0'));
        data.extend_from_slice(b"ok");
        data.resize(data.len().div_ceil(512) * 512, 0);
        data.extend_from_slice(&[0u8; 1024]);
        let e = entries(&data);
        assert_eq!(e.len(), 1);
        assert_eq!(e[0].name, name);
        assert_eq!(e[0].data, b"ok");
    }
}

mod brushes_sut {
    use pigmentra_io::brushes::sut::*;
    #[allow(unused_imports)]
    use {
        pigmentra_core::brush::{
            Input, Item, PostCorrection, StabilizerSpeed, TaperTargets, MAX_POST_STRENGTH,
            MAX_STROKE_ASSIST, MAX_SWEEP,
        },
        pigmentra_core::brush::{MAX_WATER_EDGE_BLUR, MAX_WATER_EDGE_WIDTH, MIN_WATER_EDGE_WIDTH},
        pigmentra_core::curve::{Curve, CurvePoint},
        pigmentra_core::{
            AntiAlias, Brush, BrushTip, FlipRule, Influence, Influences, InputResponse, InputUse,
            PaperTexture, TipSelection, WaterEdge,
        },
        pigmentra_io::brushes::error::{BrushImportError, Fault},
        pigmentra_io::brushes::notes::{
            Source, SutInput, SutMapped, SutNote, SutTarget, Unrepresented,
        },
        pigmentra_io::brushes::png_tip::{self, Tone},
        pigmentra_io::brushes::reader::Budget,
        pigmentra_io::brushes::sut::blob::{parse_effector, parse_refs, Effector, Refs},
        pigmentra_io::brushes::sut::db::{Cell, Database, Material, Row, Variants},
        pigmentra_io::brushes::sut::material::Kind,
        pigmentra_io::brushes::{short_text, ImportedBrush, ImportedSet, SkipReason, SkippedBrush},
        std::collections::{HashMap, HashSet},
        std::sync::Arc,
    };

    #[test]
    fn real_ratios_are_percent_when_above_one_and_integers_are_always_percent() {
        assert_eq!(ratio(100.0), 100.0 / 100.0);
        assert_eq!(ratio(25.0), 0.25);
        assert_eq!(ratio(0.5), 0.5);
        assert_eq!(ratio(1.0), 1.0);
        assert_eq!(ratio(400.0), 4.0);
        let row = Row::default()
            .with("realone", Cell::Real(1.0))
            .with("intone", Cell::Int(1))
            .with("realhalf", Cell::Real(0.5))
            .with("intfull", Cell::Int(100))
            .with("text", Cell::Text("x".into()));
        // 実物の .sut の整数の列（硬さ 1 は 1%）。実数の 1 は割合の 1
        assert_eq!(percent(&row, &["intone"]), Some(0.01));
        assert_eq!(percent(&row, &["realone"]), Some(1.0));
        assert_eq!(percent(&row, &["realhalf"]), Some(0.5));
        assert_eq!(percent(&row, &["intfull"]), Some(1.0));
        assert_eq!(percent(&row, &["text", "missing"]), None);
        assert_eq!(
            percent(&row, &["missing", "intone"]),
            Some(0.01),
            "先に書いた名前の、読める列"
        );
    }

    #[test]
    fn curves_become_valid_core_curves() {
        let straight = |p: &[(f64, f64)]| {
            let (points, simplified) = curve_points(p);
            assert!(!simplified);
            points
        };
        // 端が 0 と 1 でなければ足す・近い端は寄せる・近すぎる点は落とす・並べ替える
        let p = straight(&[(0.5, 0.9), (0.0, 0.0), (1.0, 1.0), (0.505, 0.2)]);
        assert_eq!(p.len(), 3);
        assert!(Curve::new(p).is_ok());
        let p = straight(&[(0.3, 0.2), (0.7, 0.8)]);
        assert_eq!((p[0].x, p[0].y, p[3].x, p[3].y), (0.0, 0.2, 1.0, 0.8));
        assert!(Curve::new(p).is_ok());
        let p = straight(&[(0.01, 0.1), (0.995, 0.9)]);
        assert_eq!((p[0].x, p[1].x), (0.0, 1.0));
        // 範囲外の値は収める
        let p = straight(&[(-1.0, -2.0), (2.0, 3.0)]);
        assert_eq!((p[0].x, p[0].y, p[1].x, p[1].y), (0.0, 0.0, 1.0, 1.0));
        // 点が 1 つ・有限でない点は直線（空）
        assert!(curve_points(&[(0.5, 0.5)]).0.is_empty());
        assert!(curve_points(&[(f64::NAN, 0.5), (0.5, f64::INFINITY)])
            .0
            .is_empty());
        assert!(curve_points(&[]).0.is_empty());
        // 16 を超えたら 16 点に取り直す
        let many: Vec<(f64, f64)> = (0..40)
            .map(|i| (i as f64 / 39.0, (i as f64 / 39.0).powi(2)))
            .collect();
        let (points, simplified) = curve_points(&many);
        assert!(simplified);
        assert_eq!(points.len(), 16);
        assert!(Curve::new(points).is_ok());
    }

    #[test]
    fn any_curve_a_file_can_hold_becomes_a_valid_response_or_a_straight_line() {
        let mut state = 0x9E37_79B9_7F4A_7C15u64;
        let mut next = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        let special = [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            -1.0,
            0.0,
            1.0,
            2.0,
            1e-9,
            0.019_999,
            0.02,
            0.98,
            0.999_999,
            1e300,
        ];
        let mut straight = 0;
        for round in 0..30_000 {
            let n = (next() % 70) as usize;
            let mut pick = || {
                let r = next();
                if r % 5 == 0 {
                    special[(r / 5) as usize % special.len()]
                } else {
                    (r % 10_000) as f64 / 10_000.0
                }
            };
            let pts: Vec<(f64, f64)> = (0..n).map(|_| (pick(), pick())).collect();
            let (points, _) = curve_points(&pts);
            if points.is_empty() {
                straight += 1;
            }
            let response = InputResponse::new((next() % 101) as f64 / 100.0, points);
            assert!(response.is_ok(), "round {round}: {pts:?}");
        }
        assert!(straight > 0, "点が足りない・有限でない場合も通る");
    }

    #[test]
    fn material_keys_ignore_places_and_extensions() {
        assert_eq!(key("C:\\Mats\\Tip_One.PNG"), "tip_one");
        assert_eq!(key("cat/uuid-1234"), "uuid-1234");
        assert_eq!(key("noext"), "noext");
        assert_eq!(key("a.b.c"), "a.b");
        assert_eq!(key(".hidden"), ".hidden");
        assert!(same_material("x/tip_one.png", "TIP_ONE"));
        assert!(!same_material("tip_one", "tip_two"));
        // 長い印（8 文字以上）は、片方がもう片方を含めば同じ素材とみなす。場所の途中の名前では当てない
        assert!(same_material("{12345678-aaaa}", "x/{12345678-aaaa}-v2.png"));
        assert!(!same_material(
            "c:/users/me/tip_a.png",
            "c:/users/me/tip_b.png"
        ));
    }

    fn item(names: &[&str]) -> blob::RefItem {
        blob::RefItem {
            names: names.iter().map(|s| s.to_string()).collect(),
        }
    }

    fn material(order: i64, texts: &[&str]) -> Material {
        Material {
            order,
            texts: texts.iter().map(|s| s.to_string()).collect(),
            image: None,
            proprietary: false,
            kind: None,
        }
    }

    fn refs_of(items: Vec<blob::RefItem>) -> Refs {
        Refs {
            items,
            complete: true,
        }
    }

    #[test]
    fn references_match_by_name_and_the_order_is_used_only_when_the_counts_agree() {
        let materials = [
            material(1, &["{aaaa-1111-bbbb}"]),
            material(2, &["C:\\x\\tip_two.png"]),
        ];
        let refs = refs_of(vec![
            item(&["", "cat/tip_two", "x"]),
            item(&["", "{AAAA-1111-BBBB}", ""]),
        ]);
        assert_eq!(
            resolve(&refs, &materials, false).picks,
            [Some((1, false)), Some((0, false))],
            "名前で当たる（順序は参照の順）"
        );
        // 当たらない: 並びで決めてよく、残りの素材と参照がちょうど同数のときだけ先頭から（推定）
        let one = [material(1, &["zzz-only"])];
        let unknown = refs_of(vec![item(&["nothing-known"])]);
        assert_eq!(resolve(&unknown, &one, true).picks, [Some((0, true))]);
        assert_eq!(resolve(&unknown, &one, false).picks, [None]);
        let incomplete = Refs {
            items: vec![item(&["nothing-known"])],
            complete: false,
        };
        assert_eq!(resolve(&incomplete, &one, true).picks, [None]);
        // 素材が参照より多い（ほかの設定の素材が混ざりうる）: 先頭の素材を当てずっぽうで使わない
        assert_eq!(resolve(&unknown, &materials, true).picks, [None]);
        // 一部だけ当たるとき、当たらなかった参照は、当たった素材を除いた素材を並びで当てる（残りと同数のとき）
        let mixed = refs_of(vec![item(&["nothing-known"]), item(&["x/tip_two"])]);
        assert_eq!(
            resolve(&mixed, &materials, true).picks,
            [Some((0, true)), Some((1, false))]
        );
        let mixed = refs_of(vec![item(&["x/tip_two"]), item(&["nothing-known"])]);
        assert_eq!(
            resolve(&mixed, &materials, true).picks,
            [Some((1, false)), Some((0, true))],
            "当たった素材は 1 つ目、残りの 0 番を 2 つ目に"
        );
        assert_eq!(
            resolve(&mixed, &materials, false).picks,
            [Some((1, false)), None],
            "並びで決めてはいけないときは当たった分だけ。当たらなかった参照は詰めずに空のまま"
        );
        // 同じ素材を指す参照が重なると、残りの素材が参照より多くなる: 決めない
        let twice = refs_of(vec![
            item(&["x/tip_two"]),
            item(&["x/tip_two"]),
            item(&["nothing-known"]),
        ]);
        let three = [
            material(1, &["C:\\x\\tip_two.png"]),
            material(2, &["m-one"]),
            material(3, &["m-two"]),
        ];
        assert_eq!(
            resolve(&twice, &three, true).picks,
            [Some((0, false)), Some((0, false)), None]
        );
        // 一般的な名前・短い名前では当てない
        let generic = refs_of(vec![item(&["thumbnail", "ab"])]);
        assert_eq!(
            resolve(&generic, &[material(1, &["thumbnail", "ab"])], false).picks,
            [None]
        );
        // 素材が足りない
        let two = refs_of(vec![item(&["zzz1"]), item(&["zzz2"])]);
        assert_eq!(resolve(&two, &materials[..1], true).picks, [None, None]);
    }
}

mod composite_png {
    use pigmentra_io::composite_png::*;
    #[allow(unused_imports)]
    use {
        flate2::{write::ZlibEncoder, Compression},
        pigmentra_core::{Channel, Document},
        pigmentra_io::package::ParallelDeflate,
        pigmentra_io::{check_budget, Result},
        rayon::prelude::*,
        std::io::Write,
    };

    /// 1 行ずつフィルターを選んで、1 行ずつ圧縮の流れへ書く形（帯に分けて並べる前の形）。
    fn one_row_at_a_time(rgba: &[u8], width: u32, height: u32) -> Vec<u8> {
        let (stride, h) = (width as usize * 4, height as usize);
        let mut compressed = ZlibEncoder::new(Vec::new(), Compression::default());
        let (mut row, mut best) = (vec![0; stride + 1], vec![0; stride + 1]);
        for y in (0..h).rev() {
            filter_row(rgba, h, stride, y, &mut row, &mut best);
            compressed.write_all(&best).unwrap();
        }
        compressed.finish().unwrap()
    }

    /// 雑音・横と縦のグラデーション・一様・透明の帯を混ぜた絵（5 つのフィルターがどれも選ばれる）。
    fn picture(width: u32, height: u32) -> Vec<u8> {
        let mut seed = 0x1234_5678_9abc_def0u64;
        let mut out = Vec::with_capacity((width * height * 4) as usize);
        for y in 0..height {
            for x in 0..width {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                let p = match (y / 40) % 5 {
                    0 => [
                        seed as u8,
                        (seed >> 8) as u8,
                        (seed >> 16) as u8,
                        (seed >> 24) as u8,
                    ],
                    1 => [x as u8, (x / 2) as u8, 200, 255],
                    2 => [(y * 3) as u8, 90, (x ^ y) as u8, 255],
                    3 => [17, 34, 51, 128],
                    _ => [0, 0, 0, 0],
                };
                out.extend(p);
            }
        }
        out
    }

    /// 帯に分けて並べても、1 行ずつの形と圧縮したバイトまで同じ（帯の境目をまたぐ大きさ・1 帯に収まる大きさ・1 行・1 画素、スレッド 1・4）。
    #[test]
    fn banded_parallel_filtering_writes_the_same_bytes() {
        for threads in [1, 4] {
            let pool = rayon::ThreadPoolBuilder::new()
                .num_threads(threads)
                .build()
                .unwrap();
            for (w, h) in [(700, 900), (300, 200), (513, 1), (1, 1)] {
                let rgba = picture(w, h);
                let png = pool.install(|| encode(&rgba, w, h)).unwrap();
                let expected = one_row_at_a_time(&rgba, w, h);
                assert!(idat(&png) == expected, "{w}×{h} スレッド {threads}");
            }
        }
    }

    /// IDAT の中身をつないだもの。
    fn idat(png: &[u8]) -> Vec<u8> {
        let mut idat = Vec::new();
        let mut at = 8;
        while at < png.len() {
            let n = u32::from_be_bytes(png[at..at + 4].try_into().unwrap()) as usize;
            if &png[at + 4..at + 8] == b"IDAT" {
                idat.extend_from_slice(&png[at + 8..at + 8 + n]);
            }
            at += 12 + n;
        }
        idat
    }

    fn pool(threads: usize) -> rayon::ThreadPool {
        rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .unwrap()
    }

    /// zlib の流れを戻す（読み手は Adler-32 も確かめる）。
    fn inflate(zlib: &[u8]) -> Vec<u8> {
        let mut back = Vec::new();
        std::io::Read::read_to_end(&mut flate2::read::ZlibDecoder::new(zlib), &mut back).unwrap();
        back
    }

    /// png で復号した寸法と画素（上の行から）。
    fn decode_png(bytes: &[u8]) -> (u32, u32, Vec<u8>) {
        let mut r = png::Decoder::new(std::io::Cursor::new(bytes))
            .read_info()
            .unwrap();
        let (w, h) = (r.info().width, r.info().height);
        assert_eq!(r.info().color_type, png::ColorType::Rgba);
        let mut out = vec![0; w as usize * h as usize * 4];
        r.next_frame(&mut out).unwrap();
        r.finish().unwrap();
        (w, h, out)
    }

    /// Adler-32 が RFC 1950 の値（Wikipedia の例）で、区間に分けて合わせた値が全体の値と同じ。
    #[test]
    fn adler32_matches_and_combines() {
        assert_eq!(adler32(b"Wikipedia"), 0x11E6_0398);
        assert_eq!(adler32(b""), 1);
        let data: Vec<u8> = (0..200_000u32)
            .map(|i| (i.wrapping_mul(2_654_435_761) >> 24) as u8)
            .collect();
        for cut in [0, 1, 5551, 5552, 65521, 65522, 100_000, data.len()] {
            let (a, b) = data.split_at(cut);
            let joined = adler32_combine(adler32(a), adler32(b), b.len() as u64);
            assert_eq!(joined, adler32(&data), "{cut}");
        }
        // 0xff ばかりの長い列（和が法を何度も回る）
        let ff = vec![0xffu8; 3 * 65521 + 17];
        let (a, b) = ff.split_at(70_000);
        assert_eq!(
            adler32_combine(adler32(a), adler32(b), b.len() as u64),
            adler32(&ff)
        );
    }

    /// かたまりの境目（1 行 1 バイトの流れで、ちょうど 1 MiB・1 MiB+1・2 MiB−1・ためる束の境目をまたぐ長さ。行が長い流れで、行がかたまりと
    /// 束の境目をまたぐ）で、元に戻り
    /// （Adler-32 も合う）、スレッドの数（1・4・8）に依らず同じバイト。
    #[test]
    fn block_streams_inflate_back_and_do_not_depend_on_threads() {
        const MIB: usize = 1 << 20;
        // 1 MiB を超える周期の模様と、ところどころの雑音
        let data: Vec<u8> = (0..18 * MIB + 3)
            .map(|i| ((i * 7 / 3) % 251) as u8 ^ if i % 4099 == 0 { 0x5a } else { 0 })
            .collect();
        for (line, rows) in [
            (1, MIB),
            (1, MIB + 1),
            (1, 2 * MIB - 1),
            (1, 9 * MIB + 5),
            (1, 18 * MIB + 3),
            (4081, 257),
            (3000, 6000),
        ] {
            let len = line * rows;
            let packed: Vec<Vec<u8>> = [1, 4, 8]
                .iter()
                .map(|&threads| {
                    pool(threads)
                        .install(|| {
                            zlib_in_blocks(rows, line, |first, out| {
                                out.copy_from_slice(&data[first * line..first * line + out.len()])
                            })
                        })
                        .unwrap()
                })
                .collect();
            assert!(packed.iter().all(|p| *p == packed[0]), "{line}×{rows}");
            assert!(inflate(&packed[0]) == data[..len], "{line}×{rows}");
            // 前のかたまりの終わりを辞書にしているので、模様は縮んだまま
            assert!(
                packed[0].len() < len / 4,
                "{line}×{rows}: {}",
                packed[0].len()
            );
        }
    }

    /// 書き出しの PNG は、png で復号すると元の画素（上下は PNG の向き）。フィルターした流れ（(4·幅+1)·高さ バイト）が 1 MiB 以下の絵は
    /// 文書の中の PNG とバイトまで同じ。1 MiB を超える絵は、境目（1 MiB−1・1 MiB+1 ちょうどの縦長と横長・1 MiB+241）・行がかたまりの
    /// 境目をまたぐ・束をまたぐ絵で、スレッドの数（1・4・8）に依らず同じバイト。1 行が奇数バイトなので、ちょうど 1 MiB の絵は作れない。
    #[test]
    fn exported_png_decodes_to_the_same_pixels() {
        for (w, h) in [
            (256, 1023),  // 1 MiB−1（かたまり 1 つ）
            (4, 61_681),  // 1 MiB+1（縦長）
            (15_420, 17), // 1 MiB+1（横長）
            (1020, 257),  // 1 MiB+241
            (700, 900),
            (1500, 1500),
            (1, 1),
        ] {
            let rgba = picture(w, h);
            let one = encode(&rgba, w, h).unwrap();
            let outs: Vec<Vec<u8>> = [1, 4, 8]
                .iter()
                .map(|&threads| {
                    pool(threads)
                        .install(|| encode_export(&rgba, w, h))
                        .unwrap()
                })
                .collect();
            assert!(outs.iter().all(|o| *o == outs[0]), "{w}×{h}");
            let small = (w as usize * 4 + 1) * h as usize <= 1 << 20;
            assert_eq!(outs[0] == one, small, "{w}×{h}");
            let stride = w as usize * 4;
            let top_down: Vec<u8> = rgba.chunks(stride).rev().flatten().copied().collect();
            for png in [&one, &outs[0]] {
                let (pw, ph, pixels) = decode_png(png);
                assert_eq!((pw, ph), (w, h));
                assert!(pixels == top_down, "{w}×{h}");
            }
        }
    }
}

mod core_bridge {
    #[allow(unused_imports)]
    use {
        pigmentra_core::curve::{Curve, CurvePoint},
        pigmentra_core::fill_image::{Placement, Projection, ProjectionMode, Wrap},
        pigmentra_core::fill_points::{GradientPoint, PointGradient, PointSpace},
        pigmentra_core::generator::{
            self, anchor, ColorStop, LuminanceCorrection, MapKind, MixMode, OpacityStop, Ramp,
        },
        pigmentra_core::glam::{DVec2, DVec3},
        pigmentra_core::mesh_maps::{IdColorAssignments, MeshOverlapPriority, MeshOverlapRule},
        pigmentra_core::paths,
        pigmentra_core::text::{TextAlign, TextFont, TextSettings},
        pigmentra_core::{
            AdjustmentSettings, AdjustmentType, AnchorId, AnchorPlacement, AntiAlias, BalanceRange,
            BlendMode, BrightnessContrast, BrushSettings, Channel, ChannelBlend, ChannelInfo,
            ChannelKind, ColorAdjust, ColorBalance, ColorSpace, Document, EffectSettings,
            FilterEffect, FilterId, FilterSpec, FilterTarget, GradientMap, HeightEdgeMode, ImageId,
            LayerId, LayerKind, LayerLocks, LayerPath, LayerSetId, LayerSetInfo, NormalSettings,
            NormalYDirection, Posterize, Rgba8, Ruler, RulerId, RulerKind, RulerPlace, RulerScope,
            Threshold, TileCoord, ToneChannel, ToneCurves,
        },
        pigmentra_io::native::{
            ADJUST_VERSION, ANTI_ALIAS_VERSION, BAKE_PRIORITY_VERSION, EFFECTS_VERSION,
            LAYER_SETS_VERSION, MANUAL_ID_COLORS_VERSION, MIXING_VERSION, PATHS_VERSION,
            POINT_GRADIENT_VERSION, PROCEDURAL_VERSION, RULERS_VERSION, SEAMS_VERSION,
            TEXT_VERSION, UNITY_NATIVE_VERSION, USER_CHANNELS_VERSION,
        },
        pigmentra_io::{
            check, check_budget, Error, NativeDocument, NativeValue as V, Result, Unwritable,
            MAX_ENTRY_BYTES,
        },
        std::collections::{BTreeMap, HashMap},
    };

    fn fixture(name: &str) -> NativeDocument {
        NativeDocument::read(
            &std::fs::read(format!(
                "{}/tests/fixtures/{name}.utpaint",
                env!("CARGO_MANIFEST_DIR")
            ))
            .unwrap(),
        )
        .unwrap()
    }

    #[test]
    fn pixel_budget_refuses_with_the_layer_and_tile_and_keeps_the_original() {
        let native = fixture("m2-masks");
        let whole = native.to_core().unwrap().allocated_bytes();
        assert!(whole > 4096, "{whole}");
        // 予算ちょうどなら通り、1 バイト足りなければ断る（画素もマスクも数える）
        assert!(native.to_core_within(Some(whole)).is_ok());
        for budget in [whole - 1, whole / 2, 1, 0] {
            let error = native.to_core_within(Some(budget)).err().unwrap();
            // 壊れたファイルではなく予算超過として返す（画面が言い分ける）
            assert!(matches!(error, Error::Budget(_)), "{error:?}");
            let message = error.to_string();
            assert!(message.contains("layers["), "{message}");
            assert!(message.contains("予算"), "{message}");
        }
        assert_eq!(
            NativeDocument::read(&native.to_bytes()).unwrap().to_bytes(),
            native.to_bytes()
        );
    }

    #[test]
    fn fill_and_group_layers_cost_no_pixels() {
        // 1 画素の文書は、ラスターの 1 タイル（8×8×4 バイト）だけが画素。塗りつぶし・グループは予算に数えない
        let native = fixture("m2-tiny");
        assert_eq!(native.to_core().unwrap().allocated_bytes(), 256);
        assert!(native.to_core_within(Some(256)).is_ok());
        assert!(native.to_core_within(Some(255)).is_err());
    }
}

mod export {
    use pigmentra_core::export::ExportScalar;
    use pigmentra_core::{Channel, TileCoord};
    use pigmentra_io::export::*;
    #[allow(unused_imports)]
    use {
        pigmentra_core::export::{
            build, should_write, ExportError as CalcError, ExportImage, ExportImageKind,
            ExportTemplate,
        },
        pigmentra_core::padding::{self, Reach},
        pigmentra_core::Document,
        std::collections::HashSet,
        std::fmt,
        std::fs::{self, File, OpenOptions},
        std::io::{BufReader, Write},
        std::path::{Path, PathBuf},
        std::sync::atomic::{AtomicBool, AtomicU64, Ordering},
    };

    // ───────── 名前 ─────────

    #[test]
    fn sanitize_replaces_unsafe_characters_and_trims() {
        assert_eq!(
            sanitize("  a/b\\c:d*e?f\"g<h>i|j\u{7}k  "),
            "a_b_c_d_e_f_g_h_i_j_k"
        );
        assert_eq!(sanitize("キャラ 衣装"), "キャラ 衣装");
        assert_eq!(sanitize("../x"), ".._x");
    }

    #[test]
    fn names_follow_the_unity_rule() {
        let albedo = ExportImage::of("Albedo", ExportImageKind::BaseColor);
        assert_eq!(file_name("Tex", None, &albedo).unwrap(), "Tex_Albedo.png");
        assert_eq!(
            file_name("Tex", Some("Body"), &albedo).unwrap(),
            "Tex_Body_Albedo.png"
        );
        assert_eq!(
            file_name("Tex", Some("a/b"), &albedo).unwrap(),
            "Tex_a_b_Albedo.png"
        );
        assert_eq!(
            file_name("Tex", Some(""), &albedo).unwrap(),
            "Tex__Albedo.png"
        );
        assert!(file_name("  ", None, &albedo).is_err());
        let bad = ExportImage::pack(
            "A/B",
            ExportScalar::Zero,
            ExportScalar::Zero,
            ExportScalar::Zero,
            ExportScalar::One,
        );
        assert!(file_name("Tex", None, &bad).is_err());
        let hidden = ExportImage::of(".x", ExportImageKind::Normal);
        assert!(file_name("Tex", None, &hidden).is_err());
        assert!(file_name(&"あ".repeat(100), None, &albedo).is_err()); // 300 バイトを超える
    }

    #[test]
    fn clashes_ignore_case() {
        assert_eq!(clashes(["a.png", "B.png", "b.PNG"]), vec!["b.PNG"]);
        assert!(clashes(["a.png", "b.png"]).is_empty());
    }

    // ───────── 書く ─────────

    struct Scratch(PathBuf);
    impl Scratch {
        fn new() -> Self {
            let p = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/io-export-tests")
                .join(format!(
                    "{}-{}",
                    std::process::id(),
                    NEXT.fetch_add(1, Ordering::Relaxed)
                ));
            fs::create_dir_all(&p).unwrap();
            Self(p)
        }
        fn out(&self) -> PathBuf {
            self.0.join("out")
        }
        /// フォルダの中のファイル名（並べた）。
        fn names(&self) -> Vec<String> {
            let Ok(entries) = fs::read_dir(self.out()) else {
                return Vec::new();
            };
            let mut names: Vec<String> = entries
                .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .collect();
            names.sort();
            names
        }
    }
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// 擬似乱数（試験の入力用）。
    fn lcg(state: &mut u64) -> u8 {
        *state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (*state >> 33) as u8
    }

    fn paint(doc: &mut Document, id: pigmentra_core::LayerId, channel: Channel, seed: u64) {
        let ts = doc.tile_size() as usize;
        let mut state = seed;
        doc.set_channel_enabled(id, channel, true).unwrap();
        for ty in 0..doc.height().div_ceil(ts as u32) {
            for tx in 0..doc.width().div_ceil(ts as u32) {
                let mut bytes: Vec<u8> = (0..ts * ts * 4).map(|_| lcg(&mut state)).collect();
                for (i, px) in bytes.chunks_exact_mut(4).enumerate() {
                    // キャンバスの外の余白は 0
                    if tx as usize * ts + i % ts >= doc.width() as usize
                        || ty as usize * ts + i / ts >= doc.height() as usize
                    {
                        px.fill(0);
                    }
                }
                doc.import_tile(id, channel, TileCoord::new(tx, ty), &bytes)
                    .unwrap();
            }
        }
    }

    /// 16 × 12 の文書: Color・Metallic・Roughness・Emission を塗る（Height・Normal・AO は無い）。
    fn document() -> Document {
        let mut doc = Document::with_tile_size(16, 12, 8).unwrap();
        let id = doc.add_layer("a").unwrap();
        paint(&mut doc, id, Channel::Color, 1);
        paint(&mut doc, id, Channel::Metallic, 2);
        paint(&mut doc, id, Channel::Roughness, 3);
        paint(&mut doc, id, Channel::Emission, 4);
        doc.clear_history().unwrap();
        doc
    }

    fn set_export<'a>(doc: &'a Document) -> SetExport<'a> {
        SetExport {
            stem: "Tex",
            set_name: None,
            document: doc,
            occlusion: None,
            padding: None,
            max_working_bytes: u64::MAX,
        }
    }

    /// 書いた PNG を読み戻す（下の行から）。
    fn read_png(path: &Path) -> (u32, u32, Vec<u8>) {
        let decoder = png::Decoder::new(BufReader::new(File::open(path).unwrap()));
        let mut reader = decoder.read_info().unwrap();
        let (w, h) = (reader.info().width, reader.info().height);
        let mut top_down = vec![0u8; w as usize * h as usize * 4];
        reader.next_frame(&mut top_down).unwrap();
        let stride = w as usize * 4;
        let mut bottom_up = Vec::with_capacity(top_down.len());
        for row in top_down.chunks_exact(stride).rev() {
            bottom_up.extend_from_slice(row);
        }
        (w, h, bottom_up)
    }

    fn standard() -> ExportTemplate {
        ExportTemplate::unity_standard()
    }

    #[test]
    fn written_pngs_read_back_to_the_built_images() {
        let s = Scratch::new();
        let doc = document();
        let template = standard();
        let report = write_template(
            &s.out(),
            &template,
            &set_export(&doc),
            &WriteOptions::default(),
        )
        .unwrap();
        let names: Vec<&str> = report
            .written
            .iter()
            .map(|w| w.file_name.as_str())
            .collect();
        assert_eq!(
            names,
            [
                "Tex_Albedo.png",
                "Tex_MetallicSmoothness.png",
                "Tex_Emission.png"
            ]
        );
        assert_eq!(report.skipped, ["Normal", "Height", "Occlusion"]);
        assert_eq!(report.padding, PaddingOutcome::NotRequested);
        assert_eq!(
            s.names(),
            [
                "Tex_Albedo.png",
                "Tex_Emission.png",
                "Tex_MetallicSmoothness.png"
            ]
        );
        for w in &report.written {
            let image = template.image(&w.suffix).unwrap();
            let (width, height, pixels) = read_png(&w.path);
            assert_eq!((width, height), (16, 12));
            assert_eq!(
                pixels,
                build(&doc, image, None, u64::MAX).unwrap(),
                "{}",
                w.file_name
            );
            assert!(!w.replaced);
            assert_eq!((w.width, w.height), (16, 12));
        }
        let albedo = &report.written[0];
        assert!(albedo.srgb && albedo.alpha_is_transparency && !albedo.normal_map);
        let packed = &report.written[1];
        assert!(!packed.srgb && !packed.alpha_is_transparency && !packed.normal_map);
        assert_eq!(packed.kind, ExportImageKind::Packed);
        let emission = &report.written[2];
        assert!(emission.srgb && !emission.alpha_is_transparency);
    }

    #[test]
    fn a_painted_normal_is_flagged_as_a_normal_map_and_ao_picks_more_images() {
        let s = Scratch::new();
        let mut doc = Document::with_tile_size(16, 12, 8).unwrap();
        let id = doc.add_layer("n").unwrap();
        paint(&mut doc, id, Channel::Normal, 9);
        doc.clear_history().unwrap();
        let occlusion: Vec<u8> = (0..16 * 12).map(|i| (i * 3) as u8).collect();
        let mut set = set_export(&doc);
        set.occlusion = Some(&occlusion);
        let hdrp = ExportTemplate::unity_hdrp();
        let report = write_template(&s.out(), &hdrp, &set, &WriteOptions::default()).unwrap();
        let names: Vec<&str> = report
            .written
            .iter()
            .map(|w| w.file_name.as_str())
            .collect();
        assert_eq!(
            names,
            ["Tex_BaseColor.png", "Tex_MaskMap.png", "Tex_Normal.png"]
        );
        let normal = report.written.last().unwrap();
        assert!(normal.normal_map && !normal.srgb);
        let (_, _, mask) = read_png(&report.written[1].path);
        assert_eq!(
            mask,
            build(
                &doc,
                hdrp.image("MaskMap").unwrap(),
                Some(&occlusion),
                u64::MAX
            )
            .unwrap()
        );
        assert_eq!(mask[1], occlusion[0], "G は焼いた AO");
    }

    #[test]
    fn padding_is_applied_between_build_and_write() {
        let s = Scratch::new();
        let doc = document();
        let mut coverage = vec![false; 16 * 12];
        for y in 3..7 {
            for x in 4..9 {
                coverage[y * 16 + x] = true;
            }
        }
        let template = standard();
        let mut set = set_export(&doc);
        set.padding = Some(PaddingSpec {
            coverage: &coverage,
            reach: Reach::Texels(2),
        });
        let report = write_template(&s.out(), &template, &set, &WriteOptions::default()).unwrap();
        assert_eq!(report.padding, PaddingOutcome::Applied);
        for w in &report.written {
            let image = template.image(&w.suffix).unwrap();
            let built = build(&doc, image, None, u64::MAX).unwrap();
            let want =
                padding::dilate(&built, 16, 12, &coverage, Reach::Texels(2), u64::MAX).unwrap();
            assert_ne!(want, built, "塗り広げで変わる画像のはず: {}", w.file_name);
            assert_eq!(read_png(&w.path).2, want, "{}", w.file_name);
        }
        // 覆いが空なら掛けない。大きさが違えば断る
        let empty = vec![false; 16 * 12];
        set.padding = Some(PaddingSpec {
            coverage: &empty,
            reach: Reach::Fill,
        });
        let s2 = Scratch::new();
        let report = write_template(&s2.out(), &template, &set, &WriteOptions::default()).unwrap();
        assert_eq!(report.padding, PaddingOutcome::NoCoverage);
        assert_eq!(
            read_png(&report.written[0].path).2,
            build(&doc, &template.images[0], None, u64::MAX).unwrap()
        );
        set.padding = Some(PaddingSpec {
            coverage: &empty[1..],
            reach: Reach::Fill,
        });
        let s3 = Scratch::new();
        assert!(matches!(
            write_template(&s3.out(), &template, &set, &WriteOptions::default()),
            Err(ExportError::Calc(CalcError::InvalidArgument(_)))
        ));
        assert!(s3.names().is_empty());
    }

    #[test]
    fn existing_files_are_refused_by_default_and_replaced_on_request() {
        let s = Scratch::new();
        let doc = document();
        let template = standard();
        fs::create_dir_all(s.out()).unwrap();
        let old = s.out().join("Tex_MetallicSmoothness.png");
        fs::write(&old, b"old").unwrap();
        let err = write_template(
            &s.out(),
            &template,
            &set_export(&doc),
            &WriteOptions::default(),
        )
        .unwrap_err();
        let ExportError::WouldReplace(paths) = err else {
            panic!("置き換えない設定のはず");
        };
        assert_eq!(paths, vec![old.clone()]);
        assert_eq!(fs::read(&old).unwrap(), b"old");
        assert_eq!(
            s.names(),
            ["Tex_MetallicSmoothness.png"],
            "断ったら何も作らない"
        );
        assert_eq!(
            existing_files(&s.out(), ["Tex_Albedo.png", "Tex_MetallicSmoothness.png"]),
            vec![old.clone()]
        );
        let options = WriteOptions {
            overwrite: Overwrite::Replace,
            cancel: None,
        };
        let report = write_template(&s.out(), &template, &set_export(&doc), &options).unwrap();
        let replaced: Vec<(&str, bool)> = report
            .written
            .iter()
            .map(|w| (w.suffix.as_str(), w.replaced))
            .collect();
        assert_eq!(
            replaced,
            [
                ("Albedo", false),
                ("MetallicSmoothness", true),
                ("Emission", false)
            ]
        );
        assert_eq!(read_png(&old).0, 16);
        assert_eq!(s.names().len(), 3, "一時ファイルは残らない");
    }

    #[test]
    fn nothing_to_write_creates_nothing() {
        let s = Scratch::new();
        let doc = Document::with_tile_size(16, 12, 8).unwrap();
        let report = write_template(
            &s.out(),
            &standard(),
            &set_export(&doc),
            &WriteOptions::default(),
        )
        .unwrap();
        assert!(report.written.is_empty());
        assert_eq!(report.skipped.len(), 6);
        assert!(!s.out().exists());
    }

    #[test]
    fn a_working_budget_refusal_writes_nothing() {
        let s = Scratch::new();
        let doc = document();
        let mut set = set_export(&doc);
        set.max_working_bytes = 100;
        let err =
            write_template(&s.out(), &standard(), &set, &WriteOptions::default()).unwrap_err();
        assert!(matches!(
            err,
            ExportError::Calc(CalcError::WorkingBudgetExceeded { .. })
        ));
        assert!(!s.out().exists(), "フォルダも作らない");
    }

    fn albedo() -> ExportImage {
        ExportImage::of("Albedo", ExportImageKind::BaseColor)
    }
    fn normal() -> ExportImage {
        ExportImage::of("Normal", ExportImageKind::Normal)
    }

    fn files<'a>(images: &'a [ExportImage], names: &[&str], w: u32, h: u32) -> Vec<ExportFile<'a>> {
        images
            .iter()
            .zip(names)
            .map(|(image, name)| ExportFile {
                name: (*name).to_string(),
                image,
                width: w,
                height: h,
            })
            .collect()
    }

    fn solid(w: u32, h: u32, v: u8) -> Vec<u8> {
        vec![v; w as usize * h as usize * 4]
    }

    #[test]
    fn name_and_size_problems_are_refused_before_anything_is_made() {
        let s = Scratch::new();
        let images = [albedo(), normal()];
        let mut made = 0;
        let mut produce = |_: usize| {
            made += 1;
            Ok(solid(2, 2, 1))
        };
        let run =
            |names: &[&str],
             w: u32,
             h: u32,
             produce: &mut dyn FnMut(usize) -> Result<Vec<u8>, ExportError>| {
                write_images_inner(
                    &s.out(),
                    &files(&images, names, w, h),
                    &WriteOptions::default(),
                    produce,
                    &mut |_, _| Ok(()),
                )
            };
        assert!(matches!(
            run(&["a.png", "A.PNG"], 2, 2, &mut produce),
            Err(ExportError::NameClash(_))
        ));
        assert!(matches!(
            run(&["a/b.png", "c.png"], 2, 2, &mut produce),
            Err(ExportError::InvalidName(_))
        ));
        assert!(matches!(
            run(&["", "c.png"], 2, 2, &mut produce),
            Err(ExportError::InvalidName(_))
        ));
        assert!(matches!(
            run(&["..", "c.png"], 2, 2, &mut produce),
            Err(ExportError::InvalidName(_))
        ));
        assert!(matches!(
            run(&["a.png", "b.png"], 0, 2, &mut produce),
            Err(ExportError::InvalidImage(_))
        ));
        assert!(matches!(
            run(&["a.png", "b.png"], MAX_SIDE + 1, 2, &mut produce),
            Err(ExportError::InvalidImage(_))
        ));
        assert_eq!(made, 0);
        assert!(!s.out().exists());
        // 中身の長さが違えば、そこで断り、置いた一時ファイルも消す
        let mut short = |i: usize| Ok(if i == 0 { solid(2, 2, 1) } else { vec![0u8; 3] });
        assert!(matches!(
            run(&["a.png", "b.png"], 2, 2, &mut short),
            Err(ExportError::InvalidImage(_))
        ));
        assert!(s.names().is_empty());
    }

    #[test]
    fn directories_and_links_are_not_replaced() {
        let s = Scratch::new();
        fs::create_dir_all(s.out().join("a.png")).unwrap();
        let images = [albedo()];
        let options = WriteOptions {
            overwrite: Overwrite::Replace,
            cancel: None,
        };
        let err = write_images(
            &s.out(),
            &files(&images, &["a.png"], 2, 2),
            &options,
            |_| Ok(solid(2, 2, 1)),
        )
        .unwrap_err();
        assert!(matches!(err, ExportError::NotAFile(_)));
        assert!(s.out().join("a.png").is_dir());
        #[cfg(unix)]
        {
            let target = s.0.join("elsewhere.png");
            fs::write(&target, b"x").unwrap();
            std::os::unix::fs::symlink(&target, s.out().join("b.png")).unwrap();
            let images = [albedo()];
            let err = write_images(
                &s.out(),
                &files(&images, &["b.png"], 2, 2),
                &options,
                |_| Ok(solid(2, 2, 1)),
            )
            .unwrap_err();
            assert!(matches!(err, ExportError::NotAFile(_)));
            assert_eq!(fs::read(&target).unwrap(), b"x", "リンクの先は書き換えない");
        }
    }

    /// 段ごとに失敗を差し込む。置き換えの前（flushed・verified・before-commit）なら、元のファイルは 1 つも変わらず新しいファイルも一時ファイルも残らない。
    #[test]
    fn a_failure_before_the_first_replacement_changes_nothing() {
        for (stage, at) in [
            ("flushed", 0),
            ("flushed", 1),
            ("verified", 0),
            ("verified", 2),
            ("before-commit", 0),
        ] {
            let s = Scratch::new();
            fs::create_dir_all(s.out()).unwrap();
            fs::write(s.out().join("a.png"), b"old a").unwrap();
            fs::write(s.out().join("c.png"), b"old c").unwrap();
            let images = [albedo(), normal(), albedo()];
            let list = files(&images, &["a.png", "b.png", "c.png"], 4, 3);
            let mut seen = 0;
            let result = write_images_inner(
                &s.out(),
                &list,
                &WriteOptions {
                    overwrite: Overwrite::Replace,
                    cancel: None,
                },
                &mut |i| Ok(solid(4, 3, i as u8 + 1)),
                &mut |phase, _| {
                    if phase == stage {
                        if seen == at {
                            return Err(ExportError::Io("注入した障害".into()));
                        }
                        seen += 1;
                    }
                    Ok(())
                },
            );
            assert!(matches!(result, Err(ExportError::Io(_))), "{stage}/{at}");
            assert_eq!(
                fs::read(s.out().join("a.png")).unwrap(),
                b"old a",
                "{stage}/{at}"
            );
            assert_eq!(
                fs::read(s.out().join("c.png")).unwrap(),
                b"old c",
                "{stage}/{at}"
            );
            assert_eq!(
                s.names(),
                ["a.png", "c.png"],
                "{stage}/{at}: 新しいファイルも一時ファイルも残さない"
            );
        }
    }

    #[test]
    fn a_corrupted_temporary_file_is_caught_by_the_read_back() {
        for damage in ["garbage", "truncate", "flip-a-pixel"] {
            let s = Scratch::new();
            fs::create_dir_all(s.out()).unwrap();
            fs::write(s.out().join("a.png"), b"old a").unwrap();
            let images = [albedo()];
            let result = write_images_inner(
                &s.out(),
                &files(&images, &["a.png"], 4, 3),
                &WriteOptions {
                    overwrite: Overwrite::Replace,
                    cancel: None,
                },
                &mut |_| Ok(solid(4, 3, 9)),
                &mut |phase, temp| {
                    if phase == "flushed" {
                        let bytes = fs::read(temp).unwrap();
                        match damage {
                            "garbage" => fs::write(temp, b"not a png").unwrap(),
                            "truncate" => fs::write(temp, &bytes[..bytes.len() / 2]).unwrap(),
                            _ => {
                                // 別の画像の PNG に差し替える（PNG としては正しいが画素が違う）
                                fs::write(
                                    temp,
                                    pigmentra_io::composite_png::encode(&solid(4, 3, 10), 4, 3)
                                        .unwrap(),
                                )
                                .unwrap();
                            }
                        }
                    }
                    Ok(())
                },
            );
            assert!(
                matches!(result, Err(ExportError::Verify(_))),
                "{damage}: {result:?}"
            );
            assert_eq!(
                fs::read(s.out().join("a.png")).unwrap(),
                b"old a",
                "{damage}"
            );
            assert_eq!(s.names(), ["a.png"], "{damage}");
        }
    }

    #[test]
    fn cancelling_before_or_during_the_run_replaces_nothing() {
        let s = Scratch::new();
        fs::create_dir_all(s.out()).unwrap();
        fs::write(s.out().join("a.png"), b"old a").unwrap();
        let images = [albedo(), normal()];
        let list = files(&images, &["a.png", "b.png"], 4, 3);
        let flag = AtomicBool::new(true);
        let options = WriteOptions {
            overwrite: Overwrite::Replace,
            cancel: Some(&flag),
        };
        let mut made = 0;
        let result = write_images(&s.out(), &list, &options, |_| {
            made += 1;
            Ok(solid(4, 3, 1))
        });
        assert!(matches!(result, Err(ExportError::Cancelled)));
        assert_eq!(made, 0, "始める前に立っていれば、何も作らない");
        // 1 枚目を作った後に立つ: 2 枚目の前で止まり、一時ファイルも消える
        let flag = AtomicBool::new(false);
        let options = WriteOptions {
            overwrite: Overwrite::Replace,
            cancel: Some(&flag),
        };
        let result = write_images(&s.out(), &list, &options, |i| {
            if i == 0 {
                flag.store(true, Ordering::Relaxed);
            }
            Ok(solid(4, 3, 1))
        });
        assert!(matches!(result, Err(ExportError::Cancelled)));
        assert_eq!(s.names(), ["a.png"]);
        assert_eq!(fs::read(s.out().join("a.png")).unwrap(), b"old a");
        // 最後の 1 枚を作った後に立っても、置き換えの前なら取り消せる
        let flag = AtomicBool::new(false);
        let options = WriteOptions {
            overwrite: Overwrite::Replace,
            cancel: Some(&flag),
        };
        let result = write_images(&s.out(), &list, &options, |i| {
            if i == 1 {
                flag.store(true, Ordering::Relaxed);
            }
            Ok(solid(4, 3, 1))
        });
        assert!(matches!(result, Err(ExportError::Cancelled)));
        assert_eq!(s.names(), ["a.png"]);
        assert_eq!(fs::read(s.out().join("a.png")).unwrap(), b"old a");
    }

    #[test]
    fn a_failure_while_replacing_reports_what_was_replaced() {
        let s = Scratch::new();
        fs::create_dir_all(s.out()).unwrap();
        for n in ["a.png", "b.png", "c.png"] {
            fs::write(s.out().join(n), format!("old {n}")).unwrap();
        }
        let images = [albedo(), normal(), albedo()];
        let list = files(&images, &["a.png", "b.png", "c.png"], 4, 3);
        let mut index = 0;
        let result = write_images_inner(
            &s.out(),
            &list,
            &WriteOptions {
                overwrite: Overwrite::Replace,
                cancel: None,
            },
            &mut |i| Ok(solid(4, 3, i as u8 + 1)),
            &mut |phase, _| {
                if phase == "before-rename" {
                    index += 1;
                    if index == 2 {
                        return Err(ExportError::Io("注入した障害".into()));
                    }
                }
                Ok(())
            },
        );
        let Err(ExportError::Partial { written, cause }) = result else {
            panic!("途中で失敗したことが分かるはず: {result:?}");
        };
        assert!(cause.contains("注入した障害"));
        assert_eq!(written.len(), 1);
        assert_eq!(written[0].file_name, "a.png");
        assert!(written[0].replaced);
        assert_eq!(read_png(&s.out().join("a.png")).2, solid(4, 3, 1));
        assert_eq!(fs::read(s.out().join("b.png")).unwrap(), b"old b.png");
        assert_eq!(fs::read(s.out().join("c.png")).unwrap(), b"old c.png");
        assert_eq!(
            s.names(),
            ["a.png", "b.png", "c.png"],
            "一時ファイルは残らない"
        );
    }

    #[test]
    fn a_failure_while_creating_new_files_removes_the_ones_already_created() {
        let s = Scratch::new();
        let images = [albedo(), normal(), albedo()];
        let list = files(&images, &["a.png", "b.png", "c.png"], 4, 3);
        let mut index = 0;
        let result = write_images_inner(
            &s.out(),
            &list,
            &WriteOptions::default(),
            &mut |_| Ok(solid(4, 3, 1)),
            &mut |phase, _| {
                if phase == "before-rename" {
                    index += 1;
                    if index == 3 {
                        return Err(ExportError::Io("注入した障害".into()));
                    }
                }
                Ok(())
            },
        );
        assert!(matches!(result, Err(ExportError::Io(_))), "{result:?}");
        assert!(
            s.names().is_empty(),
            "置き換えたものが無いので、全部が元通り: {:?}",
            s.names()
        );
    }

    #[test]
    fn a_file_created_before_the_last_check_is_refused() {
        let s = Scratch::new();
        let images = [albedo(), normal()];
        let list = files(&images, &["a.png", "b.png"], 4, 3);
        let theirs = s.out().join("b.png");
        let result = write_images_inner(
            &s.out(),
            &list,
            &WriteOptions::default(),
            &mut |_| Ok(solid(4, 3, 1)),
            &mut |phase, _| {
                if phase == "before-commit" {
                    fs::write(&theirs, b"theirs").unwrap();
                }
                Ok(())
            },
        );
        let Err(ExportError::WouldReplace(paths)) = result else {
            panic!("先にできたファイルは置き換えないはず: {result:?}");
        };
        assert_eq!(paths, vec![theirs.clone()]);
        assert_eq!(fs::read(&theirs).unwrap(), b"theirs");
        assert_eq!(
            s.names(),
            ["b.png"],
            "自分で作った a.png は消し、一時ファイルも残らない"
        );
    }

    #[test]
    fn a_file_created_between_the_check_and_the_link_is_not_overwritten() {
        // 調べた後（commit の確かめの後）、hard_link で置く前に他のプロセスが作ったファイル。素の rename なら上書きしてしまう
        let s = Scratch::new();
        let images = [albedo(), normal()];
        let list = files(&images, &["a.png", "b.png"], 4, 3);
        let theirs = s.out().join("b.png");
        let mut linked = 0;
        let result = write_images_inner(
            &s.out(),
            &list,
            &WriteOptions::default(),
            &mut |_| Ok(solid(4, 3, 1)),
            &mut |phase, target| {
                if phase == "before-link" {
                    linked += 1;
                    if target == theirs {
                        fs::write(&theirs, b"theirs").unwrap();
                    }
                }
                Ok(())
            },
        );
        let Err(ExportError::WouldReplace(paths)) = result else {
            panic!("先にできたファイルは置き換えないはず: {result:?}");
        };
        assert_eq!(paths, vec![theirs.clone()]);
        assert_eq!(
            linked, 2,
            "置かない設定では、置くたびに hard_link の前を通る"
        );
        assert_eq!(fs::read(&theirs).unwrap(), b"theirs");
        assert_eq!(
            s.names(),
            ["b.png"],
            "自分で作った a.png は消し、一時ファイルも残らない"
        );
    }

    #[test]
    fn replacing_on_request_does_not_go_through_the_link() {
        let s = Scratch::new();
        fs::create_dir_all(s.out()).unwrap();
        fs::write(s.out().join("a.png"), b"old a").unwrap();
        let images = [albedo()];
        let list = files(&images, &["a.png"], 4, 3);
        let mut seen = Vec::new();
        write_images_inner(
            &s.out(),
            &list,
            &WriteOptions {
                overwrite: Overwrite::Replace,
                cancel: None,
            },
            &mut |_| Ok(solid(4, 3, 1)),
            &mut |phase, _| {
                seen.push(phase.to_string());
                Ok(())
            },
        )
        .unwrap();
        assert!(!seen.iter().any(|p| p == "before-link"), "{seen:?}");
        assert_eq!(read_png(&s.out().join("a.png")).2, solid(4, 3, 1));
    }

    #[test]
    fn cancelling_during_the_padding_returns_cancelled_and_leaves_nothing() {
        let doc = document();
        let mut coverage = vec![false; 16 * 12];
        for y in 3..7 {
            for x in 4..9 {
                coverage[y * 16 + x] = true;
            }
        }
        let template = standard();
        let mut set = set_export(&doc);
        set.padding = Some(PaddingSpec {
            coverage: &coverage,
            reach: Reach::Fill,
        });
        // 何枚目の画像の塗り広げの前に旗が立っても、塗り広げの中で止まり、Calc に包まれず Cancelled で返る
        for raised_at in 0..3 {
            let s = Scratch::new();
            fs::create_dir_all(s.out()).unwrap();
            fs::write(s.out().join("Tex_Albedo.png"), b"old albedo").unwrap();
            let flag = AtomicBool::new(false);
            let options = WriteOptions {
                overwrite: Overwrite::Replace,
                cancel: Some(&flag),
            };
            let mut padded = 0;
            let result = write_template_inner(&s.out(), &template, &set, &options, &mut |i| {
                if i == raised_at {
                    flag.store(true, Ordering::Relaxed);
                }
                // 旗が立った後の塗り広げは、始まる前に止まる
                if !flag.load(Ordering::Relaxed) {
                    padded += 1;
                }
            });
            assert!(
                matches!(result, Err(ExportError::Cancelled)),
                "{raised_at} 枚目: {result:?}"
            );
            assert_eq!(padded, raised_at, "旗の前の画像は塗り広げ終えている");
            assert_eq!(
                s.names(),
                ["Tex_Albedo.png"],
                "{raised_at} 枚目: 一時ファイルも新しいファイルも残らない"
            );
            assert_eq!(
                fs::read(s.out().join("Tex_Albedo.png")).unwrap(),
                b"old albedo",
                "{raised_at} 枚目: 元のファイルは変わらない"
            );
        }
        // 旗が立たなければ最後まで書ける（上の試験の止まり方が旗のせいだと分かる）
        let s = Scratch::new();
        let flag = AtomicBool::new(false);
        let options = WriteOptions {
            overwrite: Overwrite::Refuse,
            cancel: Some(&flag),
        };
        let report =
            write_template_inner(&s.out(), &template, &set, &options, &mut |_| {}).unwrap();
        assert_eq!(report.written.len(), 3);
    }

    #[test]
    fn a_calculation_cancel_maps_to_the_export_cancel() {
        assert!(matches!(
            ExportError::from(CalcError::Cancelled),
            ExportError::Cancelled
        ));
        assert!(matches!(
            ExportError::from(CalcError::InvalidArgument("x")),
            ExportError::Calc(CalcError::InvalidArgument("x"))
        ));
    }

    #[test]
    fn a_name_at_the_length_limit_is_written_and_one_byte_more_is_refused_up_front() {
        // 一時ファイルの名前は行き先の名前に依らないので、上限いっぱいの名前でも重い仕事の後に落ちない
        let doc = document();
        let template = standard();
        let long_stem = format!("{}a", "あ".repeat(77)); // 232 バイト + "_MetallicSmoothness.png"（23 バイト）= 255
        let s = Scratch::new();
        let mut set = set_export(&doc);
        set.stem = &long_stem;
        let report = write_template(&s.out(), &template, &set, &WriteOptions::default()).unwrap();
        let longest = format!("{long_stem}_MetallicSmoothness.png");
        assert_eq!(longest.len(), 255);
        assert_eq!(report.written.len(), 3);
        assert!(report.written.iter().any(|w| w.file_name == longest));
        assert!(s.names().contains(&longest));
        assert!(s.names().iter().all(|n| !n.ends_with("pending~")));
        // 1 バイト多い名前は、何も作る前に断る
        let too_long = format!("{long_stem}a");
        let s2 = Scratch::new();
        set.stem = &too_long;
        assert!(matches!(
            write_template(&s2.out(), &template, &set, &WriteOptions::default()),
            Err(ExportError::InvalidName(_))
        ));
        assert!(!s2.out().exists());
    }

    #[test]
    fn the_temp_file_name_does_not_depend_on_the_target_name() {
        let s = Scratch::new();
        let images = [albedo()];
        let name = format!("{}.png", "n".repeat(251)); // 255 バイト
        let list = files(&images, &[name.as_str()], 4, 3);
        let mut temps = Vec::new();
        write_images_inner(
            &s.out(),
            &list,
            &WriteOptions::default(),
            &mut |_| Ok(solid(4, 3, 1)),
            &mut |phase, path| {
                if phase == "flushed" {
                    temps.push(path.file_name().unwrap().to_string_lossy().into_owned());
                }
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(temps.len(), 1);
        assert!(
            temps[0].len() < 64 && temps[0].ends_with(".pending~"),
            "{temps:?}"
        );
        assert_eq!(s.names(), [name]);
    }

    #[test]
    fn plan_lists_the_images_each_set_reads() {
        let doc = document();
        let empty = Document::with_tile_size(16, 12, 8).unwrap();
        let sets = [
            PlanSet {
                name: Some("Body"),
                document: &doc,
                has_occlusion: false,
            },
            PlanSet {
                name: Some("Hair"),
                document: &empty,
                has_occlusion: true,
            },
        ];
        let plan = plan_template("Tex", &sets, &standard()).unwrap();
        let names: Vec<(usize, &str)> =
            plan.iter().map(|p| (p.set, p.file_name.as_str())).collect();
        assert_eq!(
            names,
            [
                (0, "Tex_Body_Albedo.png"),
                (0, "Tex_Body_MetallicSmoothness.png"),
                (0, "Tex_Body_Emission.png"),
                (1, "Tex_Hair_Occlusion.png"),
            ]
        );
        let same = [
            sets[0],
            PlanSet {
                name: Some("body"),
                ..sets[0]
            },
        ];
        let plan = plan_template("Tex", &same, &standard()).unwrap();
        assert_eq!(clashes(plan.iter().map(|p| p.file_name.as_str())).len(), 3);
    }
}

mod fonts {
    use pigmentra_io::fonts::*;
    #[allow(unused_imports)]
    use {
        pigmentra_core::text::{self, FontDescription, TextFont},
        std::path::{Path, PathBuf},
        std::sync::{Arc, OnceLock},
    };

    fn fixture_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("pigmentra-fonts-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        let fonts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../pigmentra-app/assets/fonts");
        std::fs::copy(
            fonts.join("BIZUDPGothic-Regular.ttf"),
            dir.join("Regular.ttf"),
        )
        .unwrap();
        std::fs::copy(
            fonts.join("BIZUDPGothic-Bold.ttf"),
            dir.join("sub/Bold.ttf"),
        )
        .unwrap();
        // フォントでないファイルは入れない
        std::fs::write(dir.join("broken.ttf"), b"not a font").unwrap();
        dir
    }

    #[test]
    fn a_folder_is_listed_by_family_with_styles_by_weight() {
        let dir = fixture_dir("list");
        let list = SystemFonts::from_dirs(&[&dir]);
        assert_eq!(list.faces().len(), 2, "{:?}", list.faces());
        assert_eq!(list.families().len(), 1);
        let family = &list.families()[0];
        assert_eq!(family.name, "BIZ UDPGothic");
        assert_eq!(family.name_ja.as_deref(), Some("BIZ UDPゴシック"));
        let styles: Vec<String> = family
            .faces
            .iter()
            .map(|&i| list.faces()[i].style())
            .collect();
        assert_eq!(styles, ["Regular", "Bold"]);
        let bold = list
            .by_postscript("bizudpgothic-bold")
            .expect("大文字・小文字を問わない");
        assert_eq!(bold.description.names.weight, 700);
        assert_eq!(
            list.by_family("BIZ UDPゴシック", 700, false),
            Some(bold),
            "日本語の名前でも探せる"
        );
        assert_eq!(
            list.by_name("BIZ UDPGothic")
                .map(|f| f.description.names.weight),
            Some(400)
        );
        assert!(list.by_family("BIZ UDPGothic", 900, false).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 配布用の写しはフォントの場所をファイル名だけにする: 場所としては使わず、名前（PostScript 名・ファミリー名）で OS のフォントから探して見つける。
    /// 今の作業フォルダーから相対に辿れる同じ名前のファイルは拾わない（作業フォルダーによって別のファイルを指す）。
    #[test]
    fn a_font_with_only_a_file_name_is_found_by_name_and_never_from_the_working_folder() {
        let dir = fixture_dir("name-only");
        let list = SystemFonts::from_dirs(&[&dir]);
        let regular = dir.join("Regular.ttf");
        let bytes = std::fs::read(&regular).unwrap();
        let absolute = text::file_font(&regular.to_string_lossy(), 0, &bytes);
        let TextFont::File {
            index,
            sha256,
            names,
            ..
        } = &absolute
        else {
            unreachable!()
        };
        let with_path = |path: &str| TextFont::File {
            path: path.into(),
            index: *index,
            sha256: *sha256,
            names: names.clone(),
        };
        // ファイル名だけ: 場所は使えないが、OS のフォントを名前で探して同じ中身を見つける（見つけた場所の絶対の道の値になる）
        let Lookup::Same { font, .. } = find(&with_path("Regular.ttf"), &list) else {
            panic!("名前で見つからない")
        };
        assert_eq!(font, absolute);
        assert!(find_at_path(&with_path("Regular.ttf")).is_none());
        // 作業フォルダーから相対に辿れるフォントのファイルがあっても、名前の無い（OS に無い）ときは拾わない
        let relative = "../pigmentra-app/assets/fonts/BIZUDPGothic-Regular.ttf";
        assert!(
            Path::new(relative).is_file(),
            "テストは pigmentra-io のフォルダーで動く"
        );
        let nothing = SystemFonts::from_dirs(&[]);
        assert!(matches!(
            find(&with_path(relative), &nothing),
            Lookup::Missing
        ));
        assert!(find_at_path(&with_path(relative)).is_none());
        // 絶対の道なら、今までどおり場所から読める
        let absolute_path = Path::new(relative).canonicalize().unwrap();
        assert!(matches!(
            find(&with_path(&absolute_path.to_string_lossy()), &nothing),
            Lookup::Different { .. } | Lookup::Same { .. }
        ));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_moved_font_is_found_by_name_and_a_changed_one_is_different() {
        let dir = fixture_dir("find");
        let list = SystemFonts::from_dirs(&[&dir]);
        let regular = dir.join("Regular.ttf");
        let bytes = std::fs::read(&regular).unwrap();
        let font = text::file_font(&regular.to_string_lossy(), 0, &bytes);
        assert!(matches!(find(&font, &list), Lookup::Same { .. }));
        // 道が変わっても PostScript 名で同じ中身を見つける（値は見つけた道）
        let moved = match &font {
            TextFont::File {
                index,
                sha256,
                names,
                ..
            } => TextFont::File {
                path: dir.join("gone.ttf").to_string_lossy().into_owned(),
                index: *index,
                sha256: *sha256,
                names: names.clone(),
            },
            _ => unreachable!(),
        };
        let Lookup::Same { font: found, .. } = find(&moved, &list) else {
            panic!("名前で見つからない")
        };
        assert_eq!(found, font);
        // 中身の違う同じ名前（版の違うフォント）は Different
        let other = match &moved {
            TextFont::File {
                path, index, names, ..
            } => TextFont::File {
                path: path.clone(),
                index: *index,
                sha256: [7; 32],
                names: names.clone(),
            },
            _ => unreachable!(),
        };
        assert!(matches!(find(&other, &list), Lookup::Different { font: f, .. } if f == font));
        // 名前も道も無い
        let missing = match &other {
            TextFont::File { index, sha256, .. } => TextFont::File {
                path: dir.join("gone.ttf").to_string_lossy().into_owned(),
                index: *index,
                sha256: *sha256,
                names: text::FontNames {
                    family: "Nothing Like It".into(),
                    postscript: "NothingLikeIt-Regular".into(),
                    ..Default::default()
                },
            },
            _ => unreachable!(),
        };
        assert!(matches!(find(&missing, &list), Lookup::Missing));
        assert!(matches!(
            find(&TextFont::Bundled(text::DEFAULT_FONT.into()), &list),
            Lookup::Missing
        ));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

mod import_ylp {
    use pigmentra_core::{Channel, Document, Rgba8, SelectionMask};
    use pigmentra_io::import_ylp::*;
    use pigmentra_io::WriterInfo;
    #[allow(unused_imports)]
    use {
        pigmentra_io::{
            archive::{self, Archive},
            check, hash, is_hash,
            package::{Blob, Files, Limits, Package},
            Error, Project, Result, MAX_ENTRY_BYTES,
        },
        serde_json::Value,
        sha2::{Digest, Sha256},
        std::{
            collections::{BTreeMap, HashMap},
            io::{Cursor, Read},
            path::Path,
            sync::Arc,
        },
    };

    /// テスト用: 既存の `.pgt` バイト列から逆変換して本物と同等の `.ylp` バイト列を組み立てる。
    fn make_synthetic_ylp_from_pgt(pgt_bytes: &[u8]) -> Vec<u8> {
        let pkg = Package::read_bytes(pgt_bytes, &Limits::default()).unwrap();
        let mut ylp_files: BTreeMap<String, Arc<[u8]>> = BTreeMap::new();
        let mut res_map: HashMap<String, (String, Option<usize>)> = HashMap::new();
        let mut sel_map: HashMap<String, HashMap<String, String>> = HashMap::new();
        let mut pending_rj: Option<Vec<u8>> = None;
        let mut pending_sj: Vec<(String, String, Vec<u8>)> = Vec::new();

        for (name, blob) in pkg.files {
            let bytes = blob.bytes().unwrap();
            if name == "pgt.json" {
                ylp_files.insert("ylp.json".into(), bytes);
                continue;
            }
            if name == "resources.json" {
                pending_rj = Some(bytes.to_vec());
                continue;
            }
            if let Some(rest) = name.strip_prefix("resources/") {
                if let Some(old_h) = rest.strip_suffix(".pgsmart") {
                    let a = Archive::read_profile(&bytes, PGSMART_MIME, PGSMART_PREFIX, 1).unwrap();
                    let smart_ylp =
                        Archive::build(a.entries().clone(), 1, YLSMART_MIME, YLSMART_PREFIX)
                            .unwrap()
                            .to_bytes()
                            .unwrap();
                    let new_h = hash(&smart_ylp);
                    res_map.insert(old_h.to_owned(), (new_h.clone(), Some(smart_ylp.len())));
                    ylp_files.insert(format!("resources/{new_h}.ylsmart"), Arc::from(smart_ylp));
                    continue;
                }
                if let Some(old_h) = rest.strip_suffix(".pgbrush") {
                    let a = Archive::read_profile(&bytes, PGBRUSH_MIME, PGBRUSH_PREFIX, 1).unwrap();
                    let brush_ylp =
                        Archive::build(a.entries().clone(), 1, YLBRUSH_MIME, YLBRUSH_PREFIX)
                            .unwrap()
                            .to_bytes()
                            .unwrap();
                    let new_h = hash(&brush_ylp);
                    res_map.insert(old_h.to_owned(), (new_h.clone(), Some(brush_ylp.len())));
                    ylp_files.insert(format!("resources/{new_h}.ylbrush"), Arc::from(brush_ylp));
                    continue;
                }
                if let Some(old_h) = rest.strip_suffix(".png") {
                    let dec = png::Decoder::new(Cursor::new(&bytes));
                    let mut r = dec.read_info().unwrap();
                    let (w, h) = (r.info().width, r.info().height);
                    let mut rgba = vec![0u8; w as usize * h as usize * 4];
                    r.next_frame(&mut rgba).unwrap();
                    let new_h = rgba_domain_hash(b"YLPRGBA8", w, h, &rgba);
                    res_map.insert(old_h.to_owned(), (new_h.clone(), None));
                    ylp_files.insert(format!("resources/{new_h}.png"), bytes);
                    continue;
                }
            }
            let mut v = bytes.to_vec();
            if let Some((set_id, leaf)) = archive::split_set(&name) {
                if leaf == "selections.json" {
                    pending_sj.push((set_id.to_owned(), name, v));
                    continue;
                }
                if let Some(old_id) = leaf
                    .strip_prefix("selection-")
                    .and_then(|s| s.strip_suffix(".bin"))
                {
                    if v.starts_with(b"PGSL") {
                        v[..4].copy_from_slice(b"YLSL");
                    }
                    let new_id = hash(&v)[..32].to_owned();
                    sel_map
                        .entry(set_id.to_owned())
                        .or_default()
                        .insert(old_id.to_owned(), new_id.clone());
                    ylp_files.insert(
                        format!("sets/{set_id}/selection-{new_id}.bin"),
                        Arc::from(v),
                    );
                    continue;
                }
            }
            if name.ends_with("selection.bin") && v.starts_with(b"PGSL") {
                v[..4].copy_from_slice(b"YLSL");
            } else if name.contains("meshmap-") && v.starts_with(b"PGTMMAP\0") {
                v[..8].copy_from_slice(b"YLPMMAP\0");
            }
            ylp_files.insert(name, Arc::from(v));
        }

        if let Some(rj) = pending_rj {
            let updated = rewrite_resources_json(&rj, &res_map).unwrap();
            ylp_files.insert("resources.json".into(), Arc::from(updated));
        }
        for (set_id, entry_name, sj) in pending_sj {
            let updated = sel_map
                .get(&set_id)
                .map(|m| rewrite_selections_json(&sj, m))
                .unwrap_or(sj);
            ylp_files.insert(entry_name, Arc::from(updated));
        }

        Archive::build(ylp_files, pkg.level.min(3), YLP_MIME, YLP_PREFIX)
            .unwrap()
            .to_bytes()
            .unwrap()
    }

    #[test]
    fn imports_all_fixture_formats_including_shelf_smart_brush_and_meshmaps() {
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
        for name in [
            "format1.pgt",
            "format2.pgt",
            "format3.pgt",
            "format4.pgt",
            "format5.pgt",
            "format6.pgt",
        ] {
            let pgt_bytes = std::fs::read(fixtures.join(name)).unwrap();
            let orig = Project::read(&pgt_bytes).unwrap();
            let ylp_bytes = make_synthetic_ylp_from_pgt(&pgt_bytes);
            // 通常の Project::read は .ylp を受けない
            assert!(
                Project::read(&ylp_bytes).is_err(),
                "{name}: .ylp は .pgt として読まれない"
            );
            // import_ylp_bytes は無損失で取り込める
            let imported = Project::import_ylp_bytes(&ylp_bytes, &Limits::default()).unwrap();
            assert_eq!(imported.sets().len(), orig.sets().len(), "{name}");
            assert_eq!(imported.resources().len(), orig.resources().len(), "{name}");
            // 取り込んだプロジェクトを .pgt として保存し直して開き直せる
            let saved = imported.to_bytes().unwrap();
            let reopened = Project::read(&saved).unwrap();
            assert_eq!(reopened.sets().len(), orig.sets().len(), "{name}");
        }
    }

    #[test]
    fn imports_format8_ylp_with_saved_selections_and_pixels() {
        let mut doc = Document::new(8, 8).unwrap();
        let layer = doc.add_layer("Paint").unwrap();
        doc.set_pixel(layer, 2, 3, Rgba8::new(200, 100, 50, 255))
            .unwrap();
        let mask = SelectionMask::rectangle(&doc, 1, 1, 4, 4);
        doc.restore_selection(Some(mask.clone())).unwrap();
        let sel = pigmentra_io::Selection::from_core(&mask).unwrap();

        let writer = WriterInfo {
            app: "YoluPainter".into(),
            version: "0.4.0".into(),
            unity: "standalone".into(),
        };
        let native = pigmentra_io::NativeDocument::from_core(&doc).unwrap();
        let p = Project::create(
            writer,
            &[pigmentra_io::SetSpec {
                id: "11111111-1111-4111-8111-111111111111".into(),
                name: "Main".into(),
                materials: vec![pigmentra_io::MaterialRef::PendingSlot(0)],
                document: Some(native.into()),
                composites: Vec::new(),
            }],
            "11111111-1111-4111-8111-111111111111",
        )
        .unwrap();
        let p = p
            .with_saved_selections(
                "11111111-1111-4111-8111-111111111111",
                &[pigmentra_io::saved_selections::SavedSelection {
                    name: "Hair".into(),
                    selection: sel,
                }],
            )
            .unwrap();
        let pgt_bytes = p.to_bytes().unwrap();
        let ylp_bytes = make_synthetic_ylp_from_pgt(&pgt_bytes);

        let imported = Project::import_ylp_bytes(&ylp_bytes, &Limits::default()).unwrap();
        assert_eq!(imported.info().format, 8);
        let restored_doc = imported.sets()[0].document.to_core().unwrap();
        assert_eq!(
            restored_doc
                .layer(restored_doc.layers()[0].id())
                .unwrap()
                .surface(Channel::Color)
                .unwrap()
                .pixel(2, 3)
                .unwrap(),
            Rgba8::new(200, 100, 50, 255)
        );
        let saved_sels = imported
            .saved_selections("11111111-1111-4111-8111-111111111111")
            .unwrap();
        assert_eq!(saved_sels.items.len(), 1);
        assert_eq!(saved_sels.items[0].name, "Hair");
        assert!(saved_sels.skipped.is_empty());
    }

    /// YoluPainter 0.7.0 の CLI が実際に保存した .ylp（形式7、塗りつぶしレイヤーを足した物）
    #[test]
    fn imports_a_ylp_written_by_yolupainter_0_7_0() {
        let path =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/yolupainter-0.7.0.ylp");
        let ylp_bytes = std::fs::read(&path).unwrap();
        assert!(Project::read(&ylp_bytes).is_err());
        let imported = Project::import_ylp_bytes(&ylp_bytes, &Limits::default()).unwrap();
        assert_eq!(imported.sets().len(), 3);
        let current = imported
            .sets()
            .iter()
            .find(|s| s.id == "bee15f3b-5294-49cc-9dba-a48e4c87b4e6")
            .unwrap();
        let doc = current.document.to_core().unwrap();
        assert!(doc.layers().iter().any(|l| l.name() == "Base"));
        let reopened = Project::read(&imported.to_bytes().unwrap()).unwrap();
        assert_eq!(reopened.sets().len(), 3);
    }

    #[test]
    fn rewrites_ylid_trailer_without_touching_normal_bytes() {
        let mut doc = b"DOTPAINT...some-pixels...YLID-not-a-trailer...".to_vec();
        assert!(rewrite_utpaint_trailer(&doc).is_none());

        let binding = "a".repeat(64);
        let trailer_at = doc.len();
        doc.extend_from_slice(b"YLID");
        doc.extend_from_slice(&2i32.to_le_bytes());
        doc.extend_from_slice(&64i32.to_le_bytes());
        doc.extend_from_slice(binding.as_bytes());
        doc.extend_from_slice(&0i32.to_le_bytes());
        doc.extend_from_slice(&0x0011_2233i32.to_le_bytes());
        doc.extend_from_slice(&5i32.to_le_bytes());
        doc.extend_from_slice(&0x0044_5566i32.to_le_bytes());

        let rewritten = rewrite_utpaint_trailer(&doc).unwrap();
        assert_eq!(&rewritten[..trailer_at], &doc[..trailer_at]);
        assert_eq!(&rewritten[trailer_at..trailer_at + 4], b"PGID");
        assert_eq!(&rewritten[trailer_at + 4..], &doc[trailer_at + 4..]);
    }

    #[test]
    fn rejects_pgt_and_corrupted_bytes_as_ylp() {
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
        let pgt_bytes = std::fs::read(fixtures.join("format4.pgt")).unwrap();
        assert!(Project::import_ylp_bytes(&pgt_bytes, &Limits::default()).is_err());
        assert!(Project::import_ylp_bytes(b"not a zip", &Limits::default()).is_err());
    }
}

mod library {
    use pigmentra_io::library::*;
    #[allow(unused_imports)]
    use {
        pigmentra_io::{check, check_budget, Error, Result},
        sha2::{Digest, Sha256},
        std::fs,
        std::io::{Read, Write},
        std::path::{Path, PathBuf},
        std::sync::atomic::{AtomicBool, AtomicU64, Ordering},
        std::time::SystemTime,
    };

    #[test]
    fn library_paths_follow_the_pgt_origin_rule() {
        for ok in ["a.png", "Images/a b.png", "木目/柄.pgsmart", "a/b/c.png"] {
            assert!(is_library_path(ok), "{ok}");
        }
        for bad in [
            "",
            "/a.png",
            "a//b.png",
            "a/./b.png",
            "../a.png",
            "a/..",
            "a\\b.png",
            "C:a.png",
            "a/b:c.png",
            "a\u{0}b.png",
            "a/\u{7f}.png",
            "a/b/",
        ] {
            assert!(!is_library_path(bad), "{bad:?}");
        }
        // 長さの上限は全体の文字数（区切りは 255 UTF-16 単位まで）
        let long = |chars: usize| {
            let mut text = String::new();
            while text.chars().count() < chars {
                if !text.is_empty() {
                    text.push('/');
                }
                text.push_str(&"a".repeat((chars - text.chars().count()).min(200)));
            }
            text
        };
        assert!(is_library_path(&long(MAX_REL_CHARS)));
        assert!(!is_library_path(&long(MAX_REL_CHARS + 1)));
        assert!(is_library_path(&"a".repeat(MAX_COMPONENT_UNITS)));
        assert!(!is_library_path(&"a".repeat(MAX_COMPONENT_UNITS + 1)));
    }

    #[test]
    fn stems_lose_what_a_path_cannot_hold() {
        assert_eq!(safe_stem("a/b:c"), "a_b_c");
        assert_eq!(safe_stem("  "), "Asset");
        assert_eq!(safe_stem("..."), "Asset");
        assert_eq!(safe_stem("木目"), "木目");
        assert_eq!(safe_stem(" x. "), "x");
        assert_eq!(safe_stem("con"), "_con");
        assert_eq!(safe_stem("NUL.txt"), "_NUL.txt");
        assert_eq!(safe_stem("com1x"), "com1x");
        assert_eq!(safe_stem(&"a".repeat(300)).chars().count(), MAX_STEM_CHARS);
        // 文字数の上限より先にバイト数の上限が効く名前は、文字の途中で切らない
        let japanese = safe_stem(&"あ".repeat(300));
        assert!(japanese.len() <= MAX_STEM_BYTES && japanese.chars().all(|c| c == 'あ'));
        assert_eq!(japanese.chars().count(), MAX_STEM_BYTES / 3);
        let emoji = safe_stem(&"😀".repeat(300));
        assert_eq!(emoji.chars().count(), MAX_STEM_BYTES / 4);
        // 予約名の `_` を足しても、バイト数の上限に収まる
        assert!(safe_stem(&format!("con.{}", "a".repeat(300))).len() <= MAX_STEM_BYTES + 1);
    }

    #[test]
    fn kinds_follow_the_extension_in_any_case() {
        assert_eq!(Kind::of_extension("PNG"), Some(Kind::Image));
        assert_eq!(Kind::of_extension("PgSmart"), Some(Kind::Smart));
        assert_eq!(Kind::of_extension("jpg"), None);
        for k in Kind::ALL {
            assert_eq!(Kind::of_extension(k.extension()), Some(k));
        }
    }

    #[test]
    fn an_entry_name_drops_the_folder_and_the_extension() {
        let e = Entry {
            rel: "Smart/Rusty.v2.pgsmart".into(),
            kind: Kind::Smart,
            len: 1,
            modified: None,
        };
        assert_eq!(e.name(), "Rusty.v2");
    }
}

mod livelink {
    use pigmentra_io::livelink::*;
    #[allow(unused_imports)]
    use {
        pigmentra_io::{check, check_budget, Result},
        serde_json::Value,
    };

    #[test]
    fn only_a_format_1_object_within_the_budget_is_accepted() {
        assert!(validate(br#"{"format":1,"kind":"open"}"#).is_ok());
        assert!(validate(br#"{"format":2}"#).is_err());
        assert!(validate(br#"[1]"#).is_err());
        assert!(validate(b"{").is_err());
        let big = format!("{{\"format\":1,\"x\":\"{}\"}}", "a".repeat(MAX_BYTES));
        assert!(validate(big.as_bytes()).is_err());
    }
}

mod look {
    use pigmentra_io::look::*;
    #[allow(unused_imports)]
    use {
        pigmentra_core::look::{
            LookKind, LookValue, MaterialLook, MissingImage, PlaneSource, ReceivedLook,
            TextureSource,
        },
        pigmentra_core::{Channel, ImageId},
        pigmentra_io::{check, check_budget, Error, Result},
        serde_json::{Map, Value},
    };

    fn sample() -> MaterialLook {
        let mut look = MaterialLook {
            kind: LookKind::LilToon,
            shader: "Hidden/lilToonCutoutOutline".into(),
            ..MaterialLook::default()
        };
        look.properties
            .insert("_ShadowBorder".into(), LookValue::Float(0.375));
        look.properties
            .insert("_UseShadow".into(), LookValue::Int(1));
        look.properties.insert(
            "_ShadowColor".into(),
            LookValue::Color([0.82, 0.76, 0.85, 1.0]),
        );
        look.properties.insert(
            "_MainTex_ST".into(),
            LookValue::Vector([1.0, 2.0, 0.0, 0.5]),
        );
        look.properties
            .insert("_SomeFutureProperty".into(), LookValue::Float(-3.5));
        look.textures
            .insert("_MainTex".into(), TextureSource::Channel(Channel::Color));
        look.textures.insert(
            "_ShadowStrengthMask".into(),
            TextureSource::Packed([
                PlaneSource::Channel {
                    channel: Channel::from_index(7).unwrap(),
                    component: 0,
                },
                PlaneSource::Channel {
                    channel: Channel::from_index(8).unwrap(),
                    component: 3,
                },
                PlaneSource::Zero,
                PlaneSource::One,
            ]),
        );
        look.textures.insert(
            "_MatCapTex".into(),
            TextureSource::Image(ImageId(0x0123_4567_89ab_cdef_0011_2233_4455_6677)),
        );
        look.keywords = vec!["_EMISSION".into()];
        look
    }

    #[test]
    fn round_trip_keeps_every_value() {
        let look = sample();
        let bytes = write(&look, None).unwrap();
        assert_eq!(read(&bytes).unwrap(), look);
        // 同じ設定は同じバイト列（名前の順）
        assert_eq!(write(&look, None).unwrap(), bytes);
        let standard = MaterialLook::default();
        assert_eq!(read(&write(&standard, None).unwrap()).unwrap(), standard);
    }

    #[test]
    fn the_kind_choice_round_trips_and_a_rewrite_keeps_the_received_values() {
        let mut look = sample();
        look.kind_chosen = true;
        let bytes = write(&look, None).unwrap();
        assert_eq!(read(&bytes).unwrap(), look);
        let mut received = ReceivedLook {
            look: sample(),
            ..ReceivedLook::default()
        };
        received.look.kind_chosen = false;
        let with = write_received(Some(&received), Some(&bytes))
            .unwrap()
            .unwrap();
        assert_eq!(read(&with).unwrap(), look, "利用者の設定はそのまま");
        // 利用者の設定を書き直しても受けた見た目は残る
        let mut changed = look.clone();
        changed.kind_chosen = false;
        let rewritten = write(&changed, Some(&with)).unwrap();
        assert_eq!(read(&rewritten).unwrap(), changed);
        assert_eq!(read_received(&rewritten).unwrap(), Some(received));
        assert!(has_received(&rewritten));
        assert!(!has_received(&bytes));
        // 知らないキーがあれば、受けた見た目を外してもエントリは残る
        let mut v: Value = serde_json::from_slice(
            &write_received(Some(&ReceivedLook::default()), None)
                .unwrap()
                .unwrap(),
        )
        .unwrap();
        v["futureKey"] = Value::from(1);
        let kept = write_received(None, Some(&serde_json::to_vec(&v).unwrap())).unwrap();
        assert!(kept.is_some());
        let plain = write_received(Some(&ReceivedLook::default()), None)
            .unwrap()
            .unwrap();
        assert_eq!(write_received(None, Some(&plain)).unwrap(), None);
        // 本体が読めない（形式は同じ）エントリは、受けた見た目を外しても消さない
        let mut broken: Value = serde_json::from_slice(&plain).unwrap();
        broken["properties"]["_A"] = serde_json::json!({"float": "x"});
        let kept = write_received(None, Some(&serde_json::to_vec(&broken).unwrap())).unwrap();
        assert!(kept.is_some());
    }

    #[test]
    fn unknown_keys_survive_a_rewrite() {
        let mut v: Value = serde_json::from_slice(&write(&sample(), None).unwrap()).unwrap();
        v["futureKey"] = serde_json::json!({"x": [1, 2]});
        let previous = serde_json::to_vec(&v).unwrap();
        let mut changed = sample();
        changed.kind = LookKind::Standard;
        let rewritten: Value =
            serde_json::from_slice(&write(&changed, Some(&previous)).unwrap()).unwrap();
        assert_eq!(rewritten["futureKey"], serde_json::json!({"x": [1, 2]}));
        assert_eq!(rewritten["kind"], "standard");
        assert_eq!(
            read(&serde_json::to_vec(&rewritten).unwrap()).unwrap(),
            changed
        );
    }

    #[test]
    fn malformed_and_newer_entries_are_refused() {
        let good: Value = serde_json::from_slice(&write(&sample(), None).unwrap()).unwrap();
        let refuse = |edit: &dyn Fn(&mut Value)| {
            let mut v = good.clone();
            edit(&mut v);
            read(&serde_json::to_vec(&v).unwrap()).is_err()
        };
        assert!(refuse(&|v| v["format"] = Value::from(2)));
        assert!(refuse(&|v| v["format"] = Value::from(0)));
        assert!(refuse(&|v| v["format"] = Value::from("1")));
        assert!(refuse(&|v| v["kind"] = Value::from("lilToonFur")));
        assert!(refuse(&|v| v["shader"] = Value::from(3)));
        assert!(refuse(
            &|v| v["properties"]["_A"] = serde_json::json!({"float": "x"})
        ));
        assert!(refuse(
            &|v| v["properties"]["_A"] = serde_json::json!({"color": [1, 2, 3]})
        ));
        assert!(refuse(
            &|v| v["properties"]["_A"] = serde_json::json!({"texture": 1})
        ));
        assert!(refuse(
            &|v| v["properties"]["_A"] = serde_json::json!({"int": 5_000_000_000i64})
        ));
        assert!(refuse(
            &|v| v["properties"]["_A"] = serde_json::json!({"float": 1, "int": 1})
        ));
        assert!(refuse(
            &|v| v["properties"][""] = serde_json::json!({"float": 1})
        ));
        assert!(refuse(
            &|v| v["textures"]["_T"] = serde_json::json!({"channel": 64})
        ));
        assert!(refuse(
            &|v| v["textures"]["_T"] = serde_json::json!({"channel": -1})
        ));
        assert!(refuse(
            &|v| v["textures"]["_T"] = serde_json::json!({"packed": ["zero"]})
        ));
        assert!(refuse(
            &|v| v["textures"]["_T"] = serde_json::json!({"packed": [{"channel": 0, "component": 4}, "one", "one", "one"]})
        ));
        assert!(refuse(
            &|v| v["textures"]["_T"] = serde_json::json!({"image": "00"})
        ));
        assert!(refuse(
            &|v| v["textures"]["_T"] =
                serde_json::json!({"image": "00000000000000000000000000000000"})
        ));
        assert!(refuse(
            &|v| v["textures"]["_T"] = serde_json::json!({"lut": 1})
        ));
        assert!(refuse(&|v| v["keywords"] = serde_json::json!(["A", "A"])));
        assert!(read(b"[]").is_err());
        assert!(read(b"{").is_err());
        assert!(read(&vec![b' '; MAX_BYTES + 1]).is_err());
    }

    #[test]
    fn json_numbers_are_not_rounded_through_text() {
        // f32 → f64 の JSON → f32 で同じ値に戻る（色の値・境界の値を保存で変えない）
        let mut look = MaterialLook::default();
        for (i, x) in [0.1f32, 1.0 / 3.0, 0.82, 1e-7, 123456.79, -0.0]
            .iter()
            .enumerate()
        {
            look.properties
                .insert(format!("_V{i}"), LookValue::Float(*x));
        }
        let back = read(&write(&look, None).unwrap()).unwrap();
        for (k, v) in &look.properties {
            assert_eq!(
                back.properties[k].as_f32().to_bits(),
                v.as_f32().to_bits(),
                "{k}"
            );
        }
    }
}

mod project {
    use pigmentra_io::project::*;
    #[allow(unused_imports)]
    use {
        pigmentra_io::{
            archive::split_set,
            bigdoc::{DocumentSource, SetDocument},
            check, check_budget, hash, is_hash,
            package::{part_number, Blob, Files, Limits, Package},
            valid_id, Archive, Error, NativeDocument, NativeValue, Result, Selection,
            MAX_ENTRY_BYTES, MAX_TOTAL_BYTES,
        },
        serde::{
            de::{self, MapAccess, SeqAccess, Visitor},
            Deserialize, Deserializer,
        },
        serde_json::{Map, Value},
        std::{collections::HashSet, fmt, io::Cursor, sync::Arc},
    };
    fn brush(state: &str, names: &[&str]) -> Vec<u8> {
        let mut files = pigmentra_io::archive::Files::from([(
            "state.json".into(),
            Arc::from(state.as_bytes()),
        )]);
        for n in names {
            files.insert(n.to_string(), Arc::from([0u8]));
        }
        Archive::build(
            files,
            1,
            "application/x-pigmentra-brush",
            "PIGMENTRA-BRUSH-",
        )
        .unwrap()
        .to_bytes()
        .unwrap()
    }
    #[test]
    fn portable_brush_schemas_and_external_ids_are_checked() {
        for schema in 1..=3 {
            validate_brush(
                &brush(&format!("{{\"schema\":{schema}}}"), &[]),
                &mut 0,
                &mut Vec::new(),
            )
            .unwrap();
        }
        for state in [
            "{\"schema\":4}",
            "{\"schema\":0}",
            "{\"schema\":3,\"tipId\":\"external\"}",
            "{\"schema\":3,\"textureId\":null}",
        ] {
            assert!(validate_brush(&brush(state, &[]), &mut 0, &mut Vec::new()).is_err());
        }
    }
    #[test]
    fn portable_brush_invalid_png_is_refused() {
        assert!(validate_brush(
            &brush("{\"schema\":3}", &["tip-0.png"]),
            &mut 0,
            &mut Vec::new()
        )
        .is_err());
    }
    #[test]
    fn smart_metadata_channels_repins_and_model_paths_are_checked() {
        let archive = Archive::read(include_bytes!("../fixtures/format5.pgt")).unwrap();
        let r = json(&archive.files["resources.json"], 1024 * 1024).unwrap();
        let material = r["resources"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["kind"] == "smartMaterial")
            .unwrap();
        let a = Archive::read_profile(
            &archive.files[&format!(
                "resources/{}.pgsmart",
                material["content"].as_str().unwrap()
            )],
            "application/x-pigmentra-smart",
            "PIGMENTRA-SMART-",
            1,
        )
        .unwrap();
        let info = json(&a.files["smart.json"], 65536).unwrap();
        let doc = NativeDocument::read(&a.files["layers.utpaint"]).unwrap();
        validate_smart(&info, &doc).unwrap();
        let mut bad = info.clone();
        bad["channels"] = serde_json::json!(["Future"]);
        assert!(validate_smart(&bad, &doc).is_err());
        let mut bad = info;
        bad["repin"] = serde_json::json!(["aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee"]);
        assert!(validate_smart(&bad, &doc).is_err());
    }
    #[test]
    fn decoded_resource_budget_is_bounded_without_allocating() {
        let mut budget = MAX_TOTAL_BYTES - 3;
        assert!(add_budget(&mut budget, 4).is_err());
    }
}

mod psd_composite {
    use pigmentra_io::psd::composite::*;
    #[allow(unused_imports)]
    use {
        pigmentra_core::{
            blend::{blend, clip_onto, fade, mix_rgb},
            CoreError, Rgba8,
        },
        pigmentra_io::psd::*,
        pigmentra_io::{Error, Result},
        std::sync::atomic::{AtomicBool, Ordering},
    };

    fn solid(w: u32, h: u32) -> Document {
        Document {
            width: w,
            height: h,
            layers: vec![Layer {
                id: 1,
                name: "塗り".into(),
                kind: LayerKind::SolidColor([10, 20, 30]),
                ..Layer::default()
            }],
            composite_rgba: None,
        }
    }

    /// 通過のグループにクリッピングされたレイヤーが 1 枚でもあれば、見えるかによらずグループは分離する（文書の合成と同じ）。
    #[test]
    fn a_pass_through_group_with_a_hidden_clipped_layer_is_isolated() {
        let compose = |clip: Option<bool>| {
            let mut layers = Vec::new();
            if let Some(visible) = clip {
                layers.push(Layer {
                    id: 4,
                    name: "クリッピング".into(),
                    left: 0,
                    top: 0,
                    width: 1,
                    height: 1,
                    visible,
                    clipping: true,
                    pixels_rgba: vec![0, 255, 255, 255],
                    ..Layer::default()
                });
            }
            layers.push(Layer {
                id: 3,
                name: "グループ".into(),
                blend_mode: BlendMode::PassThrough,
                kind: LayerKind::Group {
                    children: vec![
                        Layer {
                            id: 5,
                            kind: LayerKind::Adjustment(Adjustment::Invert),
                            ..Layer::default()
                        },
                        Layer {
                            id: 6,
                            width: 1,
                            height: 1,
                            pixels_rgba: vec![0, 255, 0, 255],
                            ..Layer::default()
                        },
                    ],
                    divider_id: 7,
                },
                ..Layer::default()
            });
            layers.push(Layer {
                id: 1,
                width: 2,
                height: 1,
                pixels_rgba: vec![200, 0, 0, 255, 0, 0, 255, 255],
                ..Layer::default()
            });
            composite(&Document {
                width: 2,
                height: 1,
                layers,
                composite_rgba: None,
            })
        };
        // 帯の外（右の青）: クリッピングが無ければ反転し、あれば（非表示でも）分離して反転しない
        assert_eq!(compose(None)[4..8], [255, 255, 0, 255]);
        assert_eq!(compose(Some(false))[4..8], [0, 0, 255, 255]);
        assert_eq!(compose(Some(true))[4..8], [0, 0, 255, 255]);
        // 帯の中（左）は、どれも反転した緑（分離しても中の調整は効く）
        for clip in [None, Some(false)] {
            assert_eq!(compose(clip)[..4], [255, 0, 255, 255]);
        }
    }

    /// 取消の確かめは 1 行ごと。止めた行より先は評価しない（大きなキャンバスで、取消が効かない時間を作らない）。
    #[test]
    fn the_cancel_check_runs_before_every_row_and_stops_the_work() {
        let d = solid(8, 20);
        let mut rows = 0;
        let full = composite_with(&d, || {
            rows += 1;
            Ok(())
        })
        .unwrap();
        assert_eq!(rows, 20);
        assert_eq!(full, composite(&d));
        assert_eq!(&full[..4], [10, 20, 30, 255]);

        let mut rows = 0;
        let flag = AtomicBool::new(false);
        let err = composite_with(&d, || {
            rows += 1;
            if rows == 5 {
                flag.store(true, Ordering::Relaxed);
            }
            if flag.load(Ordering::Relaxed) {
                Err(Error::Core(CoreError::Cancelled))
            } else {
                Ok(())
            }
        })
        .unwrap_err();
        assert!(matches!(err, Error::Core(CoreError::Cancelled)), "{err}");
        assert_eq!(rows, 5, "旗が立った行で止まる");
    }

    #[test]
    fn a_raised_flag_stops_before_any_pixel_and_no_flag_never_stops() {
        let d = solid(64, 64);
        let flag = AtomicBool::new(true);
        assert!(matches!(
            composite_cancellable(&d, Some(&flag)),
            Err(Error::Core(CoreError::Cancelled))
        ));
        flag.store(false, Ordering::Relaxed);
        assert_eq!(
            composite_cancellable(&d, Some(&flag)).unwrap(),
            composite(&d)
        );
    }
}

mod psd_read {
    use pigmentra_io::psd::read::*;
    #[allow(unused_imports)]
    use {
        pigmentra_io::psd::import::{self, CopyState},
        pigmentra_io::psd::{binary::Reader, *},
        pigmentra_io::{check, check_budget, Error, Result},
        std::collections::HashSet,
        std::io::Read,
        std::sync::atomic::AtomicBool,
    };

    fn state(limits: &Limits) -> State<'_> {
        State {
            limits,
            cancel: None,
            notes: Vec::new(),
            unsupported: false,
            metadata: 0,
            pixels: 0,
            omitted: Vec::new(),
            key: [0; 4],
            copy: None,
        }
    }
    fn record(brit: Option<(i16, i16, bool)>, cged: Option<CgedRecord>) -> Record {
        Record {
            layer: Layer::default(),
            channels: Vec::new(),
            section: -1,
            section_key: None,
            subtype: 0,
            unknown_section: false,
            adjustment_seen: false,
            fill_seen: false,
            protection: 0,
            fill_opacity: 255,
            vector_mask: false,
            brightness: BrightnessRecords {
                brit: brit.map(|(brightness, contrast, lab_only)| BritRecord {
                    brightness,
                    contrast,
                    lab_only,
                }),
                cged,
                failed: None,
                at: (10, 20),
            },
        }
    }
    fn cged(brightness: i64, contrast: i64) -> CgedRecord {
        CgedRecord {
            version: 1,
            brightness,
            contrast,
            lab: false,
            use_legacy: false,
            auto: false,
        }
    }
    /// 解決した結果: 調整にできたか（できなければ保護の診断が付く）。
    fn resolved(mut rec: Record) -> (Option<Adjustment>, bool) {
        let limits = Limits::default();
        let mut s = state(&limits);
        resolve_brightness_contrast(&mut rec, &mut s);
        match rec.layer.kind {
            LayerKind::Adjustment(a) => (Some(a), s.unsupported),
            _ => (None, s.unsupported),
        }
    }

    #[test]
    fn brightness_and_contrast_need_the_new_record_and_agree_with_the_old_one() {
        // 新しい式の記録だけ（Photoshop の新しい書き方）・両方が同じ値（このツールの書き方）は調整になる
        for brit in [None, Some((-37, 81, false))] {
            let (a, unsupported) = resolved(record(brit, Some(cged(-37, 81))));
            assert_eq!(
                a,
                Some(Adjustment::BrightnessContrast {
                    brightness: -37,
                    contrast: 81
                })
            );
            assert!(!unsupported);
        }
        // 旧式の brit だけ・どちらも無い・読めなかった記録がある
        assert_eq!(resolved(record(Some((10, 10, false)), None)), (None, true));
        assert_eq!(resolved(record(None, None)), (None, false));
        let mut broken = record(None, Some(cged(1, 1)));
        broken.brightness.failed = Some("壊れている".into());
        assert_eq!(resolved(broken), (None, true));
        // 食い違い・Lab・旧式・自動・版・範囲外は保護する
        assert_eq!(
            resolved(record(Some((10, 10, false)), Some(cged(11, 10)))),
            (None, true)
        );
        assert_eq!(
            resolved(record(Some((10, 10, true)), Some(cged(10, 10)))),
            (None, true)
        );
        for edit in [
            |c: &mut CgedRecord| c.lab = true,
            |c: &mut CgedRecord| c.use_legacy = true,
            |c: &mut CgedRecord| c.auto = true,
            |c: &mut CgedRecord| c.version = 2,
        ] {
            let mut c = cged(5, 5);
            edit(&mut c);
            assert_eq!(resolved(record(None, Some(c))), (None, true));
        }
        for (b, c) in [(151, 0), (-151, 0), (0, 101), (0, -51)] {
            assert_eq!(
                resolved(record(None, Some(cged(b, c)))),
                (None, true),
                "{b} {c}"
            );
        }
        for (b, c) in [(150, 100), (-150, -50)] {
            assert!(
                resolved(record(None, Some(cged(b, c)))).0.is_some(),
                "{b} {c}"
            );
        }
    }

    #[test]
    fn the_curves_extra_must_repeat_the_base_curves() {
        let base: [Vec<[u8; 2]>; 4] = [
            vec![[0, 0], [100, 120], [255, 255]],
            vec![[0, 0], [255, 255]],
            vec![[0, 0], [255, 255]],
            vec![[0, 0], [255, 255]],
        ];
        // 項目は チャンネル番号・点の数・点（出力・入力）
        let extra = |version: u16, items: &[(u16, &[[u8; 2]])]| {
            let mut b = Vec::new();
            b.extend(b"Crv ");
            b.extend(version.to_be_bytes());
            b.extend((items.len() as u32).to_be_bytes());
            for (channel, points) in items {
                b.extend(channel.to_be_bytes());
                b.extend((points.len() as u16).to_be_bytes());
                for [input, output] in *points {
                    b.extend(u16::from(*output).to_be_bytes());
                    b.extend(u16::from(*input).to_be_bytes());
                }
            }
            b
        };
        let same = extra(4, &[(0, &base[0]), (1, &base[1])]);
        assert!(curves_extra_matches(&same, 0xf, &base));
        // 末尾の余白は許す
        let mut padded = same.clone();
        padded.extend([0, 0]);
        assert!(curves_extra_matches(&padded, 0xf, &base));
        // 点が違う・版が違う・チャンネルが無い・壊れている
        let other = extra(4, &[(0, &[[0, 0], [100, 121], [255, 255]])]);
        assert!(!curves_extra_matches(&other, 0xf, &base));
        assert!(!curves_extra_matches(
            &extra(5, &[(0, &base[0])]),
            0xf,
            &base
        ));
        assert!(!curves_extra_matches(
            &extra(4, &[(0, &base[0])]),
            0xe,
            &base
        ));
        assert!(!curves_extra_matches(&same[..same.len() - 3], 0xf, &base));
        assert!(!curves_extra_matches(b"XXXXrest", 0xf, &base));
    }

    /// PackBits で 1 行を詰める（3 つ以上続く値は繰り返し、ほかは直書き。どちらも 128 まで）。
    fn pack(row: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut i = 0;
        while i < row.len() {
            let mut run = 1;
            while i + run < row.len() && row[i + run] == row[i] && run < 128 {
                run += 1;
            }
            if run >= 3 {
                out.push((257 - run) as u8);
                out.push(row[i]);
                i += run;
                continue;
            }
            let start = i;
            while i < row.len() && i - start < 128 {
                if i + 2 < row.len() && row[i] == row[i + 1] && row[i] == row[i + 2] {
                    break;
                }
                i += 1;
            }
            out.push((i - start - 1) as u8);
            out.extend_from_slice(&row[start..i]);
        }
        out
    }

    /// RLE のチャンネル（圧縮の番号・行の長さの表・行）。rows は詰めた行。
    fn rle(rows: &[Vec<u8>]) -> Vec<u8> {
        let mut out = vec![0, 1];
        for r in rows {
            out.extend((r.len() as u16).to_be_bytes());
        }
        for r in rows {
            out.extend(r);
        }
        out
    }

    fn packed_rows(w: usize, h: usize) -> Vec<Vec<u8>> {
        let mut seed = 0x9e37_79b9u32;
        (0..h)
            .map(|y| {
                let row: Vec<u8> = (0..w)
                    .map(|x| {
                        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                        if (x / 5 + y) % 3 == 0 {
                            (y * 3) as u8
                        } else {
                            (seed >> 24) as u8
                        }
                    })
                    .collect();
                let mut p = pack(&row);
                if y % 4 == 1 {
                    // 何もしない印（-128）も読み飛ばす
                    p.insert(0, 0x80);
                }
                p
            })
            .collect()
    }

    /// 行ごとに並べる復号（`decode_rows`）が、1 本ずつの `decode` と同じ値を書き、同じ誤り（文まで）を返す。壊れ方が 2 つあれば、
    /// `decode` が先に出会うほう（上の行・行の切り出し・末尾の余り）。
    #[test]
    fn decoding_rows_in_parallel_matches_decoding_in_order() {
        let (w, h) = (37usize, 23usize);
        let good = packed_rows(w, h);
        let bad_row = |rows: &mut Vec<Vec<u8>>, y: usize, longer: bool| {
            if longer {
                rows[y].extend([0, 7]);
            } else {
                rows[y] = pack(&vec![1; w - 2]);
            }
        };
        let mut cases: Vec<(&str, Vec<u8>)> = vec![("good", rle(&good))];
        for (name, edits) in [
            ("long", vec![(5, true)]),
            ("short", vec![(9, false)]),
            ("two", vec![(12, true), (4, false)]),
            ("last", vec![(22, false)]),
        ] {
            let mut rows = good.clone();
            for (y, longer) in edits {
                bad_row(&mut rows, y, longer);
            }
            cases.push((name, rle(&rows)));
        }
        // 表は行の長さを大きく言うが、データが足りない（15 行目で切り出せない）。上の行が壊れていればそちらが先
        for bad in [None, Some(3), Some(18)] {
            let mut rows = good.clone();
            if let Some(y) = bad {
                bad_row(&mut rows, y, true);
            }
            let mut bytes = rle(&rows);
            let at = 2 + 15 * 2;
            let n = u16::from_be_bytes([bytes[at], bytes[at + 1]]) + 2000;
            bytes[at..at + 2].copy_from_slice(&n.to_be_bytes());
            cases.push(("cut", bytes));
        }
        // 末尾の余り（上の行が壊れていればそちらが先）
        for bad in [None, Some(20)] {
            let mut rows = good.clone();
            if let Some(y) = bad {
                bad_row(&mut rows, y, false);
            }
            let mut bytes = rle(&rows);
            bytes.extend([1, 2, 3]);
            cases.push(("tail", bytes));
        }
        // 直書きの途中で行が終わる（行の中の位置つきの誤り）
        let mut rows = good.clone();
        rows[7] = vec![10, 1, 2];
        cases.push(("literal", rle(&rows)));
        // 表が切れている・無圧縮（長さが合う・合わない）・未対応の圧縮・空
        cases.push(("table", rle(&good)[..20].to_vec()));
        let raw: Vec<u8> = (0..w * h).map(|i| (i * 7) as u8).collect();
        cases.push(("raw", [vec![0, 0], raw.clone()].concat()));
        cases.push(("raw short", [vec![0, 0], raw[1..].to_vec()].concat()));
        cases.push(("zip", vec![0, 2, 1, 2, 3]));
        cases.push(("empty", vec![0]));
        let limits = Limits::default();
        for threads in [1, 4] {
            let pool = rayon::ThreadPoolBuilder::new()
                .num_threads(threads)
                .build()
                .unwrap();
            for (name, bytes) in &cases {
                for (component, stride) in [(0, 1), (2, 4)] {
                    let mut expected = vec![0xa5u8; w * h * stride];
                    let mut got = expected.clone();
                    let mut s = state(&limits);
                    let e = decode(
                        Reader::lenient(bytes),
                        w as u32,
                        h as u32,
                        &mut expected,
                        component,
                        stride,
                        &mut s,
                    );
                    let mut s2 = state(&limits);
                    let g = pool.install(|| {
                        decode_rows(
                            Reader::lenient(bytes),
                            w as u32,
                            h as u32,
                            &mut got,
                            component,
                            stride,
                            &mut s2,
                        )
                    });
                    assert_eq!(
                        format!("{g:?}"),
                        format!("{e:?}"),
                        "{name} {stride} {threads}"
                    );
                    assert_eq!(s2.notes, s.notes, "{name}");
                    if e.is_ok() {
                        assert!(got == expected, "{name} {stride} {threads}");
                    }
                    // 画素を書かずに確かめる形も、同じ誤り・知らせ（行を並べる道と 1 本の道の両方）。場所は ZIP など 1 本ずつ
                    // 復号するときだけ取る
                    for parallel_from in [0, usize::MAX] {
                        let (mut plane, mut s3) = (Vec::new(), state(&limits));
                        let c = pool.install(|| {
                            check_rows_from(
                                Reader::lenient(bytes),
                                w as u32,
                                h as u32,
                                &mut plane,
                                &mut s3,
                                parallel_from,
                            )
                        });
                        let what = format!("{name} {threads} {parallel_from}");
                        assert_eq!(format!("{c:?}"), format!("{e:?}"), "{what}");
                        assert_eq!(s3.notes, s.notes, "{what}");
                        let decoded_in_order = bytes.len() >= 2 && bytes[1] > 1;
                        assert_eq!(plane.is_empty(), !decoded_in_order, "{what}");
                    }
                }
            }
        }
        assert!(
            cases.iter().filter(|(n, _)| *n == "good").count() == 1
                && decode_rows(
                    Reader::lenient(&cases[0].1),
                    w as u32,
                    h as u32,
                    &mut vec![0; w * h],
                    0,
                    1,
                    &mut state(&limits)
                )
                .is_ok(),
            "壊れていない並びは読める"
        );
    }
}

mod psd_verified {
    use pigmentra_io::psd::verified::*;
    use std::sync::atomic::{AtomicU32, Ordering};
    #[allow(unused_imports)]
    use {
        pigmentra_core::Document as CoreDocument,
        pigmentra_io::psd::{
            verify_stream, Compression, ExportControl, ExportError, ExportPlan, Written,
        },
        pigmentra_io::Error,
        std::cell::Cell,
        std::fs::{self, File, OpenOptions},
        std::io::{self, BufReader, BufWriter, Seek, SeekFrom, Write},
        std::path::{Path, PathBuf},
        std::sync::atomic::AtomicBool,
    };

    struct Dir(PathBuf);
    impl Dir {
        fn new(tag: &str) -> Dir {
            static N: AtomicU32 = AtomicU32::new(0);
            let p = std::env::temp_dir().join(format!(
                "pigmentra-io-psd-verified-{tag}-{}-{}",
                std::process::id(),
                N.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir_all(&p).unwrap();
            Dir(p)
        }
        fn files(&self) -> Vec<String> {
            let mut v: Vec<String> = fs::read_dir(&self.0)
                .unwrap()
                .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .collect();
            v.sort();
            v
        }
    }
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn painted() -> (CoreDocument, ExportPlan) {
        let mut doc = CoreDocument::new(16, 16).unwrap();
        let layer = doc.add_layer("下絵").unwrap();
        for y in 0..8 {
            for x in 0..8 {
                let color = pigmentra_core::Rgba8 {
                    r: 200,
                    g: 10 * x as u8,
                    b: 10,
                    a: 255,
                };
                doc.set_pixel(layer, x, y, color).unwrap();
            }
        }
        let plan = pigmentra_io::psd::plan_export(
            &doc,
            &pigmentra_io::psd::ExportOptions::new(
                pigmentra_core::Channel::Color,
                pigmentra_io::psd::ExportMode::Bake,
            ),
            &ExportControl::default(),
        )
        .unwrap();
        (doc, plan)
    }

    /// 前は一時ファイルの名前が 255 バイトを超え、置き先は作れるのに「一時ファイルを作れません」で失敗した名前。
    #[cfg(unix)]
    #[test]
    fn a_verified_psd_with_a_name_near_the_os_limit_is_written() {
        let dir = Dir::new("long");
        let (doc, plan) = painted();
        let ctl = ExportControl::default();
        for name in ["a".repeat(251) + ".psd", "あ".repeat(83) + ".psd"] {
            let path = dir.0.join(&name);
            write_verified(&path, &plan, &doc, &ctl, Commit::CreateNew).unwrap();
            write_verified(&path, &plan, &doc, &ctl, Commit::Replace).unwrap();
            assert_eq!(dir.files(), std::slice::from_ref(&name));
            fs::remove_file(&path).unwrap();
        }
    }

    #[test]
    fn a_verified_psd_replaces_the_old_file_and_leaves_no_temp_file() {
        let dir = Dir::new("replace");
        let path = dir.0.join("a.psd");
        fs::write(&path, b"old").unwrap();
        let (doc, plan) = painted();
        let len = write_verified(
            &path,
            &plan,
            &doc,
            &ExportControl::default(),
            Commit::Replace,
        )
        .unwrap();
        assert_eq!(fs::metadata(&path).unwrap().len(), len);
        assert_eq!(dir.files(), ["a.psd"]);
        let verified = verify_stream(&mut File::open(&path).unwrap(), None).unwrap();
        assert_eq!(verified.bytes, len);
    }

    #[test]
    fn create_new_fails_when_the_file_exists_and_changes_nothing() {
        let dir = Dir::new("create");
        let path = dir.0.join("a.psd");
        let (doc, plan) = painted();
        write_verified(
            &path,
            &plan,
            &doc,
            &ExportControl::default(),
            Commit::CreateNew,
        )
        .unwrap();
        let first = fs::read(&path).unwrap();
        assert_eq!(dir.files(), ["a.psd"], "一時ファイルは消える");
        let err = write_verified(
            &path,
            &plan,
            &doc,
            &ExportControl::default(),
            Commit::CreateNew,
        )
        .unwrap_err();
        assert!(matches!(err, WriteError::Exists), "{err:?}");
        assert_eq!(fs::read(&path).unwrap(), first);
        assert_eq!(dir.files(), ["a.psd"]);
    }

    #[test]
    fn a_read_back_that_does_not_match_is_not_committed() {
        let dir = Dir::new("mismatch");
        let path = dir.0.join("a.psd");
        fs::write(&path, b"old").unwrap();
        let (doc, plan) = painted();
        // 書いたあと、確かめる前に統合画像の最後の 1 バイトを変える（読み戻しか照らし合わせのどちらかで断る）
        let written = std::cell::Cell::new(None);
        let err = stage_with(
            &path,
            |out| {
                written.set(Some(
                    plan.write_psd(&doc, &ExportControl::default(), out, Compression::Rle)
                        .map_err(WriteError::Write)?,
                ));
                Ok(())
            },
            |temp, file| {
                let len = file.metadata().unwrap().len();
                file.seek(SeekFrom::Start(len - 1)).unwrap();
                let mut last = [0u8];
                std::io::Read::read_exact(file, &mut last).unwrap();
                file.seek(SeekFrom::Start(len - 1)).unwrap();
                file.write_all(&[last[0] ^ 0x01]).unwrap();
                file.seek(SeekFrom::Start(0)).unwrap();
                check_written(temp, file, written.get().unwrap(), None)
            },
            |e| e,
        )
        .unwrap_err();
        assert!(
            matches!(err, WriteError::Mismatch | WriteError::ReadBack(_)),
            "{err:?}"
        );
        assert_eq!(fs::read(&path).unwrap(), b"old", "確定しない");
        assert_eq!(dir.files(), ["a.psd"], "一時ファイルは消える");
    }

    #[test]
    fn a_folder_is_not_a_destination() {
        let dir = Dir::new("folder");
        let folder = dir.0.join("f.psd");
        fs::create_dir(&folder).unwrap();
        let (doc, plan) = painted();
        let err = write_verified(
            &folder,
            &plan,
            &doc,
            &ExportControl::default(),
            Commit::Replace,
        )
        .unwrap_err();
        assert!(matches!(err, WriteError::NotAFile), "{err:?}");
        assert_eq!(dir.files(), ["f.psd"]);
    }

    /// 照合を別の読みで行う形（読み戻してから、先頭に戻ってファイルをもう 1 度読み、CRC-32 と長さを照らす）。
    fn check_twice(file: &mut File, written: Written) -> Result<(), WriteError> {
        file.seek(SeekFrom::Start(0)).unwrap();
        let mut reader = BufReader::with_capacity(256 * 1024, &mut *file);
        let verified = verify_stream(&mut reader, None).map_err(WriteError::ReadBack)?;
        if verified.bytes != written.bytes || verified.layers != written.layers {
            return Err(WriteError::Mismatch);
        }
        file.seek(SeekFrom::Start(0)).unwrap();
        if written
            .checksum
            .matches(file, None)
            .map_err(WriteError::Compare)?
        {
            Ok(())
        } else {
            Err(WriteError::Mismatch)
        }
    }

    /// 段（どこで断ったか）と理由。
    fn outcome(r: &Result<(), WriteError>) -> String {
        match r {
            Ok(()) => "ok".into(),
            Err(WriteError::ReadBack(e)) => format!("read back: {e:?}"),
            Err(WriteError::Compare(e)) => format!("compare: {e:?}"),
            Err(WriteError::Mismatch) => "mismatch".into(),
            Err(e) => format!("other: {e:?}"),
        }
    }

    /// 書いた PSD のバイト列と、書いた記録。
    fn written_bytes(doc: &CoreDocument, plan: &ExportPlan) -> (Vec<u8>, Written) {
        let mut out = std::io::Cursor::new(Vec::new());
        let written = plan
            .write_psd(doc, &ExportControl::default(), &mut out, Compression::Rle)
            .unwrap();
        (out.into_inner(), written)
    }

    /// 化けたヘッダーの寸法・レイヤーの矩形が大きなキャンバスを言っても、読み戻しはその大きさの場所を先に取らずに断る（ファイルの残りに入らない
    /// 統合画像・チャンネルは、確保の前に断る。確かめは画素を持たずに行を展開する）。
    #[test]
    fn a_corrupted_size_is_refused_without_reserving_room_for_it() {
        let (doc, plan) = painted();
        let (bytes, written) = written_bytes(&doc, &plan);
        let be = |at: usize| u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
        // 最初のレイヤーの記録（上・左・下・右）: ヘッダー 26 バイト・色モードデータ・画像リソースのあと、2 つの長さとレイヤーの数
        let mut at = 26;
        for _ in 0..2 {
            at += 4 + be(at);
        }
        let record = at + 4 + 4 + 2;
        let cases: [&[(usize, u32)]; 6] = [
            // 高さ・幅の上の桁の 1 ビット（2^30 を超える）・u32 の最大・形式の上限ちょうど
            &[(14, (1 << 30) | 16)],
            &[(18, (1 << 30) | 16)],
            &[(14, u32::MAX), (18, u32::MAX)],
            &[(14, 30000), (18, 30000)],
            &[(14, 30001)],
            // レイヤーの矩形（下・右）を形式の上限まで
            &[(record + 8, 30000), (record + 12, 30000)],
        ];
        let dir = Dir::new("size");
        let path = dir.0.join("a.psd");
        for edits in cases {
            let mut b = bytes.clone();
            for &(at, v) in edits {
                b[at..at + 4].copy_from_slice(&v.to_be_bytes());
            }
            let err = verify_stream(&mut std::io::Cursor::new(&b), None).unwrap_err();
            assert!(matches!(err, Error::InvalidData(_)), "{edits:?}: {err:?}");
            fs::write(&path, &b).unwrap();
            let mut file = OpenOptions::new().read(true).open(&path).unwrap();
            let checked = check_written(&path, &mut file, written, None);
            assert!(
                matches!(checked, Err(WriteError::ReadBack(Error::InvalidData(_)))),
                "{edits:?}: {checked:?}"
            );
        }
    }

    /// 読み戻しの読みで照合も数える形が、壊れた書き込みを、ファイルをもう 1 度読む形と同じ段・同じ理由で断る。小さな PSD の全部のバイトを
    /// 1 つずつ化けさせる（読み戻しが飛ばす区間・書き直した先頭・レイヤーの画素・統合画像のどれも）。長い・短いファイルも。
    #[test]
    fn the_single_read_check_refuses_every_corruption_like_the_two_read_check() {
        let dir = Dir::new("flip");
        let path = dir.0.join("a.psd");
        let (doc, plan) = painted();
        let (bytes, written) = written_bytes(&doc, &plan);
        let mut file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .open(&path)
            .unwrap();
        let mut put = |b: &[u8]| {
            file.set_len(0).unwrap();
            file.seek(SeekFrom::Start(0)).unwrap();
            file.write_all(b).unwrap();
            let one = outcome(&check_written(&path, &mut file, written, None));
            let two = outcome(&check_twice(&mut file, written));
            (one, two)
        };
        let (one, two) = put(&bytes);
        assert_eq!((one.as_str(), two.as_str()), ("ok", "ok"));
        let mut refused = 0;
        // 高さ・幅の上の桁の化けも（大きな寸法は、統合画像の場所を取る前に断る）
        for i in 0..bytes.len() {
            // 下の桁と上の桁を交互に（長さの欄の符号の桁も化けさせる）
            let bit = if i % 2 == 0 { 0x01u8 } else { 0x80 };
            let mut b = bytes.clone();
            b[i] ^= bit;
            let (one, two) = put(&b);
            assert_eq!(one, two, "{i} バイト目の {bit:#x}");
            assert_ne!(one, "ok", "{i} バイト目の {bit:#x}: 化けを見逃した");
            refused += 1;
        }
        for b in [
            [bytes.clone(), vec![0]].concat(),
            [bytes.clone(), vec![7; 300 * 1024]].concat(),
            bytes[..bytes.len() - 1].to_vec(),
        ] {
            let (one, two) = put(&b);
            assert_eq!(one, two, "{} バイト", b.len());
            assert_ne!(one, "ok");
        }
        assert_eq!(refused, bytes.len());
    }

    /// 大きめの PSD（読みの緩衝を何度もまたぐ・緩衝より大きな読み）でも、化けた所によらず同じ断り。読み戻しが飛ばす区間（画像リソース）を含む。
    #[test]
    fn the_single_read_check_matches_on_a_larger_file() {
        let dir = Dir::new("large");
        let path = dir.0.join("a.psd");
        let mut doc = CoreDocument::new(700, 500).unwrap();
        for k in 0..3u32 {
            let layer = doc.add_layer(&format!("l{k}")).unwrap();
            for y in (0..500).step_by(3) {
                for x in (k * 40..700).step_by(2) {
                    let v = (x * 7 + y * 13 + k * 31) as u8;
                    doc.set_pixel(
                        layer,
                        x,
                        y,
                        pigmentra_core::Rgba8::new(v, v ^ 0x55, 200, 255),
                    )
                    .unwrap();
                }
            }
        }
        let plan = pigmentra_io::psd::plan_export(
            &doc,
            &pigmentra_io::psd::ExportOptions::new(
                pigmentra_core::Channel::Color,
                pigmentra_io::psd::ExportMode::Bake,
            ),
            &ExportControl::default(),
        )
        .unwrap();
        let (bytes, written) = written_bytes(&doc, &plan);
        assert!(bytes.len() > 512 * 1024, "{}", bytes.len());
        let mut file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .open(&path)
            .unwrap();
        file.write_all(&bytes).unwrap();
        assert!(check_written(&path, &mut file, written, None).is_ok());
        let cancel = AtomicBool::new(true);
        let cancelled = check_written(&path, &mut file, written, Some(&cancel));
        assert!(
            matches!(
                &cancelled,
                Err(WriteError::ReadBack(pigmentra_io::Error::Core(
                    pigmentra_core::CoreError::Cancelled
                )))
            ),
            "{cancelled:?}"
        );
        let step = bytes.len() / 97;
        for i in (0..bytes.len())
            .step_by(step)
            .chain([30, 34, 40, bytes.len() - 1])
        {
            file.seek(SeekFrom::Start(i as u64)).unwrap();
            file.write_all(&[bytes[i] ^ 0x10]).unwrap();
            let one = outcome(&check_written(&path, &mut file, written, None));
            let two = outcome(&check_twice(&mut file, written));
            assert_eq!(one, two, "{i} バイト目");
            assert_ne!(one, "ok", "{i} バイト目");
            file.seek(SeekFrom::Start(i as u64)).unwrap();
            file.write_all(&[bytes[i]]).unwrap();
        }
        assert!(check_written(&path, &mut file, written, None).is_ok());
    }
}

mod psd_write {
    use pigmentra_io::psd::write::*;
    #[allow(unused_imports)]
    use {
        pigmentra_io::psd::{binary::Emit, *},
        pigmentra_io::{check, check_budget, Error, Result},
        std::borrow::Cow,
        std::collections::HashSet,
        std::io::{Seek, SeekFrom, Write},
        std::sync::atomic::{AtomicBool, Ordering},
    };

    /// PackBits の復号（PSD の仕様どおり。-128 は何もしない）。
    fn unpack(data: &[u8], width: usize) -> Vec<u8> {
        let mut out = Vec::new();
        let mut i = 0;
        while i < data.len() {
            let control = data[i] as i8;
            i += 1;
            match control {
                -128 => {}
                0..=127 => {
                    let n = control as usize + 1;
                    out.extend_from_slice(&data[i..i + n]);
                    i += n
                }
                _ => {
                    let n = 1 - i16::from(control);
                    out.extend(std::iter::repeat_n(data[i], n as usize));
                    i += 1
                }
            }
        }
        assert_eq!(out.len(), width, "行は幅ちょうどに戻る");
        out
    }

    fn round_trip(row: &[u8]) -> usize {
        let mut packed = Vec::new();
        packbits_row(row, &mut packed);
        assert_eq!(unpack(&packed, row.len()), row);
        packed.len()
    }

    #[test]
    fn packbits_rows_decode_back_for_runs_and_literals_at_every_boundary() {
        // 繰り返しの長さ（1・2・3 の境目と 128 の境目）× 前後の並び
        for run in [1usize, 2, 3, 4, 126, 127, 128, 129, 130, 255, 256, 257, 300] {
            for (before, after) in [(0, 0), (1, 0), (0, 1), (2, 3), (127, 128), (130, 5)] {
                let mut row: Vec<u8> = (0..before).map(|i| (i * 7 + 1) as u8 | 1).collect();
                row.extend(std::iter::repeat_n(0xaa, run));
                row.extend((0..after).map(|i| (i * 11 + 3) as u8 & 0x7e));
                round_trip(&row);
            }
        }
        // 長い並び（128 を超える）・交互・全部同じ・1 画素・空
        let mut seed = 9u32;
        let random: Vec<u8> = (0..1000)
            .map(|_| {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                (seed >> 24) as u8
            })
            .collect();
        round_trip(&random);
        round_trip(&(0..1000).map(|i| (i % 2) as u8).collect::<Vec<_>>());
        round_trip(&[5; 1000]);
        round_trip(&[5]);
        round_trip(&[]);
        // 乱数は 128 画素ごとに 1 バイト増えるだけ
        assert!(round_trip(&random) <= random.len() + random.len() / 128 + 1);
        // 単色の行は 128 画素ごとに 2 バイト
        assert_eq!(round_trip(&[5; 1000]), 2 * 1000usize.div_ceil(128));
    }
}

mod store {
    use pigmentra_io::store::*;
    use pigmentra_io::{hash, Thresholds};
    #[cfg(all(unix, target_os = "linux", target_env = "gnu"))]
    use std::os::unix::ffi::OsStrExt;
    use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
    #[allow(unused_imports)]
    use {
        pigmentra_io::atomic::{
            is_busy, is_leftover_name, pending_name, retry_busy, retry_busy_within, BUSY_BUDGET,
        },
        pigmentra_io::{
            check, is_hash,
            package::{file_digest, release_at, Limits, Package},
            Error, Project, Result,
        },
        std::{
            cmp::Ordering as Cmp,
            fs::{self, File, OpenOptions, TryLockError},
            io::{self, Read, Write},
            path::{Path, PathBuf},
            time::{Duration, SystemTime, UNIX_EPOCH},
        },
    };
    /// 試験の作業フォルダの通し番号。
    static NEXT: AtomicU64 = AtomicU64::new(0);
    struct Scratch(PathBuf);
    impl Scratch {
        fn new() -> Self {
            let p = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/io-save-tests")
                .join(format!(
                    "{}-{}",
                    std::process::id(),
                    NEXT.fetch_add(1, Ordering::Relaxed)
                ));
            fs::create_dir_all(&p).unwrap();
            Self(p)
        }
        fn file(&self) -> PathBuf {
            self.0.join("sample.pgt")
        }
        fn lock(&self) -> PathBuf {
            self.0.join(".sample.pgt.save.lock~")
        }
        fn backups(&self) -> PathBuf {
            self.0.join("sample.pgt-backups~")
        }
        /// フォルダー直下の名前（並べ替え済み）。何も残っていないことの確認に使う。
        fn names(&self) -> Vec<String> {
            let mut names: Vec<String> = self
                .0
                .read_dir()
                .unwrap()
                .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .collect();
            names.sort();
            names
        }
        /// 保存が残してはいけないもの（一時ファイルとロック）。
        fn leftovers(&self) -> Vec<String> {
            self.names()
                .into_iter()
                .filter(|n| n.ends_with("pending~") || n.ends_with(".save.lock~"))
                .collect()
        }
        /// 退避したものの名前（新しい順）。
        fn kept_names(&self) -> Vec<String> {
            backups(&self.file())
                .unwrap()
                .iter()
                .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
                .collect()
        }
        /// 退避したものの中身（新しい順）。
        fn kept(&self) -> Vec<Vec<u8>> {
            backups(&self.file())
                .unwrap()
                .iter()
                .map(|p| fs::read(p).unwrap())
                .collect()
        }
        /// 退避のフォルダーの中の名前（並べ替え済み。退避と関係の無いものも含む）。
        fn backup_dir_names(&self) -> Vec<String> {
            let mut names: Vec<String> = fs::read_dir(self.backups())
                .unwrap()
                .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .collect();
            names.sort();
            names
        }
    }
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    const ORIGINAL: &[u8] = include_bytes!("../fixtures/format1.pgt");
    fn project() -> Project {
        Project::read(ORIGINAL).unwrap()
    }
    /// レイヤーの名前だけを変えた別の版（保存するとバイト列が変わる）。
    fn changed(p: &Project, name: &str) -> Project {
        let d = p.sets()[0]
            .document
            .with_value(
                "layers[0].name",
                pigmentra_io::NativeValue::Text(name.into()),
            )
            .unwrap();
        p.with_document(&p.sets()[0].id, &d).unwrap()
    }
    /// バイト列の一致。外れたときに全バイトを出さず、長さとハッシュだけを出す。
    #[track_caller]
    fn assert_bytes(actual: &[u8], expected: &[u8], what: &str) {
        assert!(
            actual == expected,
            "{what}: 長さ {} と {}、SHA-256 {} と {}",
            actual.len(),
            expected.len(),
            hash(actual),
            hash(expected)
        );
    }
    /// 指定の段で保存に失敗を注入する。
    fn fail_at(point: &'static str) -> impl FnMut(&str) -> Result<()> {
        move |phase| {
            if phase == point {
                Err(Error::InvalidData("注入した保存障害".into()))
            } else {
                Ok(())
            }
        }
    }
    trait SaveTargetTestExt {
        fn save_inner(
            &mut self,
            project: &Project,
            phase: impl FnMut(&str) -> Result<()>,
        ) -> Result<FileStamp>;
        fn save_locking(
            &mut self,
            project: &Project,
            try_lock: impl FnMut(&File) -> std::result::Result<(), TryLockError>,
            phase: impl FnMut(&str) -> Result<()>,
        ) -> Result<FileStamp>;
        fn save_moving(
            &mut self,
            project: &Project,
            move_new: impl FnMut(&Path, &Path) -> io::Result<Moved>,
            phase: impl FnMut(&str) -> Result<()>,
        ) -> Result<FileStamp>;
        fn save_replacing(
            &mut self,
            project: &Project,
            rename: impl FnMut(&Path, &Path) -> io::Result<()>,
            busy: impl Fn(&io::Error) -> bool,
            sleep: impl FnMut(Duration),
        ) -> Result<FileStamp>;
        fn save_replacing_report(
            &mut self,
            project: &Project,
            rename: impl FnMut(&Path, &Path) -> io::Result<()>,
            busy: impl Fn(&io::Error) -> bool,
            sleep: impl FnMut(Duration),
        ) -> Result<SaveReport>;
        fn save_moving_busy(
            &mut self,
            project: &Project,
            move_new: impl FnMut(&Path, &Path) -> io::Result<Moved>,
            busy: impl Fn(&io::Error) -> bool,
            sleep: impl FnMut(Duration),
        ) -> Result<SaveReport>;
        fn save_removing(
            &mut self,
            project: &Project,
            keep: BackupKeep,
            remove: impl FnMut(&Path) -> io::Result<()>,
        ) -> Result<SaveReport>;
    }
    impl SaveTargetTestExt for SaveTarget {
        /// 本物のロックと移動で、各段で `phase` を呼ぶ。
        fn save_inner(
            &mut self,
            project: &Project,
            mut phase: impl FnMut(&str) -> Result<()>,
        ) -> Result<FileStamp> {
            self.save_core(
                project,
                BackupKeep::All,
                &mut Seams {
                    try_lock: &mut File::try_lock,
                    move_new: &mut move_without_replacing,
                    remove: &mut remove_file,
                    phase: &mut phase,
                    rename: &mut rename_file,
                    busy: &is_busy,
                    sleep: &mut std::thread::sleep,
                },
            )
            .map(|r| r.stamp)
        }
        /// ロックを取る操作を差し込む（ロックの使えないファイルシステム）。
        fn save_locking(
            &mut self,
            project: &Project,
            mut try_lock: impl FnMut(&File) -> std::result::Result<(), TryLockError>,
            mut phase: impl FnMut(&str) -> Result<()>,
        ) -> Result<FileStamp> {
            self.save_core(
                project,
                BackupKeep::All,
                &mut Seams {
                    try_lock: &mut try_lock,
                    move_new: &mut move_without_replacing,
                    remove: &mut remove_file,
                    phase: &mut phase,
                    rename: &mut rename_file,
                    busy: &is_busy,
                    sleep: &mut std::thread::sleep,
                },
            )
            .map(|r| r.stamp)
        }
        /// 新規の保存先への置き換えない移動を差し込む（使えないファイルシステム・外から先に作られる競合）。
        fn save_moving(
            &mut self,
            project: &Project,
            mut move_new: impl FnMut(&Path, &Path) -> io::Result<Moved>,
            mut phase: impl FnMut(&str) -> Result<()>,
        ) -> Result<FileStamp> {
            self.save_core(
                project,
                BackupKeep::All,
                &mut Seams {
                    try_lock: &mut File::try_lock,
                    move_new: &mut move_new,
                    remove: &mut remove_file,
                    phase: &mut phase,
                    rename: &mut rename_file,
                    busy: &is_busy,
                    sleep: &mut std::thread::sleep,
                },
            )
            .map(|r| r.stamp)
        }
        /// 置き換える移動・やり直しに値する失敗の見分け・待ちを差し込む（Windows の共有違反を模す）。
        fn save_replacing(
            &mut self,
            project: &Project,
            rename: impl FnMut(&Path, &Path) -> io::Result<()>,
            busy: impl Fn(&io::Error) -> bool,
            sleep: impl FnMut(Duration),
        ) -> Result<FileStamp> {
            self.save_replacing_report(project, rename, busy, sleep)
                .map(|r| r.stamp)
        }
        /// `save_replacing` の、保存の報告（保存後のプロジェクト）を返す形。
        fn save_replacing_report(
            &mut self,
            project: &Project,
            mut rename: impl FnMut(&Path, &Path) -> io::Result<()>,
            busy: impl Fn(&io::Error) -> bool,
            mut sleep: impl FnMut(Duration),
        ) -> Result<SaveReport> {
            self.save_core(
                project,
                BackupKeep::All,
                &mut Seams {
                    try_lock: &mut File::try_lock,
                    move_new: &mut move_without_replacing,
                    remove: &mut remove_file,
                    phase: &mut |_| Ok(()),
                    rename: &mut rename,
                    busy: &busy,
                    sleep: &mut sleep,
                },
            )
        }
        /// 置き換えない移動（新規の保存先と、退避の最終の名前への移動）・やり直しに値する失敗の見分け・待ちを差し込む。
        fn save_moving_busy(
            &mut self,
            project: &Project,
            mut move_new: impl FnMut(&Path, &Path) -> io::Result<Moved>,
            busy: impl Fn(&io::Error) -> bool,
            mut sleep: impl FnMut(Duration),
        ) -> Result<SaveReport> {
            self.save_core(
                project,
                BackupKeep::All,
                &mut Seams {
                    try_lock: &mut File::try_lock,
                    move_new: &mut move_new,
                    remove: &mut remove_file,
                    phase: &mut |_| Ok(()),
                    rename: &mut rename_file,
                    busy: &busy,
                    sleep: &mut sleep,
                },
            )
        }
        /// 退避を消す操作を差し込む（消せない退避）。
        fn save_removing(
            &mut self,
            project: &Project,
            keep: BackupKeep,
            mut remove: impl FnMut(&Path) -> io::Result<()>,
        ) -> Result<SaveReport> {
            self.save_core(
                project,
                keep,
                &mut Seams {
                    try_lock: &mut File::try_lock,
                    move_new: &mut move_without_replacing,
                    remove: &mut remove,
                    phase: &mut |_| Ok(()),
                    rename: &mut rename_file,
                    busy: &is_busy,
                    sleep: &mut std::thread::sleep,
                },
            )
        }
    }
    fn open_original(s: &Scratch) -> (Project, SaveTarget) {
        fs::write(s.file(), ORIGINAL).unwrap();
        SaveTarget::open(s.file()).unwrap()
    }
    /// ロックのファイルを別のハンドルで開いて排他ロックを持つ（別の保存が進行中の状態）。
    fn hold(path: &Path) -> File {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(path)
            .unwrap();
        file.try_lock().unwrap();
        file
    }

    #[test]
    fn create_save_open_and_replace_keep_previous_backup() {
        let s = Scratch::new();
        let p = project();
        let mut t = SaveTarget::create(s.file()).unwrap();
        let stamp = t.save(&p).unwrap();
        let before = fs::read(s.file()).unwrap();
        let (p, mut t) = SaveTarget::open(s.file()).unwrap();
        let d = p.sets()[0]
            .document
            .with_value(
                "layers[0].name",
                pigmentra_io::NativeValue::Text("変更したレイヤー".into()),
            )
            .unwrap();
        let changed = p.with_document(&p.sets()[0].id, &d).unwrap();
        let after = t.save(&changed).unwrap();
        assert_ne!(stamp.sha256, after.sha256);
        assert_eq!(s.kept(), [before]);
        assert!(s.0.read_dir().unwrap().all(|p| !p
            .unwrap()
            .file_name()
            .to_string_lossy()
            .ends_with("pending~")));
    }
    #[test]
    fn failure_at_every_precommit_phase_preserves_original() {
        for phase in [
            "memory-verified",
            "flushed",
            "disk-verified",
            "before-replace",
            "backup-copied",
            "backed-up",
        ] {
            let s = Scratch::new();
            let (p, mut t) = open_original(&s);
            let stamp = t.stamp().unwrap().clone();
            let error = t.save_inner(&p, fail_at(phase));
            assert!(error.is_err());
            assert_bytes(&fs::read(s.file()).unwrap(), ORIGINAL, "保存先");
            assert!(!s.lock().exists());
            assert!(s.leftovers().is_empty(), "{phase}");
            // 置換に至らなかった保存は、退避も（作ったフォルダーごと）残さない
            assert!(!s.backups().exists(), "{phase}: {:?}", s.names());
            // 失敗した保存は印を変えず、次の保存がそのまま通る
            assert_eq!(t.stamp(), Some(&stamp), "{phase}");
            assert!(t.save(&p).is_ok(), "{phase}");
        }
    }
    #[test]
    fn phases_run_in_order_and_the_replace_is_the_last_step_before_after_replace() {
        let s = Scratch::new();
        let (p, mut t) = open_original(&s);
        let mut seen = Vec::new();
        t.save_inner(&changed(&p, "段の順"), |phase| {
            seen.push(phase.to_string());
            Ok(())
        })
        .unwrap();
        assert_eq!(
            seen,
            [
                "memory-verified",
                "flushed",
                "disk-verified",
                "before-replace",
                "backup-copied",
                "backed-up",
                "after-replace"
            ]
        );
    }
    #[test]
    fn a_failure_after_replacing_still_commits_the_new_file() {
        let s = Scratch::new();
        let (p, mut t) = open_original(&s);
        let before = t.stamp().unwrap().clone();
        let next = changed(&p, "置換のあとで失敗");
        let want = next.to_bytes().unwrap();
        let error = t.save_inner(&next, fail_at("after-replace"));
        // 失敗として返る（承認を失った状態）が、新しい版は確定している
        assert!(matches!(error, Err(Error::InvalidData(_))), "{error:?}");
        assert_bytes(&fs::read(s.file()).unwrap(), &want, "保存先");
        // 印は新しい版。外からの書き換えと見なさず、次の保存がそのまま通る
        let stamp = t.stamp().unwrap().clone();
        assert_ne!(stamp.sha256, before.sha256);
        assert_eq!(stamp.sha256, hash(&want));
        assert_eq!(stamp.length, want.len() as u64);
        assert_eq!(stamp, read_stamp(&s.file()).unwrap());
        // 置換された前の版は退避されている。ロックと一時ファイルは残らない
        assert_eq!(s.kept(), [ORIGINAL.to_vec()]);
        assert!(s.leftovers().is_empty());
        let third = t.save(&changed(&p, "もう一度")).unwrap();
        assert_ne!(third.sha256, stamp.sha256);
        assert_eq!(s.kept(), [want.clone(), ORIGINAL.to_vec()], "新しい順");
        assert!(s.leftovers().is_empty());
    }
    #[test]
    fn a_failure_at_every_phase_of_a_new_save_leaves_nothing() {
        for phase in [
            "memory-verified",
            "flushed",
            "disk-verified",
            "before-replace",
            "backed-up",
        ] {
            let s = Scratch::new();
            let mut t = SaveTarget::create(s.file()).unwrap();
            assert!(t.save_inner(&project(), fail_at(phase)).is_err());
            // 目的のファイルも一時ファイルもロックも、退避のフォルダーも残らない
            assert!(s.names().is_empty(), "{phase}: {:?}", s.names());
            assert!(t.stamp().is_none(), "{phase}");
            // 同じ保存先へそのまま保存できる
            t.save(&project()).unwrap();
            assert_eq!(s.names(), ["sample.pgt"], "{phase}");
        }
    }
    #[test]
    fn a_failure_after_replacing_a_new_file_still_commits_it() {
        let s = Scratch::new();
        let mut t = SaveTarget::create(s.file()).unwrap();
        let p = project();
        assert!(t.save_inner(&p, fail_at("after-replace")).is_err());
        let want = p.to_bytes().unwrap();
        assert_bytes(&fs::read(s.file()).unwrap(), &want, "保存先");
        assert_eq!(t.stamp(), Some(&read_stamp(&s.file()).unwrap()));
        assert_eq!(s.names(), ["sample.pgt"]);
        // 以後は上書きとして、前の版を残して保存できる
        let next = t.save(&changed(&p, "新規のあとの上書き")).unwrap();
        assert_eq!(s.names(), ["sample.pgt", "sample.pgt-backups~"]);
        assert_ne!(next.sha256, hash(&want));
        assert_eq!(s.kept(), [want]);
    }
    #[test]
    fn external_change_just_before_replace_is_refused() {
        let s = Scratch::new();
        fs::write(s.file(), ORIGINAL).unwrap();
        let (p, mut t) = SaveTarget::open(s.file()).unwrap();
        assert!(t
            .save_inner(&p, |phase| {
                if phase == "before-replace" {
                    fs::write(s.file(), b"external")?;
                }
                Ok(())
            })
            .is_err());
        assert_eq!(fs::read(s.file()).unwrap(), b"external");
    }
    #[test]
    fn an_outside_change_during_the_save_is_caught_before_replacing() {
        for point in [
            "memory-verified",
            "flushed",
            "disk-verified",
            "before-replace",
        ] {
            let s = Scratch::new();
            let (p, mut t) = open_original(&s);
            let outside = b"external bytes";
            let error = t.save_inner(&p, |phase| {
                if phase == point {
                    fs::write(s.file(), outside)?;
                }
                Ok(())
            });
            assert!(
                matches!(error, Err(Error::SaveConflict(_))),
                "{point}: {error:?}"
            );
            assert_eq!(fs::read(s.file()).unwrap(), outside, "{point}");
            // 外で書いた中身を潰さず、前の版の退避も作らない
            assert!(!s.backups().exists(), "{point}");
            assert!(s.leftovers().is_empty(), "{point}");
        }
    }
    #[test]
    fn a_rewrite_with_the_same_length_and_time_is_still_refused() {
        let s = Scratch::new();
        let (p, mut t) = open_original(&s);
        let stamp = t.stamp().unwrap().clone();
        let mut bytes = fs::read(s.file()).unwrap();
        let middle = bytes.len() / 2;
        bytes[middle] ^= 1;
        fs::write(s.file(), &bytes).unwrap();
        OpenOptions::new()
            .write(true)
            .open(s.file())
            .unwrap()
            .set_modified(stamp.modified)
            .unwrap();
        let now = read_stamp(&s.file()).unwrap();
        assert_eq!((now.length, now.modified), (stamp.length, stamp.modified));
        // 長さも更新時刻も同じ。印は内容のハッシュなので見逃さない
        let error = t.save(&p).unwrap_err();
        assert!(matches!(error, Error::SaveConflict(_)), "{error:?}");
        assert_bytes(&fs::read(s.file()).unwrap(), &bytes, "保存先");
        assert!(!s.backups().exists());
    }
    #[test]
    fn touching_the_file_without_changing_it_does_not_block_saving() {
        let s = Scratch::new();
        let (p, mut t) = open_original(&s);
        let stamp = t.stamp().unwrap().clone();
        OpenOptions::new()
            .write(true)
            .open(s.file())
            .unwrap()
            .set_modified(stamp.modified + std::time::Duration::from_secs(3600))
            .unwrap();
        // 更新時刻だけが変わった（同期ツールなど）のは外部の書き換えではない
        let next = t.save(&changed(&p, "更新時刻だけ変わったあと")).unwrap();
        assert_ne!(next.sha256, stamp.sha256);
        assert_eq!(s.kept(), [ORIGINAL.to_vec()]);
    }
    #[test]
    fn a_new_target_created_outside_is_not_overwritten() {
        let s = Scratch::new();
        let mut t = SaveTarget::create(s.file()).unwrap();
        fs::write(s.file(), b"external").unwrap();
        let error = t.save(&project()).unwrap_err();
        assert!(matches!(error, Error::SaveConflict(_)), "{error:?}");
        assert!(SaveTarget::create(s.file()).is_err());
        assert_eq!(fs::read(s.file()).unwrap(), b"external");
        assert!(s.leftovers().is_empty());
        // 外の物が無くなれば、同じ保存先へ保存できる
        fs::remove_file(s.file()).unwrap();
        t.save(&project()).unwrap();
        assert_bytes(
            &fs::read(s.file()).unwrap(),
            &project().to_bytes().unwrap(),
            "保存先",
        );
    }
    #[test]
    fn a_deleted_file_is_refused_when_a_stamp_is_expected() {
        let s = Scratch::new();
        let (p, mut t) = open_original(&s);
        fs::remove_file(s.file()).unwrap();
        let error = t.save(&p).unwrap_err();
        assert!(matches!(error, Error::SaveConflict(_)), "{error:?}");
        // 無いファイルの代わりに書き始めない。ロック・一時ファイル・退避も残さない
        assert!(s.names().is_empty(), "{:?}", s.names());
    }
    #[test]
    fn a_file_deleted_during_the_save_is_not_recreated() {
        for point in ["flushed", "disk-verified", "before-replace"] {
            let s = Scratch::new();
            let (p, mut t) = open_original(&s);
            let error = t.save_inner(&p, |phase| {
                if phase == point {
                    fs::remove_file(s.file())?;
                }
                Ok(())
            });
            assert!(
                matches!(error, Err(Error::SaveConflict(_))),
                "{point}: {error:?}"
            );
            assert!(!s.file().exists(), "{point}");
            assert!(s.leftovers().is_empty(), "{point}");
        }
    }
    #[test]
    fn a_stale_lock_file_from_a_crash_does_not_block_saving_and_is_removed() {
        // 既存の保存先
        let s = Scratch::new();
        let (p, mut t) = open_original(&s);
        fs::write(s.lock(), b"crashed saver: 12345").unwrap();
        t.save(&changed(&p, "残ったロックのあと")).unwrap();
        assert!(!s.lock().exists());
        assert!(s.leftovers().is_empty());
        // 新規の保存先
        let s = Scratch::new();
        let mut t = SaveTarget::create(s.file()).unwrap();
        fs::write(s.lock(), b"crashed saver: 12345").unwrap();
        t.save(&project()).unwrap();
        assert_eq!(s.names(), ["sample.pgt"]);
    }
    #[test]
    fn a_held_lock_makes_save_fail_without_touching_the_target() {
        let s = Scratch::new();
        let (p, mut t) = open_original(&s);
        let stamp = t.stamp().unwrap().clone();
        let holder = hold(&s.lock());
        let error = t.save(&p).unwrap_err();
        assert!(
            matches!(&error, Error::SaveConflict(why) if why.contains("進行中")),
            "{error:?}"
        );
        // 保存先も印も変わらず、一時ファイルも作らない。持っている側のロックのファイルは消さない
        assert_bytes(&fs::read(s.file()).unwrap(), ORIGINAL, "保存先");
        assert_eq!(t.stamp(), Some(&stamp));
        assert_eq!(s.names(), [".sample.pgt.save.lock~", "sample.pgt"]);
        // 手放されたら通り、終わるとロックのファイルは消える
        drop(holder);
        t.save(&changed(&p, "手放されたあと")).unwrap();
        assert_eq!(s.names(), ["sample.pgt", "sample.pgt-backups~"]);
        // 新規の保存先も、持たれている間は断る
        let s = Scratch::new();
        let mut t = SaveTarget::create(s.file()).unwrap();
        let holder = hold(&s.lock());
        assert!(matches!(t.save(&project()), Err(Error::SaveConflict(_))));
        assert!(!s.file().exists());
        drop(holder);
        t.save(&project()).unwrap();
    }
    #[test]
    fn only_one_saver_holds_the_lock_at_a_time() {
        let s = Scratch::new();
        let path = s.lock();
        let inside = AtomicUsize::new(0);
        let entered = AtomicUsize::new(0);
        std::thread::scope(|scope| {
            for _ in 0..6 {
                scope.spawn(|| {
                    let mut done = 0;
                    while done < 25 {
                        match SaveLock::acquire(path.clone()) {
                            Ok(lock) => {
                                assert_eq!(
                                    inside.fetch_add(1, Ordering::SeqCst),
                                    0,
                                    "ロックの中に 2 つの保存がいる"
                                );
                                std::thread::yield_now();
                                entered.fetch_add(1, Ordering::SeqCst);
                                inside.fetch_sub(1, Ordering::SeqCst);
                                drop(lock);
                                done += 1;
                            }
                            Err(Error::SaveConflict(_)) => std::thread::yield_now(),
                            Err(e) => panic!("{e:?}"),
                        }
                    }
                });
            }
        });
        assert_eq!(entered.load(Ordering::SeqCst), 150);
        assert!(!path.exists(), "最後の保存が消す");
    }
    /// ロックの使えないファイルシステム（`try_lock` が WouldBlock 以外で失敗する）を差し込む。
    fn unsupported_lock(_: &File) -> std::result::Result<(), TryLockError> {
        Err(TryLockError::Error(std::io::Error::from_raw_os_error(38)))
    }
    #[test]
    fn a_file_system_without_locks_saves_without_exclusion_and_leaves_nothing() {
        // C#（.NET の FileShare.None）と同じく、ロックの使えない場所でも保存は通り、ロックのファイルも一時ファイルも残さない
        let s = Scratch::new();
        let (p, mut t) = open_original(&s);
        let mut phases = Vec::new();
        t.save_locking(
            &changed(&p, "ロックの無い場所"),
            unsupported_lock,
            |phase| {
                phases.push(phase.to_string());
                Ok(())
            },
        )
        .unwrap();
        assert!(phases.iter().any(|x| x == "after-replace"), "{phases:?}");
        assert_eq!(s.names(), ["sample.pgt", "sample.pgt-backups~"]);
        // 置換の前の印の確かめは残る: 外で変えられていれば断る
        fs::write(s.file(), b"changed outside").unwrap();
        assert!(matches!(
            t.save_locking(&p, unsupported_lock, |_| Ok(())),
            Err(Error::SaveConflict(_))
        ));
        assert_eq!(fs::read(s.file()).unwrap(), b"changed outside");
        // 新規の保存先も同じ
        let s = Scratch::new();
        let mut t = SaveTarget::create(s.file()).unwrap();
        t.save_locking(&project(), unsupported_lock, |_| Ok(()))
            .unwrap();
        assert_eq!(s.names(), ["sample.pgt"]);
    }
    #[test]
    fn a_stale_lock_file_is_cleared_even_where_locks_are_unavailable() {
        let s = Scratch::new();
        let (p, mut t) = open_original(&s);
        fs::write(s.lock(), b"left by a crash").unwrap();
        t.save_locking(&changed(&p, "残ったロック"), unsupported_lock, |_| {
            Ok(())
        })
        .unwrap();
        assert!(s.leftovers().is_empty(), "{:?}", s.leftovers());
    }
    #[test]
    fn a_lock_file_taken_by_someone_else_in_the_meantime_is_not_removed() {
        // 作った直後に別の保存が持った（WouldBlock）なら、そのファイルは持ち主のもの。自分が作っていても消さない
        let s = Scratch::new();
        let error = SaveLock::acquire_with(
            s.lock(),
            |_| Err(TryLockError::WouldBlock),
            |_| unreachable!(),
        )
        .err()
        .unwrap();
        assert!(
            matches!(&error, Error::SaveConflict(why) if why.contains("進行中")),
            "{error:?}"
        );
        assert!(s.lock().exists());
    }
    #[cfg(unix)]
    #[test]
    fn a_lock_taken_on_a_replaced_file_is_given_up_and_taken_again() {
        let s = Scratch::new();
        let mut attempts = Vec::new();
        let lock = SaveLock::acquire_with(s.lock(), File::try_lock, |attempt| {
            attempts.push(attempt);
            if attempt < 2 {
                // 取る間に、他の保存が消して作り直した
                fs::remove_file(s.lock()).unwrap();
                fs::write(s.lock(), b"recreated").unwrap();
            }
        })
        .unwrap();
        assert_eq!(attempts, [0, 1, 2]);
        // いま持っているのはパスのファイル。別のハンドルでは取れない
        let other = OpenOptions::new()
            .read(true)
            .write(true)
            .open(s.lock())
            .unwrap();
        assert!(matches!(other.try_lock(), Err(TryLockError::WouldBlock)));
        drop(other);
        drop(lock);
        assert!(!s.lock().exists());
    }
    #[cfg(unix)]
    #[test]
    fn a_lock_file_that_keeps_being_replaced_is_refused_and_left_alone() {
        let s = Scratch::new();
        let mut attempts = 0;
        let error = SaveLock::acquire_with(s.lock(), File::try_lock, |_| {
            attempts += 1;
            fs::remove_file(s.lock()).unwrap();
            fs::write(s.lock(), b"someone else's").unwrap();
        })
        .err()
        .unwrap();
        assert!(matches!(error, Error::SaveConflict(_)), "{error:?}");
        assert_eq!(attempts, LOCK_ATTEMPTS);
        // 他の保存のファイルを消さない
        assert_eq!(fs::read(s.lock()).unwrap(), b"someone else's");
    }
    #[cfg(unix)]
    #[test]
    fn a_lock_file_replaced_while_held_is_not_removed_by_the_release() {
        let s = Scratch::new();
        let lock = SaveLock::acquire(s.lock()).unwrap();
        fs::remove_file(s.lock()).unwrap();
        fs::write(s.lock(), b"another saver").unwrap();
        drop(lock);
        assert_eq!(fs::read(s.lock()).unwrap(), b"another saver");
    }
    #[cfg(unix)]
    #[test]
    fn a_symlinked_lock_path_is_refused() {
        let s = Scratch::new();
        let (p, mut t) = open_original(&s);
        let elsewhere = s.0.join("elsewhere.txt");
        fs::write(&elsewhere, b"precious").unwrap();
        std::os::unix::fs::symlink(&elsewhere, s.lock()).unwrap();
        let error = t.save(&p).unwrap_err();
        assert!(
            matches!(&error, Error::SaveConflict(why) if why.contains("ロックのファイル")),
            "{error:?}"
        );
        assert_eq!(fs::read(&elsewhere).unwrap(), b"precious");
        assert!(fs::symlink_metadata(s.lock())
            .unwrap()
            .file_type()
            .is_symlink());
        assert_bytes(&fs::read(s.file()).unwrap(), ORIGINAL, "保存先");
    }
    #[test]
    fn a_backup_folder_blocked_by_a_file_fails_without_touching_the_target() {
        let s = Scratch::new();
        let (p, mut t) = open_original(&s);
        let stamp = t.stamp().unwrap().clone();
        fs::write(s.backups(), b"a file where the folder should be").unwrap();
        let error = t.save(&changed(&p, "塞がれた退避先")).unwrap_err();
        // プロジェクトのデータの不正（InvalidData）ではなく、保存先の周りの事情として言い分けられる
        assert!(
            matches!(&error, Error::SaveConflict(why) if why.contains("バックアップ先がフォルダーではありません")),
            "{error:?}"
        );
        assert_bytes(&fs::read(s.file()).unwrap(), ORIGINAL, "保存先");
        assert_eq!(
            fs::read(s.backups()).unwrap(),
            b"a file where the folder should be"
        );
        assert_eq!(t.stamp(), Some(&stamp));
        assert!(s.leftovers().is_empty());
        // 塞ぎを外せば、そのまま保存できて前の版が退避される
        fs::remove_file(s.backups()).unwrap();
        t.save(&changed(&p, "塞ぎを外したあと")).unwrap();
        assert_eq!(s.kept(), [ORIGINAL.to_vec()]);
    }
    #[cfg(unix)]
    #[test]
    fn a_symlinked_backup_folder_is_refused_without_writing_through_it() {
        let s = Scratch::new();
        let (p, mut t) = open_original(&s);
        let elsewhere = s.0.join("elsewhere");
        fs::create_dir(&elsewhere).unwrap();
        std::os::unix::fs::symlink(&elsewhere, s.backups()).unwrap();
        let error = t.save(&p).unwrap_err();
        assert!(
            matches!(&error, Error::SaveConflict(why) if why.contains("バックアップ先がシンボリックリンク")),
            "{error:?}"
        );
        assert_eq!(elsewhere.read_dir().unwrap().count(), 0);
        assert_bytes(&fs::read(s.file()).unwrap(), ORIGINAL, "保存先");
        assert!(s.leftovers().is_empty());
    }
    #[cfg(unix)]
    #[test]
    fn dangling_symlink_is_not_a_new_target() {
        let s = Scratch::new();
        std::os::unix::fs::symlink(s.0.join("missing.pgt"), s.file()).unwrap();
        assert!(SaveTarget::create(s.file()).is_err());
        assert!(fs::symlink_metadata(s.file())
            .unwrap()
            .file_type()
            .is_symlink());
    }
    #[cfg(unix)]
    #[test]
    fn symlink_save_target_is_refused() {
        let s = Scratch::new();
        let original = s.0.join("original.pgt");
        fs::write(&original, ORIGINAL).unwrap();
        std::os::unix::fs::symlink(&original, s.file()).unwrap();
        assert!(SaveTarget::open(s.file()).is_err());
    }

    // ───────────── 退避の保持数 ─────────────

    /// 初めの版（ORIGINAL）から `n` 回、レイヤーの名前を変えて保存し、保存のたびのファイルの中身を返す（先頭は ORIGINAL）。
    fn save_versions(s: &Scratch, keep: BackupKeep, n: usize) -> Vec<Vec<u8>> {
        let (p, mut t) = open_original(s);
        let mut versions = vec![ORIGINAL.to_vec()];
        for i in 1..=n {
            t.save_with(&changed(&p, &format!("バージョン {i}")), keep)
                .unwrap();
            versions.push(fs::read(s.file()).unwrap());
        }
        versions
    }
    fn at(seconds: u64, millis: u32) -> SystemTime {
        UNIX_EPOCH + std::time::Duration::new(seconds, millis * 1_000_000)
    }
    fn touch(path: &Path, bytes: &[u8]) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }
    #[test]
    fn the_default_keeps_every_backup() {
        assert_eq!(BackupKeep::default(), BackupKeep::All);
        let s = Scratch::new();
        let versions = save_versions(&s, BackupKeep::default(), 6);
        let mut want: Vec<Vec<u8>> = versions[..6].to_vec();
        want.reverse();
        assert_eq!(s.kept(), want, "6 回の上書きで 6 つ、新しい順");
    }
    #[test]
    fn keeping_n_keeps_the_n_newest_and_the_one_just_made() {
        let s = Scratch::new();
        let versions = save_versions(&s, BackupKeep::Count(2), 5);
        // 5 回目の保存の退避は版 4。今回の退避も数に入るので、残るのは版 4 と版 3
        assert_eq!(s.kept(), [versions[4].clone(), versions[3].clone()]);
        assert_eq!(s.backup_dir_names().len(), 2);
    }
    #[test]
    fn keeping_one_keeps_only_the_backup_just_made() {
        let s = Scratch::new();
        let (p, mut t) = open_original(&s);
        let mut last = ORIGINAL.to_vec();
        for i in 1..=4 {
            let report = t
                .save_with(
                    &changed(&p, &format!("バージョン {i}")),
                    BackupKeep::Count(1),
                )
                .unwrap();
            assert!(report.prune_failures.is_empty());
            // 返した退避は実在し、直前の版そのもの
            let made = report.backup.unwrap();
            assert_eq!(fs::read(&made).unwrap(), last);
            assert_eq!(backups(&s.file()).unwrap(), [made]);
            last = fs::read(s.file()).unwrap();
        }
    }
    #[test]
    fn keeping_zero_makes_no_backup_and_never_touches_the_place() {
        let s = Scratch::new();
        let (p, mut t) = open_original(&s);
        let report = t
            .save_with(&changed(&p, "退避しない"), BackupKeep::Count(0))
            .unwrap();
        assert!(report.backup.is_none() && report.prune_failures.is_empty());
        assert!(!s.backups().exists(), "{:?}", s.names());
        assert_eq!(s.names(), ["sample.pgt"]);
        // 置き場が塞がれていても、退避しないなら関係なく保存できる
        fs::write(s.backups(), b"a file where the folder should be").unwrap();
        let next = changed(&p, "塞がれていても").to_bytes().unwrap();
        t.save_with(&changed(&p, "塞がれていても"), BackupKeep::Count(0))
            .unwrap();
        assert_bytes(&fs::read(s.file()).unwrap(), &next, "保存先");
        assert_eq!(
            fs::read(s.backups()).unwrap(),
            b"a file where the folder should be"
        );
    }
    #[test]
    fn keeping_zero_does_not_delete_the_backups_that_already_exist() {
        let s = Scratch::new();
        let (p, mut t) = open_original(&s);
        t.save(&changed(&p, "一つ目")).unwrap();
        t.save(&changed(&p, "二つ目")).unwrap();
        let before = s.kept();
        assert_eq!(before.len(), 2);
        t.save_with(&changed(&p, "三つ目"), BackupKeep::Count(0))
            .unwrap();
        // 0 は「これから退避しない」で、すでにある版を消す設定ではない
        assert_eq!(s.kept(), before);
    }
    #[test]
    fn lowering_the_limit_prunes_older_backups_but_leaves_foreign_files() {
        let s = Scratch::new();
        let (p, mut t) = open_original(&s);
        for i in 1..=3 {
            t.save(&changed(&p, &format!("バージョン {i}"))).unwrap();
        }
        let dir = s.backups();
        // この文書の退避ではないもの: 別の文書の時刻の名前・利用者が名前を変えて残した版・メモ・フォルダー・形の崩れた名前
        let foreign = [
            "notes.txt",
            "other-20200101T000000000Z.pgt",
            "sample-keep.pgt",
            "sample-20200101T00000000Z.pgt",
            "sample-20200101T000000000z.pgt",
            "sample-20200101T000000000Z.PGT",
            "sample-20200101T000000000Z_x.pgt",
        ];
        for name in foreign {
            touch(&dir.join(name), b"mine");
        }
        fs::create_dir(dir.join("sample-20190101T000000000Z.pgt")).unwrap();
        #[cfg(unix)]
        {
            let outside = s.0.join("outside.txt");
            fs::write(&outside, b"precious").unwrap();
            std::os::unix::fs::symlink(&outside, dir.join("sample-20180101T000000000Z.pgt"))
                .unwrap();
        }
        assert_eq!(s.kept().len(), 3);
        let last = fs::read(s.file()).unwrap();
        let report = t
            .save_with(&changed(&p, "バージョン 5"), BackupKeep::Count(1))
            .unwrap();
        assert!(report.prune_failures.is_empty());
        assert_eq!(s.kept(), [last], "残るのは今回の退避だけ");
        for name in foreign {
            assert_eq!(fs::read(dir.join(name)).unwrap(), b"mine", "{name}");
        }
        assert!(dir.join("sample-20190101T000000000Z.pgt").is_dir());
        #[cfg(unix)]
        {
            assert!(
                fs::symlink_metadata(dir.join("sample-20180101T000000000Z.pgt"))
                    .unwrap()
                    .file_type()
                    .is_symlink()
            );
            assert_eq!(fs::read(s.0.join("outside.txt")).unwrap(), b"precious");
        }
    }
    #[test]
    fn the_backup_just_made_survives_pruning_next_to_a_renamed_backup() {
        let s = Scratch::new();
        let (p, mut t) = open_original(&s);
        touch(&s.backups().join("sample-keep.pgt"), b"renamed by the user");
        let report = t
            .save_with(
                &changed(&p, "名前を変えたバージョンの隣"),
                BackupKeep::Count(1),
            )
            .unwrap();
        let made = report.backup.unwrap();
        assert_eq!(fs::read(&made).unwrap(), ORIGINAL);
        assert_eq!(
            fs::read(s.backups().join("sample-keep.pgt")).unwrap(),
            b"renamed by the user"
        );
    }
    #[test]
    fn a_save_that_does_not_reach_the_replace_prunes_nothing_and_leaves_no_new_backup() {
        let s = Scratch::new();
        let (p, mut t) = open_original(&s);
        for i in 1..=3 {
            t.save(&changed(&p, &format!("バージョン {i}"))).unwrap();
        }
        let before = s.backup_dir_names();
        for point in [
            "memory-verified",
            "flushed",
            "disk-verified",
            "before-replace",
            "backup-copied",
            "backed-up",
        ] {
            let error = t.save_core(
                &changed(&p, "止まる保存"),
                BackupKeep::Count(1),
                &mut Seams {
                    try_lock: &mut File::try_lock,
                    move_new: &mut move_without_replacing,
                    remove: &mut |_| panic!("置換の前に整理しない"),
                    phase: &mut fail_at(point),
                    rename: &mut rename_file,
                    busy: &is_busy,
                    sleep: &mut std::thread::sleep,
                },
            );
            assert!(error.is_err(), "{point}");
            assert_eq!(s.backup_dir_names(), before, "{point}");
        }
    }
    #[test]
    fn a_folder_that_was_there_stays_when_a_save_fails_after_the_backup() {
        let s = Scratch::new();
        let (p, mut t) = open_original(&s);
        fs::create_dir(s.backups()).unwrap();
        assert!(t
            .save_inner(&changed(&p, "止まる"), fail_at("backed-up"))
            .is_err());
        // もとからあった置き場は空でも残し、作った退避だけを消す
        assert!(s.backups().is_dir());
        assert!(s.backup_dir_names().is_empty());
    }
    #[test]
    fn pruning_that_fails_keeps_the_save_and_reports_why() {
        let s = Scratch::new();
        let (p, mut t) = open_original(&s);
        for i in 1..=4 {
            t.save(&changed(&p, &format!("バージョン {i}"))).unwrap();
        }
        let listed = backups(&s.file()).unwrap();
        assert_eq!(listed.len(), 4);
        // 保存の外で、消せない（権限）・先に消されている・消せる、が混ざる
        let (stuck, gone) = (listed[2].clone(), listed[3].clone());
        let mut tried = Vec::new();
        let next = changed(&p, "バージョン 5");
        let report = t
            .save_removing(&next, BackupKeep::Count(2), |path| {
                tried.push(path.to_path_buf());
                if path == stuck {
                    Err(io::Error::from(io::ErrorKind::PermissionDenied))
                } else {
                    remove_file(path)
                }
            })
            .unwrap();
        // 保存は成功し、新しい版が確定していて、印も新しい
        assert_bytes(
            &fs::read(s.file()).unwrap(),
            &next.to_bytes().unwrap(),
            "保存先",
        );
        assert_eq!(t.stamp(), Some(&report.stamp));
        assert_eq!(report.stamp, read_stamp(&s.file()).unwrap());
        // 消せなかったものと理由を返し、ほかの古い版は消えている
        assert_eq!(report.prune_failures.len(), 1);
        assert_eq!(report.prune_failures[0].path, stuck);
        assert_eq!(
            report.prune_failures[0].error.kind(),
            io::ErrorKind::PermissionDenied
        );
        // 新しい方から 1 つ（今回の退避と合わせて 2 つ）を残し、残りを古い方へ消そうとする。消せないものがあっても続ける
        assert_eq!(
            tried,
            listed[1..],
            "消せないものがあっても、残りの整理を続ける"
        );
        assert!(stuck.exists() && !gone.exists() && listed[0].exists() && !listed[1].exists());
        assert!(s.leftovers().is_empty());
        // 次の保存はそのまま通る（消せなかったものは、また整理の対象になる）
        t.save_with(&changed(&p, "バージョン 6"), BackupKeep::Count(2))
            .unwrap();
        assert_eq!(s.kept().len(), 2);
        assert!(!stuck.exists());
    }
    #[test]
    fn an_unreadable_backup_folder_is_reported_not_fatal() {
        // 整理のとき退避のフォルダーを読めなければ、そのフォルダーと理由を返す（保存は成功のまま）
        let s = Scratch::new();
        let failures = prune(
            "sample",
            1,
            &s.0.join("no-such-folder").join("x.pgt"),
            &mut |_| Ok(()),
        );
        // フォルダーが無いのは「退避が無い」なので失敗ではない
        assert!(failures.is_empty());
        let file = s.0.join("a-file");
        fs::write(&file, b"x").unwrap();
        let failures = prune("sample", 1, &file.join("x.pgt"), &mut |_| Ok(()));
        assert_eq!(failures.len(), 1);
        assert_eq!(failures[0].path, file);
    }
    #[test]
    fn backups_made_by_an_earlier_version_with_hash_names_count_as_the_oldest() {
        let s = Scratch::new();
        let (p, mut t) = open_original(&s);
        let dir = s.backups();
        let old = |c: char| format!("{}.pgt", c.to_string().repeat(64));
        for (c, seconds) in [('a', 1_000), ('b', 2_000), ('c', 3_000)] {
            touch(&dir.join(old(c)), c.to_string().as_bytes());
            OpenOptions::new()
                .write(true)
                .open(dir.join(old(c)))
                .unwrap()
                .set_modified(at(seconds, 0))
                .unwrap();
        }
        // 64 桁の 16 進ではない .pgt は、この文書の退避ではない
        touch(&dir.join("zzzz.pgt"), b"mine");
        // 時刻の名前のものが 1 つあれば、それが新しい。以前の名前は更新時刻の順に古い方から消える
        t.save(&changed(&p, "時刻の名前 1")).unwrap();
        let names = s.kept_names();
        assert_eq!(names.len(), 4);
        assert!(names[0].starts_with("sample-"), "{names:?}");
        assert_eq!(names[1..], [old('c'), old('b'), old('a')]);
        let report = t
            .save_with(&changed(&p, "時刻の名前 2"), BackupKeep::Count(3))
            .unwrap();
        assert!(report.prune_failures.is_empty());
        let names = s.kept_names();
        assert_eq!(names.len(), 3);
        assert!(
            names[0].starts_with("sample-") && names[1].starts_with("sample-"),
            "{names:?}"
        );
        assert_eq!(names[2], old('c'));
        assert_eq!(fs::read(dir.join("zzzz.pgt")).unwrap(), b"mine");
    }
    #[test]
    fn rapid_saves_keep_the_backups_newest_first() {
        let s = Scratch::new();
        // 同じミリ秒に重なる保存も、並びが新しい順のまま
        let versions = save_versions(&s, BackupKeep::All, 8);
        let mut want: Vec<Vec<u8>> = versions[..8].to_vec();
        want.reverse();
        assert_eq!(s.kept(), want);
        let names = s.kept_names();
        let mut sorted = names.clone();
        sorted.sort_by_key(|n| n.replace('_', ""));
        sorted.reverse();
        assert_eq!(
            names.iter().map(|n| n.replace('_', "")).collect::<Vec<_>>(),
            sorted
                .iter()
                .map(|n| n.replace('_', ""))
                .collect::<Vec<_>>()
        );
    }
    #[test]
    fn backup_names_use_the_utc_time_in_milliseconds() {
        assert_eq!(stamp_of(at(0, 0)), "19700101T000000000Z");
        assert_eq!(stamp_of(at(1_000_000_000, 123)), "20010909T014640123Z");
        assert_eq!(stamp_of(at(946_684_799, 999)), "19991231T235959999Z");
        // うるう日・世紀の年（2000 年はうるう年、2100 年は平年）・2038 年問題の境
        assert_eq!(stamp_of(at(951_782_400, 0)), "20000229T000000000Z");
        assert_eq!(stamp_of(at(1_709_210_096, 789)), "20240229T123456789Z");
        assert_eq!(stamp_of(at(4_107_542_399, 1)), "21000228T235959001Z");
        assert_eq!(stamp_of(at(4_107_542_400, 0)), "21000301T000000000Z");
        assert_eq!(stamp_of(at(2_147_483_648, 0)), "20380119T031408000Z");
        // 時計が 1970 年より前でも落ちない
        assert_eq!(
            stamp_of(UNIX_EPOCH - std::time::Duration::from_secs(5)),
            "19700101T000000000Z"
        );
    }
    #[test]
    fn colliding_backup_names_sort_newest_first_like_the_unity_version() {
        let s = Scratch::new();
        for name in [
            "sample-20260101T000000000Z.pgt",
            "sample-20260101T000000000Z_.pgt",
            "sample-20260101T000000000Z__.pgt",
            "sample-20260101T000000001Z.pgt",
            "sample-20251231T235959999Z_.pgt",
        ] {
            touch(&s.backups().join(name), &[1]);
        }
        assert_eq!(
            s.kept_names(),
            [
                "sample-20260101T000000001Z.pgt",
                "sample-20260101T000000000Z__.pgt",
                "sample-20260101T000000000Z_.pgt",
                "sample-20260101T000000000Z.pgt",
                "sample-20251231T235959999Z_.pgt",
            ]
        );
    }
    #[test]
    fn a_new_backup_name_always_sorts_after_the_existing_ones() {
        let s = Scratch::new();
        let dir = s.backups();
        let now = at(1_767_225_600, 0); // 2026-01-01T00:00:00.000Z
        let first = backup_name(&dir, "sample", now).unwrap();
        assert_eq!(first, "sample-20260101T000000000Z.pgt");
        touch(&dir.join(&first), &[1]);
        // 同じミリ秒は下線を足す。名前が空くまで使い回さない
        let second = backup_name(&dir, "sample", now).unwrap();
        assert_eq!(second, "sample-20260101T000000000Z_.pgt");
        touch(&dir.join(&second), &[2]);
        assert_eq!(
            backup_name(&dir, "sample", now).unwrap(),
            "sample-20260101T000000000Z__.pgt"
        );
        fs::remove_file(dir.join(&first)).unwrap(); // 整理で古い方を消しても、空いた名前を使い直さない
        assert_eq!(
            backup_name(&dir, "sample", now).unwrap(),
            "sample-20260101T000000000Z__.pgt"
        );
        // 時計が戻っていても、いちばん新しい版の時刻に下線を足して、新しい版が先に並ぶ
        let back = at(1_767_225_600 - 86_400, 0);
        assert_eq!(
            backup_name(&dir, "sample", back).unwrap(),
            "sample-20260101T000000000Z__.pgt"
        );
        // 進んでいれば、その時刻
        let later = at(1_767_225_600, 1);
        assert_eq!(
            backup_name(&dir, "sample", later).unwrap(),
            "sample-20260101T000000001Z.pgt"
        );
        // 別の文書の退避の名前は数えない
        touch(&dir.join("other-20990101T000000000Z.pgt"), &[3]);
        assert_eq!(
            backup_name(&dir, "sample", later).unwrap(),
            "sample-20260101T000000001Z.pgt"
        );
    }
    #[test]
    fn a_backup_made_while_the_clock_is_behind_still_sorts_as_the_newest() {
        let s = Scratch::new();
        let (p, mut t) = open_original(&s);
        // 未来の時刻の退避（時計が戻った・別のマシンで作った）がある
        touch(
            &s.backups().join("sample-29990101T000000000Z.pgt"),
            b"from the future",
        );
        t.save(&changed(&p, "時計が戻っている")).unwrap();
        let names = s.kept_names();
        assert_eq!(names.len(), 2);
        assert_eq!(
            names[0], "sample-29990101T000000000Z_.pgt",
            "今回の退避が先頭"
        );
        assert_eq!(fs::read(s.backups().join(&names[0])).unwrap(), ORIGINAL);
        // 整理しても、今回の退避を消さずに古い方を消す
        t.save_with(&changed(&p, "もう一度"), BackupKeep::Count(1))
            .unwrap();
        assert_eq!(s.kept_names(), ["sample-29990101T000000000Z__.pgt"]);
    }
    #[test]
    fn a_backup_tells_which_file_it_is_a_backup_of_and_nothing_else_does() {
        let s = Scratch::new();
        // 実際の保存が作った退避は、元のファイルを指す（大文字の拡張子も）
        for file in [s.file(), s.0.join("Doc.PGT")] {
            let mut t = SaveTarget::create(&file).unwrap();
            let p = project();
            t.save(&p).unwrap();
            t.save(&changed(&p, "二つ目")).unwrap();
            let listed = backups(&file).unwrap();
            assert_eq!(listed.len(), 1, "{file:?}");
            assert_eq!(backup_origin(&listed[0]), Some(file.clone()));
        }
        let at = |folder: &str, name: &str| backup_origin(&s.0.join(folder).join(name));
        let stamped = "sample-20260101T000000000Z.pgt";
        let legacy = format!("{}.pgt", "ab".repeat(32));
        // 時刻の名前・重なったときの下線つきの名前・以前の版の SHA-256 の名前
        assert_eq!(at("sample.pgt-backups~", stamped), Some(s.file()));
        assert_eq!(
            at("sample.pgt-backups~", "sample-20260101T000000000Z__.pgt"),
            Some(s.file())
        );
        assert_eq!(at("sample.pgt-backups~", &legacy), Some(s.file()));
        // 利用者が名前を変えて置いたもの・別のファイルの退避の名前・退避のフォルダーでない所・拡張子の無い元の名前は退避ではない
        assert_eq!(at("sample.pgt-backups~", "sample-keep.pgt"), None);
        assert_eq!(
            at("sample.pgt-backups~", "other-20260101T000000000Z.pgt"),
            None
        );
        assert_eq!(
            at("sample.pgt-backups~", "sample-20260101T000000000Z.png"),
            None
        );
        assert_eq!(at("sample.pgt-backups", stamped), None);
        assert_eq!(
            at("sample-backups~", "sample-20260101T000000000Z.pgt"),
            None
        );
        assert_eq!(at("elsewhere", stamped), None);
        assert_eq!(backup_origin(&s.0.join(stamped)), None);
        assert_eq!(backup_origin(Path::new("x.pgt")), None);
    }
    #[test]
    fn an_uppercase_extension_is_accepted_and_its_backups_are_listed() {
        let s = Scratch::new();
        let upper = s.0.join("Doc.PGT");
        let mut t = SaveTarget::create(&upper).unwrap();
        let p = project();
        t.save(&p).unwrap();
        t.save(&changed(&p, "二つ目")).unwrap();
        let listed = backups(&upper).unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].parent().unwrap(), backup_folder(&upper));
        assert!(listed[0]
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("Doc-"));
        assert_eq!(backup_folder(&upper), s.0.join("Doc.PGT-backups~"));
    }

    // ───────────── 新規の保存先を置き換えない ─────────────

    #[test]
    fn a_new_target_created_between_the_last_check_and_the_move_is_not_overwritten() {
        // 最後の確かめの後、移動の直前に外から作られる。確かめてから移すのではなく、移す操作が断る
        let s = Scratch::new();
        let mut t = SaveTarget::create(s.file()).unwrap();
        let error = t
            .save_moving(
                &project(),
                |from, to| {
                    fs::write(to, b"external").unwrap();
                    move_without_replacing(from, to)
                },
                |_| Ok(()),
            )
            .unwrap_err();
        assert!(
            matches!(&error, Error::SaveConflict(why) if why.contains("外部で作られました")),
            "{error:?}"
        );
        // 外のファイルをそのまま残し、一時ファイルもロックも残さず、印も付けない
        assert_eq!(fs::read(s.file()).unwrap(), b"external");
        assert_eq!(s.names(), ["sample.pgt"]);
        assert!(t.stamp().is_none());
        // 外の物が無くなれば、同じ保存先へ保存できる
        fs::remove_file(s.file()).unwrap();
        t.save(&project()).unwrap();
        assert_bytes(
            &fs::read(s.file()).unwrap(),
            &project().to_bytes().unwrap(),
            "保存先",
        );
    }
    #[test]
    fn a_folder_or_a_dangling_link_created_in_that_gap_is_not_replaced_either() {
        let s = Scratch::new();
        let mut t = SaveTarget::create(s.file()).unwrap();
        let error = t.save_moving(
            &project(),
            |from, to| {
                fs::create_dir(to).unwrap();
                fs::write(to.join("inside.txt"), b"mine").unwrap();
                move_without_replacing(from, to)
            },
            |_| Ok(()),
        );
        assert!(matches!(error, Err(Error::SaveConflict(_))), "{error:?}");
        assert_eq!(fs::read(s.file().join("inside.txt")).unwrap(), b"mine");
        assert!(s.leftovers().is_empty());
        #[cfg(unix)]
        {
            let s = Scratch::new();
            let mut t = SaveTarget::create(s.file()).unwrap();
            let error = t.save_moving(
                &project(),
                |from, to| {
                    std::os::unix::fs::symlink(s.0.join("missing.pgt"), to).unwrap();
                    move_without_replacing(from, to)
                },
                |_| Ok(()),
            );
            assert!(matches!(error, Err(Error::SaveConflict(_))), "{error:?}");
            assert!(fs::symlink_metadata(s.file())
                .unwrap()
                .file_type()
                .is_symlink());
            assert!(!s.0.join("missing.pgt").exists(), "リンクの先に書かない");
            assert!(s.leftovers().is_empty());
        }
    }
    #[test]
    fn the_move_that_does_not_replace_moves_when_free_and_refuses_when_taken() {
        let s = Scratch::new();
        let (from, to) = (s.0.join("from.bin"), s.0.join("to.bin"));
        fs::write(&from, b"new").unwrap();
        assert_eq!(move_without_replacing(&from, &to).unwrap(), Moved::Done);
        assert!(!from.exists());
        assert_eq!(fs::read(&to).unwrap(), b"new");
        // 先がある: ファイル・フォルダー。何も変えない
        fs::write(&from, b"newer").unwrap();
        assert_eq!(move_without_replacing(&from, &to).unwrap(), Moved::Occupied);
        assert_eq!(
            (fs::read(&from).unwrap(), fs::read(&to).unwrap()),
            (b"newer".to_vec(), b"new".to_vec())
        );
        let dir = s.0.join("dir.bin");
        fs::create_dir(&dir).unwrap();
        assert_eq!(
            move_without_replacing(&from, &dir).unwrap(),
            Moved::Occupied
        );
        assert!(dir.is_dir() && from.exists());
        // 元が無い（本当の失敗）は、占有とも未対応とも言わず失敗として返す
        assert!(move_without_replacing(&s.0.join("missing"), &s.0.join("free")).is_err());
    }
    #[cfg(all(unix, target_os = "linux", target_env = "gnu"))]
    #[test]
    fn renameat2_refuses_a_taken_name_with_already_exists_and_moves_when_free() {
        // 1 回の操作が断る（確かめてから移さない）ことの確認。この試験の置き場がフラグを知らないファイルシステムなら、
        // 本番はリンクに落ちる（次の試験）ので、ここは見送る
        let s = Scratch::new();
        let (from, to) = (s.0.join("from.bin"), s.0.join("to.bin"));
        fs::write(&from, b"new").unwrap();
        fs::write(&to, b"old").unwrap();
        match rename_noreplace(&from, &to) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::Unsupported | io::ErrorKind::InvalidInput
                ) =>
            {
                eprintln!("renameat2 の置き換えない移動は、この置き場では使えないので見送る: {e}");
                return;
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(
            (fs::read(&from).unwrap(), fs::read(&to).unwrap()),
            (b"new".to_vec(), b"old".to_vec())
        );
        fs::remove_file(&to).unwrap();
        rename_noreplace(&from, &to).unwrap();
        assert!(!from.exists());
        assert_eq!(fs::read(&to).unwrap(), b"new");
        // NUL を含む名前は、C の文字列にできないので断る
        let nul = Path::new(std::ffi::OsStr::from_bytes(b"a\0b"));
        assert_eq!(
            rename_noreplace(nul, &to).unwrap_err().kind(),
            io::ErrorKind::InvalidInput
        );
    }
    #[cfg(unix)]
    #[test]
    fn the_hard_link_way_moves_when_free_and_refuses_when_taken() {
        // renameat2 の使えないファイルシステム・Linux 以外の Unix が通る道
        let s = Scratch::new();
        let (from, to) = (s.0.join("from.bin"), s.0.join("to.bin"));
        fs::write(&from, b"new").unwrap();
        assert_eq!(link_then_unlink(&from, &to).unwrap(), Moved::Done);
        assert!(!from.exists(), "元の名前は消える");
        assert_eq!(fs::read(&to).unwrap(), b"new");
        fs::write(&from, b"newer").unwrap();
        assert_eq!(link_then_unlink(&from, &to).unwrap(), Moved::Occupied);
        assert_eq!(
            (fs::read(&from).unwrap(), fs::read(&to).unwrap()),
            (b"newer".to_vec(), b"new".to_vec())
        );
        std::os::unix::fs::symlink(s.0.join("missing"), s.0.join("dangling")).unwrap();
        assert_eq!(
            link_then_unlink(&from, &s.0.join("dangling")).unwrap(),
            Moved::Occupied
        );
        // 元が無いのは本当の失敗（未対応として呼び出し側に任せない）
        assert_eq!(
            link_then_unlink(&s.0.join("missing"), &s.0.join("free"))
                .unwrap_err()
                .kind(),
            io::ErrorKind::NotFound
        );
    }
    #[cfg(unix)]
    #[test]
    fn the_hard_link_way_returns_a_missing_source_as_a_failure_and_other_refusals_as_unsupported() {
        let s = Scratch::new();
        let mut removed = 0;
        let mut remove = |_: &Path| {
            removed += 1;
            Ok(())
        };
        // 元が無い: 失敗。何も作らず、元の名前を消しにも行かない
        let error = link_then_unlink_with(&s.0.join("missing"), &s.0.join("free"), &mut remove)
            .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::NotFound);
        assert!(!s.0.join("free").exists());
        // 移動先のフォルダーが無いのも、本当の失敗
        let (from, to) = (s.0.join("from.bin"), s.0.join("none").join("to.bin"));
        fs::write(&from, b"new").unwrap();
        let error = link_then_unlink_with(&from, &to, &mut remove).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::NotFound);
        assert_eq!(fs::read(&from).unwrap(), b"new", "元は変えない");
        // ほかの断り（フォルダーへのリンクは作れない）は、今までどおり未対応
        let dir = s.0.join("dir");
        fs::create_dir(&dir).unwrap();
        assert_eq!(
            link_then_unlink_with(&dir, &s.0.join("linked"), &mut remove).unwrap(),
            Moved::Unsupported
        );
        assert_eq!(removed, 0);
    }
    #[cfg(unix)]
    #[test]
    fn a_hard_link_move_that_cannot_remove_the_old_name_still_commits_and_leaves_no_hidden_file() {
        // リンクは作れたが元の名前を消せない: 保存先は確定している（Done）ので保存は成功し、保存先と同じ実体を指す隠しファイルは
        // 落とすときの後始末が消す
        let s = Scratch::new();
        let mut t = SaveTarget::create(s.file()).unwrap();
        let mut refused = 0;
        t.save_moving(
            &project(),
            |from, to| {
                link_then_unlink_with(from, to, &mut |path| {
                    assert!(path.exists(), "消そうとした時点で元の名前はまだある");
                    refused += 1;
                    Err(io::Error::from(io::ErrorKind::PermissionDenied))
                })
            },
            |_| Ok(()),
        )
        .unwrap();
        assert_eq!(refused, 1);
        assert_eq!(s.names(), ["sample.pgt"], "隠しファイルが残らない");
        assert_bytes(
            &fs::read(s.file()).unwrap(),
            &project().to_bytes().unwrap(),
            "保存先",
        );
        // 単体でも: 消せなくても Done で、リンクは両方の名前に残る（消し直すのは呼ぶ側）
        let (from, to) = (s.0.join("from.bin"), s.0.join("to.bin"));
        fs::write(&from, b"new").unwrap();
        let moved = link_then_unlink_with(&from, &to, &mut |_| {
            Err(io::Error::from(io::ErrorKind::PermissionDenied))
        });
        assert_eq!(moved.unwrap(), Moved::Done);
        assert_eq!(
            (fs::read(&from).unwrap(), fs::read(&to).unwrap()),
            (b"new".to_vec(), b"new".to_vec())
        );
    }
    #[test]
    fn a_file_system_that_cannot_move_without_replacing_still_saves_and_still_checks() {
        // 置き換えない移動の使えない場所でも、断らずに保存できる（確かめ直してから置き換える移動）
        let s = Scratch::new();
        let mut t = SaveTarget::create(s.file()).unwrap();
        t.save_moving(&project(), |_, _| Ok(Moved::Unsupported), |_| Ok(()))
            .unwrap();
        assert_eq!(s.names(), ["sample.pgt"]);
        assert_bytes(
            &fs::read(s.file()).unwrap(),
            &project().to_bytes().unwrap(),
            "保存先",
        );
        // 確かめ直しは働く: 未対応と分かった後に外から作られていても上書きしない
        let s = Scratch::new();
        let mut t = SaveTarget::create(s.file()).unwrap();
        let error = t.save_moving(
            &project(),
            |_, to| {
                fs::write(to, b"external").unwrap();
                Ok(Moved::Unsupported)
            },
            |_| Ok(()),
        );
        assert!(matches!(error, Err(Error::SaveConflict(_))), "{error:?}");
        assert_eq!(fs::read(s.file()).unwrap(), b"external");
        assert!(s.leftovers().is_empty());
        // 移動そのものの本当の失敗は失敗として返し、何も残さない
        let s = Scratch::new();
        let mut t = SaveTarget::create(s.file()).unwrap();
        let error = t.save_moving(
            &project(),
            |_, _| Err(io::Error::from(io::ErrorKind::PermissionDenied)),
            |_| Ok(()),
        );
        assert!(
            matches!(&error, Err(Error::Io(e)) if e.kind() == io::ErrorKind::PermissionDenied),
            "{error:?}"
        );
        assert!(s.names().is_empty(), "{:?}", s.names());
    }
    /// 保証の射程: 同じ新規の保存先へ同時に着いた保存のうち、勝つのは 1 つで中身は無傷（実際の保存はロックで直列になり、負けた側は
    /// 進行中か保存先の占有で断られる）。最後の確かめから置き換えない移動までの隙間に作られた保存先を上書きしないことは、
    /// この試験では見えず、`a_new_target_created_between_the_last_check_and_the_move_is_not_overwritten` が担う。
    #[test]
    fn several_savers_racing_for_one_new_target_leave_exactly_one_winner_intact() {
        const SAVERS: usize = 6;
        let s = Scratch::new();
        let base = project();
        // 保存先を取る（`create`）は全員ぶん先に済ませる。先に勝った保存が終わってから着いた側が「保存先が既にあります」で
        // create の時点で落ちると、競争ではなくなる。全員が同じ「まだ無い」保存先を持って、Barrier で揃えてから保存を始める
        let mut targets: Vec<(SaveTarget, Project)> = (0..SAVERS)
            .map(|i| {
                (
                    SaveTarget::create(s.file()).unwrap(),
                    changed(&base, &format!("競争 {i}")),
                )
            })
            .collect();
        let gate = std::sync::Barrier::new(SAVERS);
        let results: Vec<(Result<FileStamp>, Vec<u8>)> = std::thread::scope(|scope| {
            let handles: Vec<_> = targets
                .iter_mut()
                .map(|(target, mine)| {
                    let gate = &gate;
                    scope.spawn(move || {
                        gate.wait();
                        (target.save(mine), mine.to_bytes().unwrap())
                    })
                })
                .collect();
            handles.into_iter().map(|h| h.join().unwrap()).collect()
        });
        let winners: Vec<_> = results.iter().filter(|(r, _)| r.is_ok()).collect();
        assert_eq!(
            winners.len(),
            1,
            "{:?}",
            results.iter().map(|(r, _)| r.is_ok()).collect::<Vec<_>>()
        );
        // 負けた側は外部の変更・進行中として断られ、勝った側の中身がそのまま残る
        for (r, _) in &results {
            if let Err(e) = r {
                assert!(matches!(e, Error::SaveConflict(_)), "{e:?}");
            }
        }
        assert_bytes(&fs::read(s.file()).unwrap(), &winners[0].1, "保存先");
        assert_eq!(s.names(), ["sample.pgt"]);
    }
    #[test]
    fn overwriting_an_existing_target_still_replaces() {
        // 置き換えない移動は、新規の保存先と退避の最終の名前だけ。開いた保存先への上書きは、印を確かめた上で置き換える
        let s = Scratch::new();
        let (p, mut t) = open_original(&s);
        let next = changed(&p, "上書き");
        let backups = s.backups();
        t.save_moving(
            &next,
            |from, to| {
                assert_eq!(
                    to.parent(),
                    Some(backups.as_path()),
                    "上書きは置き換えない移動を通らない: {to:?}"
                );
                move_without_replacing(from, to)
            },
            |_| Ok(()),
        )
        .unwrap();
        assert_bytes(
            &fs::read(s.file()).unwrap(),
            &next.to_bytes().unwrap(),
            "保存先",
        );
    }
    #[cfg(windows)]
    #[test]
    fn a_new_target_with_a_path_longer_than_max_path_is_saved() {
        let s = Scratch::new();
        let mut dir = s.0.clone();
        for i in 0..12 {
            dir.push(format!("deep-folder-name-{i:02}"));
        }
        assert!(dir.as_os_str().len() > 260);
        let target = dir.join("sample.pgt");
        let mut t = SaveTarget::create(&target).unwrap();
        t.save(&project()).unwrap();
        assert_bytes(
            &fs::read(&target).unwrap(),
            &project().to_bytes().unwrap(),
            "保存先",
        );
        // 長い名前でも、先にあれば置き換えずに断る
        let mut again = SaveTarget::create(dir.join("other.pgt")).unwrap();
        let error = again.save_moving(
            &project(),
            |from, to| {
                fs::write(to, b"external").unwrap();
                move_without_replacing(from, to)
            },
            |_| Ok(()),
        );
        assert!(matches!(error, Err(Error::SaveConflict(_))), "{error:?}");
        assert_eq!(fs::read(dir.join("other.pgt")).unwrap(), b"external");
    }

    // ───────────── 拡張子とフォルダー ─────────────

    #[test]
    fn a_name_that_does_not_end_in_pgt_is_refused_before_touching_disk() {
        let s = Scratch::new();
        for bad in [
            "doc.txt",
            "doc.pgt.bak",
            "doc",
            "doc.pgt~",
            "doc.yl",
            ".pgt",
            "doc.pgtx",
            "doc.pgt ",
        ] {
            let path = s.0.join("sub").join(bad);
            let error = SaveTarget::create(&path).unwrap_err();
            assert!(
                matches!(&error, Error::SaveConflict(why) if why.contains("名前が .pgt で終わっていません")),
                "{bad}: {error:?}"
            );
        }
        assert!(SaveTarget::create(Path::new("")).is_err());
        assert!(!s.0.join("sub").exists(), "フォルダーも作らない");
        assert!(s.names().is_empty());
        // 大文字小文字は問わない
        for ok in ["a.pgt", "a.PGT", "a.Pgt", "日本語の名前.pgt", "a.b.pgt"] {
            SaveTarget::create(s.0.join(ok)).unwrap();
        }
    }
    #[test]
    fn opening_a_file_with_another_name_is_allowed_but_saving_it_is_refused() {
        // C# の Load は名前を見ない。保存だけが名前を確かめる
        let s = Scratch::new();
        let path = s.0.join("renamed.bin");
        fs::write(&path, ORIGINAL).unwrap();
        let (p, mut t) = SaveTarget::open(&path).unwrap();
        let error = t.save(&p).unwrap_err();
        assert!(
            matches!(&error, Error::SaveConflict(why) if why.contains(".pgt")),
            "{error:?}"
        );
        assert_eq!(fs::read(&path).unwrap(), ORIGINAL);
        assert_eq!(s.names(), ["renamed.bin"]);
    }
    #[test]
    fn a_missing_folder_is_created_for_a_new_target() {
        let s = Scratch::new();
        let nested = s.0.join("a").join("b").join("doc.pgt");
        let mut t = SaveTarget::create(&nested).unwrap();
        assert!(!s.0.join("a").exists(), "create はまだ作らない");
        t.save(&project()).unwrap();
        assert_bytes(
            &fs::read(&nested).unwrap(),
            &project().to_bytes().unwrap(),
            "保存先",
        );
        assert_eq!(
            fs::read_dir(nested.parent().unwrap()).unwrap().count(),
            1,
            "ロックも一時ファイルも残らない"
        );
        // 開き直せて、上書きでは退避する
        let (p, mut t) = SaveTarget::open(&nested).unwrap();
        t.save(&changed(&p, "入れ子の上書き")).unwrap();
        assert_eq!(backups(&nested).unwrap().len(), 1);
    }
    #[test]
    fn a_failed_new_save_removes_the_folders_it_created_but_nothing_else() {
        for point in ["flushed", "disk-verified", "before-replace", "backed-up"] {
            let s = Scratch::new();
            fs::create_dir(s.0.join("a")).unwrap();
            let target = s.0.join("a").join("b").join("c").join("doc.pgt");
            let mut t = SaveTarget::create(&target).unwrap();
            assert!(t.save_inner(&project(), fail_at(point)).is_err(), "{point}");
            // もとからあった a は残し、作った b・c は消える
            assert_eq!(s.names(), ["a"], "{point}");
            assert_eq!(fs::read_dir(s.0.join("a")).unwrap().count(), 0, "{point}");
            // そのまま保存できる
            t.save(&project()).unwrap();
            assert!(target.exists(), "{point}");
        }
    }
    #[test]
    fn invalid_content_is_refused_before_any_folder_is_made() {
        let s = Scratch::new();
        let target = s.0.join("never").join("deeper").join("doc.pgt");
        let mut t = SaveTarget::create(&target).unwrap();
        assert!(t
            .save_inner(&project(), fail_at("memory-verified"))
            .is_err());
        assert!(!s.0.join("never").exists());
        assert!(s.names().is_empty());
    }
    #[test]
    fn a_folder_that_got_something_inside_is_not_removed_after_a_failure() {
        let s = Scratch::new();
        let dir = s.0.join("a");
        let target = dir.join("doc.pgt");
        let mut t = SaveTarget::create(&target).unwrap();
        let error = t.save_inner(&project(), |phase| {
            if phase == "flushed" {
                fs::write(dir.join("mine.txt"), b"added meanwhile")?;
                return Err(Error::InvalidData("止める".into()));
            }
            Ok(())
        });
        assert!(error.is_err());
        // 中に他のものが入ったフォルダーは消さない。保存が置いたロックと一時ファイルは消える
        assert_eq!(
            fs::read_dir(&dir)
                .unwrap()
                .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .collect::<Vec<_>>(),
            ["mine.txt"]
        );
    }
    #[test]
    fn a_parent_that_is_a_file_fails_and_leaves_nothing() {
        let s = Scratch::new();
        fs::write(s.0.join("blocker"), b"a file").unwrap();
        let target = s.0.join("blocker").join("sub").join("doc.pgt");
        // 親が普通のファイルでは作れない。create は有無を確かめるだけなので通り、保存が理由を返す
        let mut t = match SaveTarget::create(&target) {
            Ok(t) => t,
            Err(e) => {
                assert!(matches!(e, Error::Io(_)), "{e:?}");
                return;
            }
        };
        let error = t.save(&project()).unwrap_err();
        assert!(matches!(error, Error::Io(_)), "{error:?}");
        assert_eq!(s.names(), ["blocker"]);
        assert_eq!(fs::read(s.0.join("blocker")).unwrap(), b"a file");
    }
    #[test]
    fn the_folder_of_an_opened_target_removed_outside_is_an_outside_change() {
        let s = Scratch::new();
        let dir = s.0.join("project");
        fs::create_dir(&dir).unwrap();
        let path = dir.join("sample.pgt");
        fs::write(&path, ORIGINAL).unwrap();
        let (p, mut t) = SaveTarget::open(&path).unwrap();
        fs::remove_dir_all(&dir).unwrap();
        let error = t.save(&p).unwrap_err();
        // 開いたファイルの場所は作り直さない（外で消されたものを、無かったことにして書き始めない）
        assert!(
            matches!(&error, Error::SaveConflict(why) if why.contains("外部で消されています")),
            "{error:?}"
        );
        assert!(!dir.exists());
    }

    // ───────── 強制終了された保存の残骸・Windows の置換の再試行 ─────────

    /// 共有違反を模す失敗（本物の判定は Windows の OS のエラー番号。ここでは種類で見分ける）。
    fn pretend_busy() -> io::Error {
        io::Error::from(io::ErrorKind::PermissionDenied)
    }
    fn is_pretend_busy(e: &io::Error) -> bool {
        e.kind() == io::ErrorKind::PermissionDenied
    }
    #[test]
    fn retrying_waits_in_growing_steps_and_never_beyond_the_budget() {
        // 4 回失敗してから通る: 待ちは 10・20・40・80 ms
        let mut slept = Vec::new();
        let mut left = 4;
        let done = retry_busy(&is_pretend_busy, &mut |d| slept.push(d), || {
            if left > 0 {
                left -= 1;
                Err(pretend_busy())
            } else {
                Ok("通った")
            }
        });
        assert_eq!(done.unwrap(), "通った");
        assert_eq!(slept, [10, 20, 40, 80].map(Duration::from_millis));
        // ずっと失敗: 待ちの合計は予算ちょうどで、その失敗を返す（待ちの 1 回ごとは 300 ms まで）
        let (mut slept, mut calls) = (Vec::new(), 0);
        let error = retry_busy::<()>(&is_pretend_busy, &mut |d| slept.push(d), || {
            calls += 1;
            Err(pretend_busy())
        })
        .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
        assert_eq!(slept.iter().sum::<Duration>(), BUSY_BUDGET);
        assert!(
            slept.iter().all(|d| *d <= Duration::from_millis(300)),
            "{slept:?}"
        );
        assert_eq!(calls, slept.len() + 1);
        // 別の失敗は待たずに返す
        let (mut slept, mut calls) = (Vec::new(), 0);
        let error = retry_busy::<()>(&is_pretend_busy, &mut |d| slept.push(d), || {
            calls += 1;
            Err(io::Error::from(io::ErrorKind::NotFound))
        })
        .unwrap_err();
        assert_eq!(
            (error.kind(), slept.len(), calls),
            (io::ErrorKind::NotFound, 0, 1)
        );
        // 本物の判定は Windows の共有違反・ロック違反・アクセス拒否だけ（Unix の置換は開いているファイルに妨げられない）
        let os = |code| io::Error::from_raw_os_error(code);
        assert_eq!(
            [os(5), os(32), os(33), os(2)].map(|e| is_busy(&e)),
            [cfg!(windows), cfg!(windows), cfg!(windows), false]
        );
    }
    #[test]
    fn a_busy_replace_is_retried_until_it_goes_through() {
        let s = Scratch::new();
        let (p, mut t) = open_original(&s);
        let next = changed(&p, "共有違反のあと");
        let (mut busy_left, mut slept) = (3, Vec::new());
        let stamp = t
            .save_replacing(
                &next,
                |from, to| {
                    if busy_left > 0 {
                        busy_left -= 1;
                        return Err(pretend_busy());
                    }
                    fs::rename(from, to)
                },
                is_pretend_busy,
                |d| slept.push(d),
            )
            .unwrap();
        assert_eq!(slept, [10, 20, 40].map(Duration::from_millis));
        assert_eq!(read_stamp(&s.file()).unwrap(), stamp);
        assert!(s.leftovers().is_empty(), "{:?}", s.names());
        assert_eq!(s.kept(), [ORIGINAL.to_vec()]);
    }
    #[test]
    fn a_replace_that_stays_busy_fails_cleanly_and_keeps_the_original() {
        let s = Scratch::new();
        let (p, mut t) = open_original(&s);
        let before = t.stamp().unwrap().clone();
        let mut slept = Vec::new();
        let error = t
            .save_replacing(
                &changed(&p, "通らない"),
                |_, _| Err(pretend_busy()),
                is_pretend_busy,
                |d| slept.push(d),
            )
            .unwrap_err();
        assert!(
            matches!(&error, Error::Io(e) if is_pretend_busy(e)),
            "{error:?}"
        );
        assert_eq!(slept.iter().sum::<Duration>(), BUSY_BUDGET);
        assert_bytes(&fs::read(s.file()).unwrap(), ORIGINAL, "保存先");
        assert_eq!(
            t.stamp().unwrap(),
            &before,
            "印は変えない（次の保存がそのまま通る）"
        );
        assert!(s.leftovers().is_empty(), "{:?}", s.names());
        assert!(
            !s.backups().exists(),
            "置換に至らなかった保存は退避を残さない"
        );
        t.save(&changed(&p, "次の保存")).unwrap();
    }
    /// ファイルの位置で持つ形で開いたとき（`open_by_handle`）の閾値。保存のあとのプロジェクトも、同じ形で持たせる。
    const BY_HANDLE: Thresholds = Thresholds {
        keep_in_memory: 0,
        ..Thresholds::REAL
    };
    /// 開いたエントリをファイルの位置で持つ形（メモリに残さない）で開く。
    fn open_by_handle(s: &Scratch) -> (Project, SaveTarget, String) {
        fs::write(s.file(), ORIGINAL).unwrap();
        let (p, t) = BY_HANDLE.scoped(|| SaveTarget::open(s.file()).unwrap());
        let name = p
            .original_archive()
            .entries()
            .iter()
            .find(|(_, b)| !b.is_empty() && b.in_memory().is_none())
            .map(|(n, _)| n.clone())
            .expect("ファイルの位置で持つエントリ");
        (p, t, name)
    }
    #[test]
    fn our_own_handles_are_let_go_only_after_a_wait_and_taken_again_when_the_replace_fails() {
        // 置き換えの規則が POSIX でないファイルシステム（FAT など）は、開いているファイルを置き換えられない: 手放さずに待っても通らない
        // ので、`RELEASE_AFTER` 待ったところで自分のハンドルを手放し、残りの待ちでやり直す。置き換えられたら、古い写しは読もうとすると
        // 断る（保存した後のプロジェクトは新しいファイルを読める）
        BY_HANDLE.scoped(|| {
            let s = Scratch::new();
            let (p, mut t, name) = open_by_handle(&s);
            let blob = p.original_archive().entries()[&name].clone();
            let want = blob.bytes().unwrap();
            let mut slept = Vec::new();
            let report = t
                .save_replacing_report(
                    &changed(&p, "手放す"),
                    |from, to| {
                        // 自分のハンドルが開いている間は、置き換えられない
                        if blob.bytes().is_ok() {
                            return Err(pretend_busy());
                        }
                        fs::rename(from, to)
                    },
                    is_pretend_busy,
                    |d| slept.push(d),
                )
                .unwrap();
            assert_eq!(
                slept.iter().sum::<Duration>(),
                RELEASE_AFTER,
                "手放す前に、手放さずに待った合計"
            );
            let refused = blob.bytes().unwrap_err();
            assert!(
                refused.to_string().contains(pigmentra_io::SOURCE_RELEASED),
                "{refused:?}"
            );
            let saved = report.project.unwrap();
            let from_new = saved.original_archive().entries()[&name].bytes().unwrap();
            assert_eq!(
                from_new, want,
                "保存した後のプロジェクトは新しいファイルから同じ中身を読む"
            );
            // 置き換えられなかったときは、全部の待ちを使い切って、掴み直して今までどおり読める
            let s = Scratch::new();
            let (p, mut t, name) = open_by_handle(&s);
            let blob = p.original_archive().entries()[&name].clone();
            let want = blob.bytes().unwrap();
            let mut slept = Vec::new();
            let error = t.save_replacing(
                &changed(&p, "通らない"),
                |_, _| Err(pretend_busy()),
                is_pretend_busy,
                |d| slept.push(d),
            );
            assert!(error.is_err());
            assert_eq!(slept.iter().sum::<Duration>(), BUSY_BUDGET);
            assert_eq!(blob.bytes().unwrap(), want, "掴み直して読める");
            t.save(&changed(&p, "次の保存")).unwrap();
        });
    }
    #[test]
    fn a_replace_that_goes_through_within_the_wait_keeps_our_handles() {
        // NTFS で外のツール（ウイルス対策・同期・Unity の取り込み）が一時的に掴んでいるだけなら、自分のハンドルは原因ではない: 手放さずに
        // 待って通り、保存前のプロジェクトの写しも読めたまま
        BY_HANDLE.scoped(|| {
            let s = Scratch::new();
            let (p, mut t, name) = open_by_handle(&s);
            let blob = p.original_archive().entries()[&name].clone();
            let want = blob.bytes().unwrap();
            let (mut busy_left, mut slept, mut readable) = (3, Vec::new(), Vec::new());
            let report = t
                .save_replacing_report(
                    &changed(&p, "外のツールが掴んでいた"),
                    |from, to| {
                        readable.push(blob.bytes().is_ok());
                        if busy_left > 0 {
                            busy_left -= 1;
                            return Err(pretend_busy());
                        }
                        fs::rename(from, to)
                    },
                    is_pretend_busy,
                    |d| slept.push(d),
                )
                .unwrap();
            assert_eq!(slept, [10, 20, 40].map(Duration::from_millis));
            assert_eq!(readable, [true; 4], "どの試みでも手放していない");
            assert_eq!(blob.bytes().unwrap(), want, "保存前の写しも読める");
            let saved = report.project.unwrap();
            assert_eq!(
                saved.original_archive().entries()[&name].bytes().unwrap(),
                want
            );
        });
    }
    #[test]
    fn the_project_a_save_returns_is_found_again_by_the_next_busy_replace() {
        // 保存後のプロジェクトのハンドルは、置き場の名前を保存先へ付け替えてある（`Project::moved_to`）。付け替えが落ちると、次の保存で、
        // 置換の邪魔になっているこのハンドルを手放す相手として見つけられず、FAT・exFAT・SMB では 2 回目以降の上書き保存が待ちを使い切って
        // 必ず失敗する（掴み直しも、もう無い一時ファイルの名前を開くので掴めない）
        BY_HANDLE.scoped(|| {
            for first_busy in [false, true] {
                let s = Scratch::new();
                let (p, mut t, name) = open_by_handle(&s);
                let before = p.original_archive().entries()[&name].clone();
                let want = before.bytes().unwrap();
                // 1 回目の保存（普通の保存と、最初の置換が共有違反で手放した保存）
                let first = if first_busy {
                    t.save_replacing_report(
                        &changed(&p, "1 回目"),
                        |from, to| if before.bytes().is_ok() { Err(pretend_busy()) } else { fs::rename(from, to) },
                        is_pretend_busy,
                        |_| {},
                    )
                } else {
                    t.save_with(&changed(&p, "1 回目"), BackupKeep::All)
                }
                .unwrap();
                let saved = first.project.unwrap();
                let entry = saved.original_archive().entries()[&name].clone();
                assert!(entry.in_memory().is_none(), "ファイルの位置で持つ");
                assert_eq!(entry.bytes().unwrap(), want, "first_busy={first_busy}");
                // 2 回目の保存: 保存後のハンドルが開いている間は置き換えられない（FAT のように）。見つけて手放せば通る
                let mut released_before_the_replace = false;
                let second = t
                    .save_replacing_report(
                        &changed(&saved, "2 回目"),
                        |from, to| {
                            if entry.bytes().is_ok() {
                                return Err(pretend_busy());
                            }
                            released_before_the_replace = true;
                            fs::rename(from, to)
                        },
                        is_pretend_busy,
                        |_| {},
                    )
                    .expect("保存後のハンドルを手放す相手として見つけられない（置き場の名前の付け替えが落ちている）");
                assert!(released_before_the_replace, "first_busy={first_busy}");
                let refused = entry.bytes().unwrap_err();
                assert!(refused.to_string().contains(pigmentra_io::SOURCE_RELEASED), "{refused:?}");
                let latest = second.project.unwrap();
                assert_eq!(latest.original_archive().entries()[&name].bytes().unwrap(), want, "first_busy={first_busy}");
            }
        });
    }
    #[test]
    fn a_small_project_does_not_keep_its_file_open_but_a_big_one_does() {
        // 小さなエントリだけの .pgt は、開いたあとファイルを持たない（Windows で外の改名・削除・上書きを妨げない）。大きなエントリが
        // あるときだけ、開いたハンドルを持つ
        let s = Scratch::new();
        let (p, _t) = open_original(&s);
        assert!(
            release_at(&s.file()).is_empty(),
            "小さなエントリだけ: ハンドルを持たない"
        );
        drop(p);
        let s = Scratch::new();
        let (p, _t, _) = open_by_handle(&s);
        let released = release_at(&s.file());
        assert!(
            !released.is_empty(),
            "大きなエントリがあれば、ハンドルを持つ"
        );
        released.reacquire();
        drop(p);
    }
    #[test]
    fn a_busy_move_of_a_new_target_is_retried_and_leaves_nothing() {
        let s = Scratch::new();
        let p = project();
        let mut t = SaveTarget::create(s.file()).unwrap();
        let (mut busy_left, mut slept) = (3, Vec::new());
        t.save_moving_busy(
            &p,
            |from, to| {
                if busy_left > 0 {
                    busy_left -= 1;
                    return Err(pretend_busy());
                }
                move_without_replacing(from, to)
            },
            is_pretend_busy,
            |d| slept.push(d),
        )
        .unwrap();
        assert_eq!(slept, [10, 20, 40].map(Duration::from_millis));
        assert_bytes(
            &fs::read(s.file()).unwrap(),
            &p.to_bytes().unwrap(),
            "保存先",
        );
        assert_eq!(s.names(), ["sample.pgt"], "一時ファイルとロックは残らない");
        // ずっと共有違反: 予算を使い切って、何も作らず失敗する
        let s = Scratch::new();
        let mut t = SaveTarget::create(s.file()).unwrap();
        let mut slept = Vec::new();
        let error = t
            .save_moving_busy(
                &p,
                |_, _| Err(pretend_busy()),
                is_pretend_busy,
                |d| slept.push(d),
            )
            .unwrap_err();
        assert!(
            matches!(&error, Error::Io(e) if is_pretend_busy(e)),
            "{error:?}"
        );
        assert_eq!(slept.iter().sum::<Duration>(), BUSY_BUDGET);
        assert!(s.names().is_empty(), "{:?}", s.names());
    }
    #[test]
    fn a_busy_move_of_a_backup_is_retried_and_a_failure_leaves_no_backup() {
        let s = Scratch::new();
        let (p, mut t) = open_original(&s);
        let backups = s.backups();
        let (mut busy_left, mut slept) = (3, Vec::new());
        t.save_moving_busy(
            &changed(&p, "退避の移動"),
            |from, to| {
                // 置き換える移動（保存先の上書き）は別の口。ここへ来るのは退避の最終の名前への移動だけ
                assert_eq!(to.parent(), Some(backups.as_path()), "{to:?}");
                if busy_left > 0 {
                    busy_left -= 1;
                    return Err(pretend_busy());
                }
                move_without_replacing(from, to)
            },
            is_pretend_busy,
            |d| slept.push(d),
        )
        .unwrap();
        assert_eq!(slept, [10, 20, 40].map(Duration::from_millis));
        assert_eq!(s.kept(), [ORIGINAL.to_vec()]);
        assert_eq!(
            s.backup_dir_names(),
            s.kept_names(),
            "退避の一時ファイルは残らない"
        );
        assert!(s.leftovers().is_empty(), "{:?}", s.names());
        // ずっと共有違反: 予算を使い切って失敗し、退避（作ったフォルダーごと）も保存先の変更も残さない
        let s = Scratch::new();
        let (p, mut t) = open_original(&s);
        let before = t.stamp().unwrap().clone();
        let mut slept = Vec::new();
        let error = t
            .save_moving_busy(
                &changed(&p, "退避が移せない"),
                |_, _| Err(pretend_busy()),
                is_pretend_busy,
                |d| slept.push(d),
            )
            .unwrap_err();
        assert!(
            matches!(&error, Error::Io(e) if is_pretend_busy(e)),
            "{error:?}"
        );
        assert_eq!(slept.iter().sum::<Duration>(), BUSY_BUDGET);
        assert!(!s.backups().exists(), "{:?}", s.names());
        assert_bytes(&fs::read(s.file()).unwrap(), ORIGINAL, "保存先");
        assert_eq!(t.stamp().unwrap(), &before);
        assert_eq!(s.names(), ["sample.pgt"]);
        t.save(&changed(&p, "次の保存")).unwrap();
    }
    #[test]
    fn leftover_names_are_only_this_targets_own_temporary_files() {
        for (found, ours) in [
            (".sample.pgt.123-4.pending~", true),
            (".sample.pgt.1-0.pending~", true),
            (".sample.pgt.123.pending~", false),
            (".sample.pgt.a-4.pending~", false),
            (".sample.pgt.123-.pending~", false),
            ("sample.pgt.123-4.pending~", false),
            (".other.pgt.123-4.pending~", false),
            (".sample.pgt.123-4.pending", false),
            (".sample.pgt.save.lock~", false),
            (".sample.pgt.notes.pending~", false),
            ("..sample.pgt.123-4.pending~", false),
        ] {
            assert_eq!(is_leftover_name("sample.pgt", found), ours, "{found}");
        }
    }
    /// 前の保存の残骸（保存の一時ファイル・退避の一時ファイル）と、触ってはいけない似た名前のファイルを置く。
    fn plant_leftovers(s: &Scratch) -> (Vec<PathBuf>, Vec<PathBuf>) {
        fs::create_dir_all(s.backups()).unwrap();
        let stale = vec![
            s.0.join(".sample.pgt.4242-1.pending~"),
            s.backups().join(".sample.pgt.4242-2.pending~"),
        ];
        let others = vec![
            s.0.join(".other.pgt.4242-1.pending~"),
            s.0.join(".sample.pgt.notes.pending~"),
            s.0.join("sample.pgt.4242-1.pending~"),
            s.backups().join(".other.pgt.4242-2.pending~"),
        ];
        for p in stale.iter().chain(&others) {
            fs::write(p, b"cut off").unwrap();
        }
        (stale, others)
    }
    #[test]
    fn the_next_save_clears_this_targets_leftovers_and_only_those() {
        let s = Scratch::new();
        let (p, mut t) = open_original(&s);
        let (stale, others) = plant_leftovers(&s);
        t.save(&changed(&p, "残骸のあと")).unwrap();
        assert!(stale.iter().all(|f| !f.exists()), "{:?}", s.names());
        assert!(
            others.iter().all(|f| f.exists()),
            "別の保存先・別の形・利用者のファイルには触らない"
        );
        assert_eq!(fs::read(&others[0]).unwrap(), b"cut off");
        assert_eq!(s.kept(), [ORIGINAL.to_vec()]);
    }
    #[test]
    fn leftovers_stay_while_someone_else_holds_the_lock_or_locks_are_unavailable() {
        // 別の保存が進行中（ロックを持っている）: 断られ、その保存の一時ファイルかもしれないものには触らない
        let s = Scratch::new();
        let (p, mut t) = open_original(&s);
        let (stale, _) = plant_leftovers(&s);
        let _held = hold(&s.lock());
        assert!(matches!(
            t.save(&changed(&p, "断られる")),
            Err(Error::SaveConflict(_))
        ));
        assert!(stale.iter().all(|f| f.exists()));
        drop(_held);
        // ロックの使えないファイルシステム: 誰も保存していないと確かめられないので、触らない（保存は通る）
        t.save_locking(
            &changed(&p, "ロックの無い場所"),
            unsupported_lock,
            |_| Ok(()),
        )
        .unwrap();
        assert!(stale.iter().all(|f| f.exists()), "{:?}", s.names());
        // ロックが取れれば片付く
        t.save(&changed(&p, "取れる")).unwrap();
        assert!(stale.iter().all(|f| !f.exists()), "{:?}", s.names());
    }
    #[cfg(unix)]
    #[test]
    fn a_symlinked_backup_folder_is_never_swept() {
        // リンクの先は利用者のフォルダー: 保存は断り、退避しない設定で保存しても、中の一時ファイルの形のものを消さない
        let s = Scratch::new();
        let (p, mut t) = open_original(&s);
        let elsewhere = s.0.join("elsewhere");
        fs::create_dir(&elsewhere).unwrap();
        let theirs = elsewhere.join(".sample.pgt.4242-2.pending~");
        fs::write(&theirs, b"someone else's").unwrap();
        std::os::unix::fs::symlink(&elsewhere, s.backups()).unwrap();
        assert!(matches!(
            t.save(&changed(&p, "断られる")),
            Err(Error::SaveConflict(_))
        ));
        assert_eq!(fs::read(&theirs).unwrap(), b"someone else's");
        t.save_with(&changed(&p, "退避しない"), BackupKeep::Count(0))
            .unwrap();
        assert_eq!(fs::read(&theirs).unwrap(), b"someone else's");
        // 確かめたあとでリンクに替えられても、見直して触らない
        sweep_backup_leftovers(&s.backups(), "sample.pgt");
        assert_eq!(fs::read(&theirs).unwrap(), b"someone else's");
        assert!(fs::symlink_metadata(s.backups())
            .unwrap()
            .file_type()
            .is_symlink());
    }
    #[test]
    fn a_save_that_makes_no_backup_leaves_the_backup_place_alone() {
        // 退避しない設定では置き場に触らない: 一時ファイルの形の残りも、退避を作る保存が来るまで置いたまま（保存先の隣の残りは片付く）
        let s = Scratch::new();
        let (p, mut t) = open_original(&s);
        let (stale, others) = plant_leftovers(&s);
        let in_place = fs::read_dir(s.backups()).unwrap().count();
        t.save_with(&changed(&p, "退避しない"), BackupKeep::Count(0))
            .unwrap();
        assert!(!stale[0].exists(), "保存先の隣の残りは片付く");
        assert!(
            stale[1].exists() && others.iter().all(|f| f.exists()),
            "{:?}",
            s.backup_dir_names()
        );
        assert_eq!(fs::read_dir(s.backups()).unwrap().count(), in_place);
        // 退避を作る保存になれば片付く
        t.save(&changed(&p, "退避する")).unwrap();
        assert!(!stale[1].exists(), "{:?}", s.backup_dir_names());
        assert!(others.iter().all(|f| f.exists()));
        // 新規の保存先には前の版が無く、置き場には触らない
        let s = Scratch::new();
        fs::create_dir(s.backups()).unwrap();
        let theirs = s.backups().join(".sample.pgt.4242-2.pending~");
        fs::write(&theirs, b"cut off").unwrap();
        SaveTarget::create(s.file())
            .unwrap()
            .save(&project())
            .unwrap();
        assert!(theirs.exists());
    }
    #[test]
    fn a_backup_is_written_under_a_temporary_name_and_only_the_finished_one_counts() {
        let s = Scratch::new();
        let (p, mut t) = open_original(&s);
        let mut at_copied = None;
        t.save_inner(&changed(&p, "退避の途中"), |phase| {
            if phase == "backup-copied" {
                at_copied = Some((s.backup_dir_names(), s.kept_names()));
            }
            Ok(())
        })
        .unwrap();
        // 写し終えた時点では、一時の名前（隠れる名前）だけがあり、退避としては数えられない
        let (names, kept) = at_copied.expect("通った");
        assert_eq!(names.len(), 1, "{names:?}");
        assert!(
            names[0].starts_with(".sample.pgt.") && names[0].ends_with(".pending~"),
            "{names:?}"
        );
        assert!(kept.is_empty(), "{kept:?}");
        // 終わると、最終の名前の退避が 1 つだけ（一時の名前は残らない）
        assert_eq!(s.kept_names().len(), 1);
        assert_eq!(s.backup_dir_names(), s.kept_names());
        assert_eq!(s.kept(), [ORIGINAL.to_vec()]);
    }

    const ABORT_AT: &str = "PIGMENTRA_STORE_ABORT_AT";
    const ABORT_DIR: &str = "PIGMENTRA_STORE_ABORT_DIR";
    /// 子プロセスの本体（次の試験が起こす。環境変数が無ければ何もしない）: 保存の途中で `abort` する（`Drop` は走らない）。
    #[test]
    fn killed_save_child() {
        let (Ok(at), Ok(dir)) = (std::env::var(ABORT_AT), std::env::var(ABORT_DIR)) else {
            return;
        };
        let (p, mut t) = SaveTarget::open(Path::new(&dir).join("sample.pgt")).unwrap();
        let _ = t.save_inner(&changed(&p, "落ちる保存"), |phase| {
            if phase == at {
                std::process::abort();
            }
            Ok(())
        });
        // 途中で落ちなかった
        std::process::exit(3);
    }
    #[test]
    fn a_save_killed_midway_leaves_leftovers_that_the_next_save_clears() {
        for at in ["flushed", "backup-copied"] {
            let s = Scratch::new();
            let (p, mut t) = open_original(&s);
            // 退避を 1 つ作っておく（保持数の 1 枠。切れた写しがこの数を食わないこと）
            t.save(&changed(&p, "1 回目")).unwrap();
            let before = fs::read(s.file()).unwrap();
            let status = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "store::killed_save_child", "--test-threads=1"])
                .env(ABORT_AT, at)
                .env(ABORT_DIR, &s.0)
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status()
                .unwrap();
            assert!(
                !status.success() && status.code() != Some(3),
                "{at}: 途中で落ちる子: {status:?}"
            );
            // 落ちた子の残骸: 保存先は前の版のまま、保存の一時ファイルとロックのファイルが残る
            assert_eq!(fs::read(s.file()).unwrap(), before, "{at}");
            let left = s.leftovers();
            assert!(
                left.iter().any(|n| n.ends_with(".pending~")),
                "{at}: {left:?}"
            );
            assert!(
                left.iter().any(|n| n.ends_with(".save.lock~")),
                "{at}: {left:?}"
            );
            // 退避の一時ファイル（写し終えたあとで落ちた形）は退避として数えない
            assert_eq!(s.kept_names().len(), 1, "{at}: {:?}", s.backup_dir_names());
            if at == "backup-copied" {
                assert!(
                    s.backup_dir_names()
                        .iter()
                        .any(|n| n.ends_with(".pending~")),
                    "{at}"
                );
            }
            // 次の保存が、誰も保存していないと確かめて（ロックが取れる）片付ける
            t.save(&changed(&p, "3 回目")).unwrap();
            assert!(s.leftovers().is_empty(), "{at}: {:?}", s.names());
            let mut kept = s.kept_names();
            kept.sort();
            assert_eq!(s.backup_dir_names(), kept, "{at}: 一時の名前は残らない");
            assert_eq!(kept.len(), 2, "{at}");
        }
    }

    /// （Windows でだけ回る。Linux では、`cargo check --target x86_64-pc-windows-gnu` で型まで確かめる）一時ファイルとロックは隠し属性つきで
    /// 作り、保存した .pgt と退避は隠さない。
    #[cfg(windows)]
    #[test]
    fn temporary_files_and_the_lock_are_hidden_and_the_saved_files_are_not() {
        use std::os::windows::fs::MetadataExt;
        const HIDDEN: u32 = 0x2;
        let s = Scratch::new();
        let (p, mut t) = open_original(&s);
        let mut seen = Vec::new();
        t.save_inner(&changed(&p, "隠し属性"), |phase| {
            if phase == "backup-copied" {
                for entry in fs::read_dir(&s.0)
                    .unwrap()
                    .chain(fs::read_dir(s.backups()).unwrap())
                {
                    let entry = entry.unwrap();
                    let name = entry.file_name().to_string_lossy().into_owned();
                    if name.ends_with(".pending~") || name.ends_with(".save.lock~") {
                        seen.push((
                            name,
                            entry.metadata().unwrap().file_attributes() & HIDDEN != 0,
                        ));
                    }
                }
            }
            Ok(())
        })
        .unwrap();
        assert_eq!(
            seen.len(),
            3,
            "保存の一時ファイル・ロック・退避の一時ファイル: {seen:?}"
        );
        assert!(seen.iter().all(|(_, hidden)| *hidden), "{seen:?}");
        for path in std::iter::once(s.file()).chain(backups(&s.file()).unwrap()) {
            assert_eq!(
                fs::metadata(&path).unwrap().file_attributes() & HIDDEN,
                0,
                "{path:?}"
            );
        }
    }
    /// （Windows でだけ回る）外のツールが削除を共有せずに保存先を開いているあいだは置き換えが共有違反になる。手放されるまで待ってやり直し、通る。
    #[cfg(windows)]
    #[test]
    fn a_real_sharing_violation_on_the_target_is_waited_out() {
        use std::os::windows::fs::OpenOptionsExt;
        let s = Scratch::new();
        let (p, mut t) = open_original(&s);
        let holder = OpenOptions::new()
            .read(true)
            .share_mode(0x1 | 0x2)
            .open(s.file())
            .unwrap();
        let release = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(400));
            drop(holder);
        });
        let started = std::time::Instant::now();
        t.save(&changed(&p, "共有違反のあと")).unwrap();
        assert!(
            started.elapsed() >= Duration::from_millis(300),
            "手放されるまで待った: {:?}",
            started.elapsed()
        );
        release.join().unwrap();
        assert_ne!(fs::read(s.file()).unwrap(), ORIGINAL);
        assert!(s.leftovers().is_empty(), "{:?}", s.names());
    }
    /// `save_with_progress` は、各段の始めを 1 度ずつ順に知らせる。外で書き換えられていて断る保存は、断るところまでの段だけ。
    #[test]
    fn progress_tells_each_stage_once_in_order_and_stops_where_a_save_is_refused() {
        let s = Scratch::new();
        let (p, mut t) = open_original(&s);
        let mut seen = Vec::new();
        t.save_with_progress(
            &changed(&p, "段の知らせ"),
            BackupKeep::All,
            &mut |stage| seen.push(stage),
        )
        .unwrap();
        assert_eq!(
            seen,
            [
                SaveStage::Counting,
                SaveStage::Writing,
                SaveStage::Verifying,
                SaveStage::Replacing
            ]
        );
        assert_eq!(
            seen.iter().map(|s| s.index()).collect::<Vec<_>>(),
            [0, 1, 2, 3]
        );
        assert_eq!(SaveStage::COUNT, 4);
        // 外で書き換えられた保存先: 数えて、ロックのあとの確かめで断る（書く段へは進まない）
        fs::write(s.file(), b"someone else").unwrap();
        let mut seen = Vec::new();
        let refused = t
            .save_with_progress(&changed(&p, "断る"), BackupKeep::All, &mut |stage| {
                seen.push(stage)
            })
            .unwrap_err();
        assert!(matches!(refused, Error::SaveConflict(_)), "{refused:?}");
        assert!(
            seen.len() <= 2 && seen.first() == Some(&SaveStage::Counting),
            "{seen:?}"
        );
        assert_bytes(
            &fs::read(s.file()).unwrap(),
            b"someone else",
            "外のファイルは潰さない",
        );
        assert!(s.leftovers().is_empty(), "{:?}", s.names());
    }
    /// 保存先の複製は、持ち主の印を動かさない。複製で保存した後、元の印のまま保存すると、外で変えられたものとして断る（印を取り違えて
    /// 上書きしない）。保存した複製の印に置き換えれば、次の保存は通る。
    #[test]
    fn a_cloned_target_keeps_the_owners_stamp_until_it_is_replaced_by_the_saved_one() {
        let s = Scratch::new();
        let (p, mut owner) = open_original(&s);
        let mut copy = owner.clone();
        assert_eq!(owner.stamp(), copy.stamp());
        let after = changed(&p, "複製で保存");
        copy.save(&after).unwrap();
        assert_ne!(owner.stamp(), copy.stamp());
        let written = fs::read(s.file()).unwrap();
        let refused = owner.save(&changed(&after, "元の印のまま")).unwrap_err();
        assert!(
            matches!(&refused, Error::SaveConflict(why) if why.contains("外部で変更")),
            "{refused:?}"
        );
        assert_bytes(
            &fs::read(s.file()).unwrap(),
            &written,
            "断ったので、複製の保存のまま",
        );
        owner = copy;
        owner
            .save(&changed(&after, "複製の印で置き換えた"))
            .unwrap();
        assert_ne!(fs::read(s.file()).unwrap(), written);
        assert!(s.leftovers().is_empty(), "{:?}", s.names());
    }
    /// 書いた一時ファイルが（書いた直後に）壊れていたら、置換の前に断る。断る理由は、確かめを動かすスレッド数に依らず同じで、保存先は前の
    /// ままで、一時ファイルもロックも残さない。
    #[test]
    fn a_broken_temporary_file_is_refused_before_the_replace_for_the_same_reason_at_any_thread_count(
    ) {
        let reasons: Vec<String> = [1usize, 2, 8]
            .into_iter()
            .map(|threads| {
                let s = Scratch::new();
                let (p, mut t) = open_original(&s);
                let pool = rayon::ThreadPoolBuilder::new()
                    .num_threads(threads)
                    .build()
                    .unwrap();
                let folder = s.0.clone();
                let error = pool
                    .install(|| {
                        t.save_inner(&changed(&p, "壊す"), |phase| {
                            if phase == "flushed" {
                                // 書き終えた一時ファイルの真ん中あたりの 1 バイトを書き換える
                                let pending = fs::read_dir(&folder)
                                    .unwrap()
                                    .map(|e| e.unwrap().path())
                                    .find(|p| p.to_string_lossy().ends_with(".pending~"))
                                    .expect("書いている一時ファイル");
                                let mut bytes = fs::read(&pending).unwrap();
                                let at = bytes.len() / 2;
                                bytes[at] ^= 0xff;
                                fs::write(&pending, bytes).unwrap();
                            }
                            Ok(())
                        })
                    })
                    .expect_err("壊れた一時ファイルは置換しない");
                assert!(matches!(error, Error::InvalidData(_)), "{error:?}");
                assert_bytes(&fs::read(s.file()).unwrap(), ORIGINAL, "保存先は前のまま");
                assert!(s.leftovers().is_empty(), "{:?}", s.names());
                assert!(!s.backups().exists(), "{:?}", s.names());
                error.to_string()
            })
            .collect();
        assert!(reasons.windows(2).all(|w| w[0] == w[1]), "{reasons:?}");
    }
}

mod bigdoc {
    //! 版 26（分けた正本）と、流して作る・読む正本の試験。巨大な文書は作らず、閾値（`Thresholds`）を小さくして同じ道を通す。
    use pigmentra_io::bigdoc::*;
    use pigmentra_io::{Limits, Package};
    #[allow(unused_imports)]
    use {
        pigmentra_core::{Document, Surface, TileCoord},
        pigmentra_io::{
            check, check_budget,
            core_bridge::{check_writable, version_of, write_document, CoreLoad, Fields, Sink},
            native::{ByteSource, Keep, Parse, Part, PartStream, StreamSource, SPLIT_VERSION},
            package::{Blob, Made, Thresholds, MAX_ONE_ENTRY},
            Error, NativeDocument, NativeField, NativeValue, Result,
        },
        sha2::{Digest, Sha256},
        std::{
            cell::RefCell,
            io::Write,
            rc::Rc,
            sync::{Arc, OnceLock},
        },
    };

    fn fixture(name: &str) -> NativeDocument {
        let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
        NativeDocument::read(&std::fs::read(path).unwrap()).unwrap()
    }
    /// `Bytes` の値（色・画素）を持つ項目の種類を全部含む見本（タイル・マスク・塗りつぶしの色・ランプ・パス・ユーザーチャンネルの既定）。
    const FIXTURES: [&str; 8] = [
        "native-rich-v21.utpaint",
        "m2-masks.utpaint",
        "m2-groups.utpaint",
        "effects-paths.utpaint",
        "effects-generators.utpaint",
        "effects-fills.utpaint",
        "user-channels-v22.utpaint",
        "adjust-v24.utpaint",
    ];
    /// 小さな閾値（数 KiB の文書を分ける）。
    fn tiny(part_bytes: u64, part_min: u64) -> Thresholds {
        Thresholds {
            split_above: 1000,
            part_bytes,
            part_min,
            ..Thresholds::REAL
        }
    }
    fn without_values(fields: &[NativeField]) -> Vec<NativeField> {
        fields
            .iter()
            .filter(|f| !matches!(f.value, NativeValue::Bytes(_)))
            .cloned()
            .collect()
    }
    fn stored(entries: &[(String, Blob)]) -> StoredDoc {
        StoredDoc {
            header: entries[0].1.clone(),
            parts: entries[1..].iter().map(|(_, b)| b.clone()).collect(),
        }
    }
    fn largest_tile(doc: &NativeDocument) -> u64 {
        doc.fields()
            .iter()
            .filter_map(|f| match &f.value {
                NativeValue::Bytes(b) => Some(b.len() as u64),
                _ => None,
            })
            .max()
            .unwrap_or(4)
    }

    #[test]
    fn splitting_a_native_document_reads_back_the_same_fields() {
        for name in FIXTURES {
            let doc = fixture(name);
            for (part, min) in [
                (largest_tile(&doc), 0),
                (largest_tile(&doc) * 3, 1 << 30),
                (1 << 20, 64),
            ] {
                let t = tiny(part, min);
                let entries = t.scoped(|| native_entries(&doc, "sets/x/"));
                assert!(entries.len() >= 2, "{name}: 分けていない");
                assert_eq!(entries[0].0, "sets/x/document.utpaint");
                for (k, (n, b)) in entries[1..].iter().enumerate() {
                    assert_eq!(n, &format!("sets/x/document.utpaint.{}", k + 1));
                    assert!(
                        !b.is_empty() && b.len() <= part.max(largest_tile(&doc)),
                        "{name}: 部分 {k} の長さ {}",
                        b.len()
                    );
                }
                let header = entries[0].1.bytes().unwrap();
                assert_eq!(&header[..8], b"DOTPAINT");
                assert_eq!(i32::from_le_bytes(header[8..12].try_into().unwrap()), 26);
                assert_eq!(
                    i32::from_le_bytes(header[12..16].try_into().unwrap()),
                    doc.version()
                );
                // 分けた正本より前の読み手は版の数で断る（0.4.x の上限は 25、Unity 版 0.2.0 は 21）。今の読み手は 26 を分けた正本の識別として先に見る
                // （機能の版は 26 を飛ばして 27〜30・32・33）
                const { assert!(SPLIT_VERSION > pigmentra_io::MIXING_VERSION) };
                // 中の版は意味の決まった版（1〜25・27〜30・32・33）だけ。分けた正本の識別（26）と、決めていない版（31）は、中身を読む前に断る
                for bad in [SPLIT_VERSION, 31] {
                    let mut bytes = header.to_vec();
                    bytes[12..16].copy_from_slice(&bad.to_le_bytes());
                    let mut changed = stored(&entries);
                    changed.header = bytes.into();
                    let Err(e) = changed.to_native() else {
                        panic!("{name}: 中のバージョン {bad} を読めた");
                    };
                    assert!(
                        e.to_string().contains(&format!("中のバージョン {bad}")),
                        "{name}: 中のバージョン {bad} の断り: {e}"
                    );
                }
                let back = stored(&entries).to_native().unwrap();
                assert_eq!(back.fields(), doc.fields(), "{name}");
                assert_eq!(back.to_bytes(), doc.to_bytes(), "{name}");
                // 骨組み（中身を読む・長さだけ）
                let s = stored(&entries);
                assert_eq!(
                    s.skeleton(true).unwrap().fields(),
                    &without_values(doc.fields())[..],
                    "{name}"
                );
                assert_eq!(
                    s.skeleton(false).unwrap().fields(),
                    &without_values(doc.fields())[..],
                    "{name}"
                );
            }
            // 閾値より小さければ分けない（今と同じ 1 つのエントリ・同じバイト列）
            let entries = native_entries(&doc, "");
            assert_eq!(entries.len(), 1);
            assert_eq!(&entries[0].1.bytes().unwrap()[..], &doc.to_bytes()[..]);
        }
    }

    #[test]
    fn a_core_document_streams_the_same_bytes_as_from_core() {
        for name in FIXTURES {
            let native = fixture(name);
            let Ok(core) = native.to_core() else { continue };
            let expected = NativeDocument::from_core(&core).unwrap();
            let doc = Arc::new(core);
            // 分けない: 1 つのエントリが from_core と同じバイト列、SHA-256 も同じ
            let made = CoreDoc::new(doc.clone()).unwrap();
            let entries = made.entries("sets/x/");
            assert_eq!(entries.len(), 1, "{name}");
            let bytes = entries[0].1.bytes().unwrap();
            assert_eq!(&bytes[..], &expected.to_bytes()[..], "{name}");
            assert_eq!(entries[0].1.sha256().unwrap(), pigmentra_io::hash(&bytes));
            assert_eq!(entries[0].1.len(), bytes.len() as u64);
            assert_eq!(
                made.skeleton().unwrap().fields(),
                &without_values(expected.fields())[..]
            );
            // 分ける: メモリの正本を分けたものとバイトまで同じ（同じ区切り）
            for (part, min) in [
                (largest_tile(&expected), 0),
                (largest_tile(&expected) * 5, 1 << 30),
            ] {
                let t = tiny(part, min);
                let (made, from_native) = t.scoped(|| {
                    (
                        CoreDoc::new(doc.clone()).unwrap(),
                        native_entries(&expected, "sets/x/"),
                    )
                });
                let entries = made.entries("sets/x/");
                assert_eq!(entries.len(), from_native.len(), "{name}");
                for ((n, b), (m, c)) in entries.iter().zip(&from_native) {
                    assert_eq!(n, m);
                    let written = b.bytes().unwrap();
                    assert_eq!(written, c.bytes().unwrap(), "{name} {n}");
                    assert_eq!(b.len(), written.len() as u64, "{name} {n}");
                    assert_eq!(
                        b.sha256().unwrap(),
                        pigmentra_io::hash(&written),
                        "{name} {n}"
                    );
                }
                assert_eq!(
                    stored(&entries).to_native().unwrap().fields(),
                    expected.fields()
                );
            }
        }
    }

    /// レイヤーの後の手動の ID の色の `tag`（`Bytes` の値）は最後のレイヤーの値として数える。区切りはレイヤーの始まりで、そのレイヤーの値の合計を閾値と比べて決めるので、
    /// 数え方が 2 つの作り方（core の文書から流す・メモリの正本を分ける）で違うと、閾値によって区切りが食い違う（`tag` だけを別のレイヤーの始まりと
    /// 見る・最後のレイヤーの合計が境目で変わる）。閾値を細かく動かして、どちらも同じバイト列になることを見る。
    #[test]
    fn the_tag_after_the_layers_counts_for_the_last_layer_in_both_ways_of_splitting() {
        let native = fixture("native-rich-v21.utpaint");
        let core = native.to_core().unwrap();
        assert!(!core.id_colors().colors().is_empty());
        let expected = NativeDocument::from_core(&core).unwrap();
        let doc = Arc::new(core);
        let mut splits = std::collections::BTreeSet::new();
        for part_min in (0..=600).chain([1 << 12, 1 << 14, 1 << 20]) {
            let t = tiny(1 << 20, part_min);
            let (made, from_native) = t.scoped(|| {
                (
                    CoreDoc::new(doc.clone()).unwrap(),
                    native_entries(&expected, "sets/x/"),
                )
            });
            let entries = made.entries("sets/x/");
            splits.insert(entries.len());
            assert_eq!(entries.len(), from_native.len(), "part_min {part_min}");
            for ((n, b), (_, c)) in entries.iter().zip(&from_native) {
                assert_eq!(
                    b.bytes().unwrap(),
                    c.bytes().unwrap(),
                    "part_min {part_min} {n}"
                );
            }
        }
        // 閾値によって部分の数が変わるところまで試した
        assert!(splits.len() > 1, "{splits:?}");
    }

    #[test]
    fn streaming_into_core_matches_reading_the_whole_document() {
        for name in FIXTURES {
            let native = fixture(name);
            let Ok(core) = native.to_core() else { continue };
            let expected = NativeDocument::from_core(&core).unwrap().to_bytes();
            // 置いてある正本（分けない・分けた）から流して
            for t in [Thresholds::REAL, tiny(largest_tile(&native), 0)] {
                let entries = t.scoped(|| native_entries(&native, ""));
                let s = stored(&entries);
                let skeleton = s.skeleton(true).unwrap();
                let streamed = s.to_core(&skeleton, None).unwrap();
                assert_eq!(
                    NativeDocument::from_core(&streamed).unwrap().to_bytes(),
                    expected,
                    "{name}"
                );
            }
            // core の文書から作る正本を、そのまま流して
            let made =
                tiny(largest_tile(&native), 0).scoped(|| CoreDoc::new(Arc::new(core)).unwrap());
            let again = made.to_core(None).unwrap();
            assert_eq!(
                NativeDocument::from_core(&again).unwrap().to_bytes(),
                expected,
                "{name}"
            );
        }
    }

    #[test]
    fn the_pixel_budget_stops_a_streamed_read() {
        let native = fixture("m2-masks.utpaint");
        let entries = tiny(largest_tile(&native), 0).scoped(|| native_entries(&native, ""));
        let s = stored(&entries);
        let skeleton = s.skeleton(true).unwrap();
        let Err(e) = s.to_core(&skeleton, Some(1)) else {
            panic!("予算で止まらない")
        };
        assert!(matches!(e, Error::Budget(_)), "{e:?}");
    }

    /// 部分の過不足・境目・余り・空の部分を断る。
    #[test]
    fn wrong_parts_are_refused() {
        let doc = fixture("native-rich-v21.utpaint");
        let t = tiny(largest_tile(&doc), 0);
        let (header, parts) = split_fields(doc.fields(), doc.version(), &t);
        assert!(parts.len() >= 3);
        let read = |header: &[u8], parts: &[Vec<u8>]| {
            let refs: Vec<&[u8]> = parts.iter().map(|p| &p[..]).collect();
            NativeDocument::read_split(header, &refs)
        };
        read(&header, &parts).unwrap();
        // 足りない・余計な部分（ヘッダーの数と合わない）
        assert!(read(&header, &parts[..parts.len() - 1]).is_err());
        let mut extra = parts.clone();
        extra.push(vec![0; 4]);
        assert!(read(&header, &extra).is_err());
        // 部分の数を偽ると、値が足りない・余る
        for count in [parts.len() as i32 - 1, parts.len() as i32 + 1] {
            let mut h = header.clone();
            h[16..20].copy_from_slice(&count.to_le_bytes());
            let n = (count as usize).min(parts.len());
            assert!(read(&h, &parts[..n]).is_err(), "数 {count}");
        }
        // 境目をずらす（値が 2 つの部分にまたがる）
        let mut moved = parts.clone();
        let b = moved[0].pop().unwrap();
        moved[1].insert(0, b);
        let e = read(&header, &moved).unwrap_err().to_string();
        assert!(e.contains("境目"), "{e}");
        // 最後の部分の余り
        let mut tail = parts.clone();
        tail.last_mut().unwrap().push(0);
        assert!(read(&header, &tail)
            .unwrap_err()
            .to_string()
            .contains("余り"));
        // 空の部分
        let mut empty = parts.clone();
        empty.insert(1, Vec::new());
        let mut h = header.clone();
        h[16..20].copy_from_slice(&(empty.len() as i32).to_le_bytes());
        assert!(read(&h, &empty).unwrap_err().to_string().contains("空"));
        // 分けていない正本に部分を添える・分けた正本に部分が無い
        assert!(NativeDocument::read_split(&doc.to_bytes(), &[&parts[0]]).is_err());
        assert!(NativeDocument::read(&header).is_err());
        // 中の版が分けた正本の版・割り振られていない版（31）・読み手より新しい版・古すぎる版
        for inner in [26i32, 31, pigmentra_io::MAX_NATIVE_VERSION + 1, 20, 0] {
            let mut h = header.clone();
            h[12..16].copy_from_slice(&inner.to_le_bytes());
            let e = read(&h, &parts).unwrap_err().to_string();
            assert!(
                e.contains(&format!("中のバージョン {inner} は未対応")),
                "{inner}: {e}"
            );
        }
        // 長さだけの骨組みの読みも、数と境目は確かめる
        let s = StoredDoc {
            header: Blob::from(header.clone()),
            parts: moved.iter().map(|p| Blob::from(p.clone())).collect(),
        };
        assert!(s.skeleton(false).is_err());
    }

    #[test]
    fn undefined_inner_versions_are_refused_too() {
        // 色調補正のフィルターだけの文書は、版 24 の並びが 25・27・28 と同じなので、中の版の数だけを書き換えても中身は読める（対照）。
        // 31 は番号だけで意味が決まっておらず、範囲の中でも断る（版 25 の並びとして読み進めない）
        let mut core = uniform_layers(16, 8, 1);
        let layer = core.layers()[0].id();
        let posterize =
            pigmentra_core::EffectSettings::from_catalog("posterize", &Default::default()).unwrap();
        core.add_filter(
            layer,
            pigmentra_core::FilterTarget::Content,
            pigmentra_core::FilterSpec::new(posterize).channels(&[pigmentra_core::Channel::Color]),
        )
        .unwrap();
        let doc = NativeDocument::from_core(&core).unwrap();
        assert_eq!(doc.version(), pigmentra_io::ADJUST_VERSION);
        let t = tiny(largest_tile(&doc), 0);
        let (header, parts) = split_fields(doc.fields(), doc.version(), &t);
        let read = |inner: i32| {
            let mut h = header.clone();
            h[12..16].copy_from_slice(&inner.to_le_bytes());
            let refs: Vec<&[u8]> = parts.iter().map(|p| &p[..]).collect();
            NativeDocument::read_split(&h, &refs)
        };
        for inner in [
            pigmentra_io::ADJUST_VERSION,
            pigmentra_io::MIXING_VERSION,
            pigmentra_io::PATHS_VERSION,
            pigmentra_io::EFFECTS_VERSION,
            pigmentra_io::POINT_GRADIENT_VERSION,
            pigmentra_io::TEXT_VERSION,
        ] {
            assert_eq!(read(inner).unwrap().version(), inner);
        }
        // 意味の決まっていない版（31）は断る
        let inner = 31;
        let e = read(inner).err().map(|e| e.to_string());
        assert!(
            e.is_some_and(|e| e.contains(&inner.to_string())),
            "バージョン {inner} を断らなかった"
        );
    }

    #[test]
    fn cut_groups_small_layers_keeps_big_layers_apart_and_never_splits_a_value() {
        let t = Thresholds {
            part_bytes: 100,
            part_min: 30,
            ..Thresholds::REAL
        };
        // レイヤーの前の値はレイヤー 0 と同じ部分。小さなレイヤー（10）は 30 になるまでまとめる。大きなレイヤー（40）はひとりで。100 を超える手前で区切る
        let values = [
            (0, 4),
            (0, 10),
            (1, 10),
            (2, 10),
            (3, 10),
            (4, 40),
            (5, 10),
            (6, 60),
            (6, 60),
            (7, 5),
        ];
        let ranges = cut(&values, &t);
        assert_eq!(
            ranges,
            vec![
                (0, 34),
                (34, 44),
                (44, 84),
                (84, 94),
                (94, 154),
                (154, 214),
                (214, 219)
            ]
        );
        for w in ranges.windows(2) {
            assert_eq!(w[0].1, w[1].0);
        }
        assert!(ranges.iter().all(|(s, e)| e > s));
        // 区切りは値の境目だけ
        let mut edges = vec![0u64];
        for (_, n) in values {
            edges.push(edges.last().unwrap() + n as u64);
        }
        assert!(ranges
            .iter()
            .all(|(s, e)| edges.contains(s) && edges.contains(e)));
        assert!(cut(&[], &t).is_empty());
    }

    #[test]
    fn a_document_with_nothing_but_plain_values_has_one_part_or_none() {
        // 値の無い文書（レイヤー 0・ユーザーチャンネル無し）は分ける理由が無い（閾値を超えないので分けない）
        let doc = Arc::new(pigmentra_core::Document::new(16, 16).unwrap());
        let made = tiny(1 << 20, 0).scoped(|| CoreDoc::new(doc).unwrap());
        assert!(made.plan().split.is_none());
    }

    /// 一様なタイル（core では 4 バイト、正本では全画素）だけのレイヤーを `layers` 枚持つ文書。
    fn uniform_layers(size: u32, tile: u32, layers: usize) -> pigmentra_core::Document {
        let mut doc = pigmentra_core::Document::with_tile_size(size, size, tile).unwrap();
        let bytes = [10u8, 20, 30, 255].repeat((tile * tile) as usize);
        for i in 0..layers {
            let id = doc.add_layer(&format!("L{i}")).unwrap();
            for ty in 0..size / tile {
                for tx in 0..size / tile {
                    doc.import_tile(
                        id,
                        pigmentra_core::Channel::Color,
                        pigmentra_core::TileCoord::new(tx, ty),
                        &bytes,
                    )
                    .unwrap();
                }
            }
        }
        doc.clear_history().unwrap();
        doc
    }

    /// メモリの正本は 512 MiB まで: 超える正本は、中身を読まずに予算で断る（大きな正本は流して読む）。
    #[test]
    fn a_document_too_big_for_memory_is_refused_before_reading() {
        // 置いてある正本: 長さだけで断る（ファイルは無い。読みに行けば NotFound になる）
        let missing = std::env::temp_dir().join("pigmentra-bigdoc-missing-part.bin");
        let fake = |len: u64| {
            Blob::file(
                missing.clone(),
                "sets/x/document.utpaint.1",
                len,
                "0".repeat(64),
            )
        };
        let s = StoredDoc {
            header: fake(100),
            parts: vec![fake(MAX_ONE_ENTRY / 2), fake(MAX_ONE_ENTRY / 2)],
        };
        let Err(e) = s.to_native() else {
            panic!("断らない")
        };
        assert!(
            matches!(&e, Error::Budget(why) if why == TOO_BIG_FOR_MEMORY),
            "{e:?}"
        );
        // core の文書から作る正本: 一様なタイルのレイヤーで正本だけが 512 MiB を超える（core の画素は小さい）
        let doc = uniform_layers(1024, 512, 130);
        assert!(doc.allocated_bytes() < 1 << 20);
        let made = CoreDoc::new(Arc::new(doc)).unwrap();
        assert!(made.plan().total() > MAX_ONE_ENTRY);
        let Err(e) = made.to_native() else {
            panic!("断らない")
        };
        assert!(matches!(e, Error::Budget(_)), "{e:?}");
    }

    /// 読み手の上限（予算から）を、保存の見積もり（`Limits::check`）が同じ数え方で言い当てる: 一様なタイルの多い文書は core の画素が
    /// 予算の 4 分の 1 より十分小さくても、正本がセットごとの上限を超えうる。
    #[test]
    fn the_save_side_check_predicts_what_the_reader_refuses() {
        let doc = uniform_layers(128, 64, 10);
        let allocated = doc.allocated_bytes();
        let small = Thresholds {
            classic_total_bytes: 1 << 10,
            split_above: 64 << 10,
            part_bytes: 64 << 10,
            part_min: 0,
            ..Thresholds::REAL
        };
        let id = pigmentra_io::guid(&pigmentra_io::core_bridge::native_id(doc.id()));
        let writer = pigmentra_io::WriterInfo {
            app: "テスト".into(),
            version: "0".into(),
            unity: "standalone".into(),
        };
        let spec = pigmentra_io::SetSpec {
            id: id.clone(),
            name: "一様".into(),
            materials: vec![pigmentra_io::MaterialRef::PendingSlot(0)],
            document: Some(DocumentSource::from_core(Arc::new(doc)).unwrap()),
            composites: Vec::new(),
        };
        let (project, bytes) = small.scoped(|| {
            let p = pigmentra_io::Project::create(writer, &[spec], &id).unwrap();
            let b = p.to_bytes().unwrap();
            (p, b)
        });
        let document: u64 = project
            .original_archive()
            .entries()
            .iter()
            .filter(|(n, _)| n.contains("document.utpaint"))
            .map(|(_, b)| b.len())
            .sum();
        assert!(
            document > 4 * allocated * 1000,
            "正本 {document}・core {allocated}"
        );
        let tight = Limits {
            document_bytes: document - 1,
            other_bytes: pigmentra_io::package::OTHER_BYTES,
        };
        let entries = || {
            project
                .original_archive()
                .entries()
                .iter()
                .map(|(n, b)| (n.as_str(), b.len()))
                .collect::<Vec<_>>()
        };
        let predicted = tight.check(entries()).unwrap_err();
        let refused = Package::read_bytes(&bytes, &tight).unwrap_err();
        assert_eq!(predicted.to_string(), refused.to_string());
        assert!(
            refused
                .to_string()
                .contains(pigmentra_io::OVER_LAYER_PIXELS_DOCUMENT),
            "{refused}"
        );
        assert!(
            !refused.to_string().contains("MiB") && !refused.to_string().contains(&id),
            "{refused}"
        );
        // 足りる上限なら、見積もりも読み手も通る
        let enough = Limits {
            document_bytes: document,
            other_bytes: pigmentra_io::package::OTHER_BYTES,
        };
        enough.check(entries()).unwrap();
        Package::read_bytes(&bytes, &enough).unwrap();
    }

    /// 保存した後のプロジェクト（書いたファイルを指す）は、外側・移行後のエントリ・セットの正本が同じエントリを持つ: 次の作り直し
    /// （書き置き・保存の `with_sets`）で、変わっていない分けない正本の骨組みを読み直さない。
    #[test]
    fn after_a_save_an_unchanged_document_is_reused_without_reading_it_again() {
        let dir =
            std::env::temp_dir().join(format!("pigmentra-bigdoc-reuse-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let native = fixture("m2-masks.utpaint");
        let id = native.id().to_owned();
        let writer = pigmentra_io::WriterInfo {
            app: "テスト".into(),
            version: "0".into(),
            unity: "standalone".into(),
        };
        let spec = |document: Option<DocumentSource>| pigmentra_io::SetSpec {
            id: id.clone(),
            name: "見本".into(),
            materials: vec![pigmentra_io::MaterialRef::PendingSlot(0)],
            document,
            composites: Vec::new(),
        };
        // 開いたファイルのエントリはメモリに残さない（分けない正本も .pgt の中の位置で持つ）
        let keep_out = Thresholds {
            keep_in_memory: 0,
            ..Thresholds::REAL
        };
        keep_out.scoped(|| {
            let project = pigmentra_io::Project::create(
                writer.clone(),
                &[spec(Some(native.clone().into()))],
                &id,
            )
            .unwrap();
            let path = dir.join("再利用.pgt");
            let mut target = pigmentra_io::SaveTarget::create(&path).unwrap();
            let saved = target
                .save_with(&project, pigmentra_io::BackupKeep::All)
                .unwrap()
                .project
                .unwrap();
            let document = &saved.sets()[0].document;
            assert!(!document.is_split());
            let entry = &saved.original_archive().entries()[&format!("sets/{id}/document.utpaint")];
            assert!(entry.in_memory().is_none());
            assert!(document.placed_as(&[entry]), "外側と正本が同じエントリ");
            let rebuilt = saved.with_sets(writer.clone(), &[spec(None)], &id).unwrap();
            assert!(
                rebuilt.sets()[0].document.same_as(document),
                "骨組みを読み直さずに同じ正本を使う"
            );
            // もう 1 度保存しても同じ（保存した後のプロジェクトどうしでも）
            let again = target
                .save_with(&rebuilt, pigmentra_io::BackupKeep::Count(0))
                .unwrap()
                .project
                .unwrap();
            let next = again.with_sets(writer, &[spec(None)], &id).unwrap();
            assert!(next.sets()[0].document.same_as(&again.sets()[0].document));
            assert_eq!(
                next.sets()[0].document.to_bytes().unwrap(),
                native.to_bytes()
            );
        });
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// テキストレイヤーのある文書（版 30）も分けて書け、中の版 30 のまま同じ項目に読み戻せる。
    #[test]
    fn a_text_document_splits_with_inner_version_30() {
        use pigmentra_core::text::{TextFont, TextSettings};
        let mut core = pigmentra_core::Document::with_tile_size(64, 64, 16).unwrap();
        let id = core.add_layer("文字").unwrap();
        for x in 0..40 {
            core.set_pixel(id, x, 20, pigmentra_core::Rgba8::new(10, 20, 30, 255))
                .unwrap();
        }
        core.clear_history().unwrap();
        let text = TextSettings::new(
            "分ける",
            TextFont::Bundled("biz-udpgothic".into()),
            2.0,
            40.0,
        );
        core.set_text_for_load(id, text.clone()).unwrap();
        let doc = NativeDocument::from_core(&core).unwrap();
        assert_eq!(doc.version(), pigmentra_io::TEXT_VERSION);
        let t = tiny(largest_tile(&doc), 0);
        let entries = t.scoped(|| native_entries(&doc, "sets/x/"));
        assert!(entries.len() >= 2, "分けていない");
        let header = entries[0].1.bytes().unwrap();
        assert_eq!(
            i32::from_le_bytes(header[12..16].try_into().unwrap()),
            pigmentra_io::TEXT_VERSION
        );
        let back = stored(&entries).to_native().unwrap();
        assert_eq!(back.to_bytes(), doc.to_bytes());
        assert_eq!(
            back.to_core().unwrap().layer(id).unwrap().text(),
            Some(&text)
        );
    }
}

mod brushes_sut_c2f {
    use pigmentra_io::brushes::sut::c2f::*;
    #[allow(unused_imports)]
    use {
        flate2::read::ZlibDecoder,
        pigmentra_core::BrushTip,
        std::cell::Cell,
        std::collections::{HashMap, HashSet},
        std::io::Read,
    };

    fn chunk(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut out = (body.len() as u32).to_le_bytes().to_vec();
        out.extend_from_slice(kind);
        out.extend_from_slice(body);
        let mut crc = crc32fast::Hasher::new();
        crc.update(kind);
        crc.update(body);
        out.extend_from_slice(&crc.finalize().to_le_bytes());
        out
    }

    fn container(chunks: &[Vec<u8>]) -> Vec<u8> {
        let mut out = SIGNATURE.to_vec();
        for c in chunks {
            out.extend_from_slice(c);
        }
        out
    }

    #[test]
    fn the_container_is_checked_chunk_by_chunk() {
        let ok = container(&[
            chunk(b"HEAD", b""),
            chunk(b"dATA", b"\x01\x00abc"),
            chunk(b"dATA", b"\x00\x00def"),
            chunk(b"TAIL", b""),
        ]);
        let bodies = chunks(&ok).unwrap();
        assert_eq!(bodies, [&b"\x01\x00abc"[..], &b"\x00\x00def"[..]]);
        // 印
        assert_eq!(chunks(b"\x89PNG\r\n\x1a\n").err(), Some(Refusal::NotC2f));
        assert_eq!(chunks(&[]).err(), Some(Refusal::NotC2f));
        // 切れている（長さが残りを超える・CRC が足りない・TAIL が無い）
        let cut = &ok[..ok.len() - 3];
        assert_eq!(chunks(cut).err(), Some(Refusal::Truncated));
        let no_tail = container(&[chunk(b"HEAD", b""), chunk(b"dATA", b"\x00\x00x")]);
        assert_eq!(chunks(&no_tail).err(), Some(Refusal::Truncated));
        let mut huge = container(&[chunk(b"HEAD", b"")]);
        huge.extend_from_slice(&u32::MAX.to_le_bytes());
        huge.extend_from_slice(b"dATA");
        assert_eq!(chunks(&huge).err(), Some(Refusal::Truncated));
        // CRC
        let mut bad = ok.clone();
        let at = SIGNATURE.len() + 12 + 8 + 1;
        bad[at] ^= 1;
        assert_eq!(chunks(&bad).err(), Some(Refusal::BadCrc));
        // 知らない塊・HEAD の位置
        let unknown = container(&[
            chunk(b"HEAD", b""),
            chunk(b"zzzz", b"?"),
            chunk(b"dATA", b"\x00\x00x"),
            chunk(b"TAIL", b""),
        ]);
        assert_eq!(chunks(&unknown).err(), Some(Refusal::UnknownChunk));
        let headless = container(&[chunk(b"dATA", b"\x00\x00x"), chunk(b"TAIL", b"")]);
        assert_eq!(chunks(&headless).err(), Some(Refusal::UnknownChunk));
        let tail_first = container(&[chunk(b"TAIL", b""), chunk(b"HEAD", b"")]);
        assert_eq!(chunks(&tail_first).err(), Some(Refusal::UnknownChunk));
        // 塊が多すぎる
        let mut many = vec![chunk(b"HEAD", b"")];
        many.extend((0..MAX_CHUNKS).map(|_| chunk(b"dATA", b"\x00\x00x")));
        assert_eq!(
            chunks(&container(&many)).err(),
            Some(Refusal::TooManyChunks)
        );
        // TAIL の後ろのバイトは読まない
        let mut trailing = ok.clone();
        trailing.extend_from_slice(b"garbage after the tail");
        assert!(chunks(&trailing).is_ok());
    }

    #[test]
    fn pages_are_counted_from_the_chunks_and_the_unreadable_ones_keep_their_places() {
        let page = vec![7u8; PAGE];
        let mut plain = vec![0u8, 0];
        plain.extend(&page);
        plain.extend(&page);
        let mut hidden = vec![1u8, 0];
        hidden.extend(vec![9u8; 3 * PAGE + 8]);
        let all = pages(&[&hidden, &plain]).unwrap();
        assert_eq!(all.len(), 5);
        assert!(all[..3].iter().all(Option::is_none));
        assert!(all[3..].iter().all(|p| p.is_some_and(|p| p == &page[..])));
        // 読めない側が 1 ページに満たない・読める側が 1024 の倍数でない・空
        assert!(pages(&[&[1, 0, 1, 2, 3]]).is_err());
        assert!(pages(&[&plain[..plain.len() - 1]]).is_err());
        assert!(pages(&[&[0, 0]]).is_err());
        assert!(pages(&[&[0]]).is_err());
    }

    #[test]
    fn varints_and_records_decode_with_signs_and_every_serial_type() {
        assert_eq!(varint(&[0x7f], 0), Some((127, 1)));
        assert_eq!(varint(&[0x81, 0x00], 0), Some((128, 2)));
        assert_eq!(varint(&[0xff; 9], 0), Some((u64::MAX, 9)));
        assert_eq!(varint(&[0x81], 0), None, "途中で切れている");
        // 型 0（NULL）・1（i8 = -2）・2（i16 = 200）・8・9（定数 0・1）・7（浮動小数点）・13+2n（文字）・12+2n（BLOB）
        let mut record = vec![9u8, 0, 1, 2, 8, 9, 7, 19, 16];
        record.extend([0xfe]);
        record.extend(200i16.to_be_bytes());
        record.extend(1.5f64.to_be_bytes());
        record.extend(b"abc");
        record.extend([1, 2]);
        let values = decode_record(&record, false).unwrap();
        assert!(matches!(values[0], Value::Null));
        assert_eq!(values[1].int(), -2);
        assert_eq!(values[2].int(), 200);
        assert_eq!((values[3].int(), values[4].int()), (0, 1));
        assert!(matches!(values[5], Value::Other));
        assert!(matches!(&values[6], Value::Text(t) if t == "abc"));
        assert!(matches!(&values[7], Value::Blob(b) if b == &[1, 2]));
        // 予約された型・本体が足りない・ヘッダーが本体より長い
        assert_eq!(decode_record(&[2, 10], false).err(), Some(Refusal::Corrupt));
        assert_eq!(decode_record(&[2, 1], false).err(), Some(Refusal::Corrupt));
        assert_eq!(decode_record(&[9, 1], false).err(), Some(Refusal::Corrupt));
        // UTF-16LE
        let text = decode_record(&[2, 21, b'h', 0, b'i', 0], true).unwrap();
        assert!(matches!(&text[0], Value::Text(t) if t == "hi"));
    }

    #[test]
    fn column_names_come_from_the_create_statement_without_constraints() {
        let sql = "CREATE TABLE Layer(_PW_ID INTEGER PRIMARY KEY AUTOINCREMENT, \"MainId\" INTEGER DEFAULT NULL, [LayerName] TEXT DEFAULT (1+2), PRIMARY KEY(_PW_ID, MainId), UNIQUE(MainId))";
        assert_eq!(columns_of(sql), ["_pw_id", "mainid", "layername"]);
        assert!(columns_of("CREATE TABLE x").is_empty());
        assert!(columns_of(")(").is_empty());
    }
}

mod brushes_sut_c2f_limits {
    use crate::c2f_fixture::{self as fixture, Layer, RawBlock};
    use pigmentra_io::brushes::sut::c2f::*;
    #[allow(unused_imports)]
    use {
        flate2::read::ZlibDecoder,
        pigmentra_core::BrushTip,
        std::cell::Cell,
        std::collections::{HashMap, HashSet},
        std::io::Read,
    };

    const MIB: usize = 1024 * 1024;

    fn refusal(layer: &Layer) -> Option<Refusal> {
        read(&layer.c2f(), &Work::new()).err()
    }

    /// 対照: 壊す前（同じ組み立て）は読める。
    fn reads(layer: &Layer) {
        let plane = read(&layer.c2f(), &Work::new()).unwrap_or_else(|r| panic!("読めない: {r:?}"));
        assert_eq!((plane.width, plane.height), (layer.width, layer.height));
        assert_eq!(plane.values, layer.values);
    }

    #[test]
    fn a_tree_one_level_deeper_than_the_limit_is_refused() {
        // 葉が深さ 8（内部ページが 8 段）までは読める。9 段になると断る
        let mut layer = Layer::new(40, 30);
        layer.extra_depth = MAX_DEPTH - 1;
        reads(&layer);
        layer.extra_depth = MAX_DEPTH;
        assert_eq!(refusal(&layer), Some(Refusal::Corrupt));
        layer.extra_depth = 40;
        assert_eq!(refusal(&layer), Some(Refusal::Corrupt));
    }

    #[test]
    fn a_row_that_claims_more_than_the_row_limit_is_refused_without_building_it() {
        // 上限は 64 MiB（行の先頭の分を足して超えるものを断る）
        let mut layer = Layer::new(40, 30);
        layer.claims = vec![60 * MIB];
        reads(&layer);
        // 小さなファイルが上限を超える大きさを名乗る。組み立てる前に断る
        layer.claims = vec![64 * MIB];
        let file = layer.c2f();
        assert!(file.len() < MIB, "ファイルは小さいまま");
        assert_eq!(refusal(&layer), Some(Refusal::Corrupt));
        layer.claims = vec![usize::MAX / 4];
        assert_eq!(refusal(&layer), Some(Refusal::Corrupt));
    }

    #[test]
    fn rows_that_add_up_beyond_the_work_limit_are_refused() {
        // 1 行は上限の内（56 MiB）でも、合計が 256 MiB を超える
        let mut layer = Layer::new(40, 30);
        layer.claims = vec![56 * MIB, 56 * MIB];
        reads(&layer);
        layer.claims = vec![56 * MIB; 5];
        assert_eq!(refusal(&layer), Some(Refusal::OverBudget));
    }

    #[test]
    fn the_work_is_shared_by_every_material_of_one_import() {
        // 1 つなら読める C2F（合計 112 MiB）でも、同じ取り込みの 3 つ目は残りが足りない
        let mut layer = Layer::new(40, 30);
        layer.claims = vec![56 * MIB, 56 * MIB];
        let file = layer.c2f();
        let work = Work::new();
        assert!(read(&file, &work).is_ok());
        assert!(read(&file, &work).is_ok());
        assert_eq!(read(&file, &work).err(), Some(Refusal::OverBudget));
        assert!(
            read(&file, &Work::new()).is_ok(),
            "新しい取り込みは新しい予算"
        );
    }

    #[test]
    fn pixels_are_charged_for_the_whole_import_before_the_face_is_allocated() {
        // 2048×2048 を名乗って画素が 1 つも無い素材を 256 個並べても、確保・展開するのは予算の分だけ。画素が無くても引く
        let mut layer = Layer::new(2048, 2048);
        layer.all_empty = true;
        let file = layer.c2f();
        assert!(file.len() < MIB);
        let work = Work::new();
        let (mut empty, mut over) = (0, 0);
        for _ in 0..256 {
            match read(&file, &work).err() {
                Some(Refusal::Empty) => empty += 1,
                Some(Refusal::OverBudget) => over += 1,
                other => panic!("{other:?}"),
            }
        }
        // 元の面が空だと描画用の面も見るので、1 つの素材で 2 面ぶん引く
        assert_eq!(empty, 32, "256 Mi 画素 ÷ (2 面 × 2048²)");
        assert_eq!(empty + over, 256);
        // 画素のある面でも同じ。上限を小さくして、ちょうど入る数だけ読める
        let layer = Layer::new(300, 270);
        let file = layer.c2f();
        let work = Work::with_limits(MAX_MATERIALIZED, 2 * 300 * 270);
        assert!(read(&file, &work).is_ok());
        assert!(read(&file, &work).is_ok());
        assert_eq!(read(&file, &work).err(), Some(Refusal::OverBudget));
        assert_eq!(work.pixels.get(), 0);
    }

    #[test]
    fn a_table_defined_twice_with_different_roots_is_ambiguous() {
        let mut layer = Layer::new(40, 30);
        layer.second_layer_table = true;
        assert_eq!(refusal(&layer), Some(Refusal::Ambiguous));
        // 同じ行が別のページに写って残っているだけ（根が同じ）なら、同じ表
        let mut copy = Layer::new(40, 30);
        copy.repeated_layer_table = true;
        reads(&copy);
    }

    #[test]
    fn utf8_and_utf16_table_definitions_cannot_be_mixed() {
        for utf16 in [false, true] {
            let mut layer = Layer::new(40, 30);
            layer.utf16 = utf16;
            reads(&layer);
            layer.mixed_text = true;
            assert_eq!(refusal(&layer), Some(Refusal::Corrupt), "utf16={utf16}");
        }
    }

    /// 元の面の `BlockData` を、タイルの塊の並び（300×20 は横 2 枚）に差し替える。
    fn with_blocks(blocks: &[Vec<u8>]) -> Layer {
        let mut layer = Layer::new(300, 20);
        layer.blocks = Some(fixture::assemble_blocks(blocks));
        layer
    }

    fn tile_pair() -> (Vec<u8>, Vec<u8>) {
        let layer = Layer::new(300, 20);
        let tiles = fixture::tiles_of(300, 20, &layer.values);
        (tiles[0].clone().unwrap(), tiles[1].clone().unwrap())
    }

    #[test]
    fn tile_blocks_that_do_not_add_up_are_refused() {
        let (t0, t1) = tile_pair();
        let good = |i: u32| RawBlock::new(i, Some(if i == 0 { &t0 } else { &t1 }));
        let bad = |layer: Layer| assert_eq!(refusal(&layer), Some(Refusal::BadTile));
        // 対照: 正しい並びは読める（同じ画素）
        let mut control = with_blocks(&[good(0).build(), good(1).build()]);
        let plane = read(&control.c2f(), &Work::new()).unwrap();
        assert_eq!(plane.values, control.values);
        control.blocks = None;
        reads(&control);

        // 番号が重なる・数が足りない・多い・番号が範囲の外
        bad(with_blocks(&[good(0).build(), good(0).build()]));
        bad(with_blocks(&[good(1).build(), good(1).build()]));
        bad(with_blocks(&[good(0).build()]));
        bad(with_blocks(&[
            good(0).build(),
            good(1).build(),
            good(1).build(),
        ]));
        bad(with_blocks(&[good(0).build(), good(5).build()]));
        bad(with_blocks(&[good(0).build(), good(u32::MAX).build()]));
        bad(with_blocks(&[]));
        // タイルの大きさの欄が 65536・256・256 でない・画素の有無の欄が 0 でも 1 でもない
        for edit in [
            |b: &mut RawBlock| b.bytes = 65535,
            |b: &mut RawBlock| b.bytes = 0,
            |b: &mut RawBlock| b.tile_w = 128,
            |b: &mut RawBlock| b.tile_h = 255,
            |b: &mut RawBlock| b.has = 2,
            |b: &mut RawBlock| {
                b.has = 2;
                b.stream = None;
            },
        ] {
            let mut b = good(1);
            edit(&mut b);
            bad(with_blocks(&[good(0).build(), b.build()]));
        }
        // 長さの欄が zlib の長さ + 4 でない
        for delta in [-4i64, -1, 1, 4] {
            let mut b = good(1);
            b.stored_delta = delta;
            bad(with_blocks(&[good(0).build(), b.build()]));
        }
        // zlib が展開すると 65536 バイトに足りない・余る・壊れている
        for len in [0usize, 65535, 65537, 70000] {
            let mut b = good(1);
            b.stream = Some(fixture::zlib(&vec![7u8; len]));
            bad(with_blocks(&[good(0).build(), b.build()]));
        }
        let mut b = good(1);
        let stream = b.stream.as_mut().unwrap();
        let mid = stream.len() / 2;
        stream[mid] ^= 0xff;
        bad(with_blocks(&[good(0).build(), b.build()]));
        // 塊の終わりの印が違う・後ろに余りがある
        let mut b = good(1);
        b.end = b"x".to_vec();
        bad(with_blocks(&[good(0).build(), b.build()]));
        let mut b = good(1);
        b.end.extend([0, 0, 0, 0]);
        bad(with_blocks(&[good(0).build(), b.build()]));
        // 塊の全長の欄がデータより長い・短い
        for total in [u32::MAX, 10 * 1024 * 1024, 8, 0] {
            let mut data = good(1).build();
            data[..4].copy_from_slice(&total.to_be_bytes());
            bad(with_blocks(&[good(0).build(), data]));
        }
    }

    #[test]
    fn faces_that_are_not_what_the_reader_knows_are_refused_with_their_reasons() {
        let mut layer = Layer::new(30, 30);
        layer.tile_param = 128;
        assert_eq!(refusal(&layer), Some(Refusal::Unsupported));
        let mut layer = Layer::new(30, 30);
        layer.planes = 5;
        assert_eq!(refusal(&layer), Some(Refusal::Unsupported));
        let mut layer = Layer::new(30, 30);
        layer.width = 2049;
        layer.height = 1;
        layer.values = vec![1; 2049];
        assert_eq!(refusal(&layer), Some(Refusal::TooLarge));
        let mut layer = Layer::new(30, 30);
        layer.all_empty = true;
        assert_eq!(refusal(&layer), Some(Refusal::Empty));
        for count in [0, 2] {
            let mut layer = Layer::new(30, 30);
            layer.layers = count;
            assert_eq!(refusal(&layer), Some(Refusal::Layers), "{count}");
        }
    }
}

mod brushes_sut_c2f_real {
    use pigmentra_io::brushes::sut::c2f::*;
    #[allow(unused_imports)]
    use {
        flate2::read::ZlibDecoder,
        pigmentra_core::BrushTip,
        std::cell::Cell,
        std::collections::{HashMap, HashSet},
        std::io::Read,
    };

    /// 見本（RGBA）から、不透明度と、不透明な所の色の平均（黒なら 0）。
    fn thumbnail(png_bytes: &[u8]) -> (u32, u32, Vec<u8>, f64) {
        let mut reader = png::Decoder::new(std::io::Cursor::new(png_bytes))
            .read_info()
            .expect("見本の PNG");
        let mut buf = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut buf).expect("見本の PNG");
        assert_eq!(info.color_type, png::ColorType::Rgba);
        assert_eq!(info.bit_depth, png::BitDepth::Eight);
        let pixels = &buf[..info.buffer_size()];
        let alpha: Vec<u8> = pixels.chunks(4).map(|px| px[3]).collect();
        let (mut sum, mut weight) = (0.0, 0.0);
        for px in pixels.chunks(4) {
            sum += px[0] as f64 * px[3] as f64;
            weight += px[3] as f64;
        }
        (info.width, info.height, alpha, sum / weight.max(1.0))
    }

    /// 面を `w`×`h` に面積平均で縮める。
    fn shrink(plane: &Plane, w: u32, h: u32, flip: (bool, bool), invert: bool) -> Vec<f64> {
        let mut out = Vec::with_capacity((w * h) as usize);
        for y in 0..h {
            let y = if flip.1 { h - 1 - y } else { y };
            let (y0, y1) = (
                y as u64 * plane.height as u64 / h as u64,
                ((y as u64 + 1) * plane.height as u64).div_ceil(h as u64),
            );
            for x in 0..w {
                let x = if flip.0 { w - 1 - x } else { x };
                let (x0, x1) = (
                    x as u64 * plane.width as u64 / w as u64,
                    ((x as u64 + 1) * plane.width as u64).div_ceil(w as u64),
                );
                let (mut sum, mut n) = (0.0, 0.0);
                for sy in y0..y1.min(plane.height as u64) {
                    for sx in x0..x1.min(plane.width as u64) {
                        let v = plane.values[(sy * plane.width as u64 + sx) as usize] as f64;
                        sum += if invert { 255.0 - v } else { v };
                        n += 1.0;
                    }
                }
                out.push(sum / n);
            }
        }
        out
    }

    fn correlation(a: &[f64], b: &[f64]) -> f64 {
        let n = a.len() as f64;
        let (ma, mb) = (a.iter().sum::<f64>() / n, b.iter().sum::<f64>() / n);
        let (mut cov, mut va, mut vb) = (0.0, 0.0, 0.0);
        for (x, y) in a.iter().zip(b) {
            cov += (x - ma) * (y - mb);
            va += (x - ma) * (x - ma);
            vb += (y - mb) * (y - mb);
        }
        cov / (va.sqrt() * vb.sqrt()).max(1e-12)
    }

    #[test]
    #[ignore = "本物の .sut が要る（PIGMENTRA_REAL_SUT）"]
    fn the_pixels_are_the_black_ink_opacity_the_material_thumbnail_shows() {
        let path =
            std::env::var("PIGMENTRA_REAL_SUT").expect("PIGMENTRA_REAL_SUT に .sut のパスを入れる");
        let bytes = std::fs::read(path).expect("読める");
        let mut conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.deserialize_read_exact("main", std::io::Cursor::new(&bytes[..]), bytes.len(), true)
            .expect("SQLite");
        let mut stmt = conn
            .prepare("SELECT FileData FROM MaterialFile ORDER BY _PW_ID")
            .unwrap();
        let blobs: Vec<Vec<u8>> = stmt
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(|r| r.unwrap())
            .collect();
        let mut checked = 0;
        for blob in &blobs {
            for entry in pigmentra_io::brushes::sut::tar::entries(blob)
                .iter()
                .filter(|e| e.name.ends_with(".layer"))
            {
                let work = Work::new();
                let plane = read(entry.data, &work).expect("素材の画像が読める");
                let db = Db::open(pages(&chunks(entry.data).unwrap()).unwrap(), &work).unwrap();
                let Some(table) = db.tables.get("materialthumbnail").map(|l| &l[0]) else {
                    println!(
                        "見本の無い素材（{}×{}）は確かめられない",
                        plane.width, plane.height
                    );
                    continue;
                };
                let rows = db.select(table, |_| true).unwrap();
                let Some(Value::Blob(png_bytes)) = table
                    .index("thumbnailimage")
                    .and_then(|i| rows.first()?.get(i))
                else {
                    panic!("見本の画像の列が無い");
                };
                let (w, h, alpha, ink) = thumbnail(png_bytes);
                let alpha: Vec<f64> = alpha.into_iter().map(f64::from).collect();
                let against =
                    |flip, invert| correlation(&shrink(&plane, w, h, flip, invert), &alpha);
                let direct = against((false, false), false);
                let upside_down = against((false, true), false);
                let mirrored = against((true, false), false);
                let inverted = against((false, false), true);
                let mean_plane =
                    plane.values.iter().map(|&v| v as f64).sum::<f64>() / plane.values.len() as f64;
                let mean_alpha = alpha.iter().sum::<f64>() / alpha.len() as f64;
                println!(
                    "素材 {}×{}: 見本との相関 {direct:.4}（上下を逆にすると {upside_down:.4}、左右を逆にすると {mirrored:.4}、255 − v だと {inverted:.4}）、平均 {mean_plane:.2} と {mean_alpha:.2}、見本のインクの色 {ink:.1}",
                    plane.width, plane.height
                );
                assert!(
                    direct > 0.5,
                    "画素が見本の不透明度と並びで合わない: {direct}"
                );
                assert!(
                    direct > upside_down && direct > mirrored,
                    "向きを取り違えたほうが合う: {direct} と {upside_down}・{mirrored}"
                );
                assert!(inverted < 0.0, "255 − v の向きは逆の相関になる: {inverted}");
                assert!(
                    (mean_plane - mean_alpha).abs() < 2.0,
                    "平均が合わない: {mean_plane} と {mean_alpha}"
                );
                assert!(ink < 8.0, "見本のインクが黒でない: {ink}");
                checked += 1;
            }
        }
        assert!(checked > 0, "見本のある素材が 1 つも無い");
    }
}

mod package {
    //! 外側（`Package`）の試験: 今の形のバイト一致、`PGT-4`・zip64 の往復、上限と予算、ファイルの位置から流して読むこと。
    use pigmentra_io::package::*;
    use pigmentra_io::Archive;
    #[allow(unused_imports)]
    use {
        pigmentra_io::{archive, check, check_budget, hash, is_hash, Error, Result},
        sha2::{Digest, Sha256},
        std::{
            collections::BTreeMap,
            fmt,
            fs::File,
            io::{self, BufReader, Cursor, Read, Seek, SeekFrom, Write},
            path::{Path, PathBuf},
            sync::{Arc, Mutex, RwLock, Weak},
        },
    };

    fn noise(len: usize, seed: u64) -> Vec<u8> {
        let mut x = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
        (0..len)
            .map(|_| {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                x as u8
            })
            .collect()
    }
    fn fake_png(len: usize) -> Vec<u8> {
        let mut b = vec![0u8; len];
        b[..8].copy_from_slice(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]);
        b
    }
    const SET: &str = "sets/0f8fad5b-d9cb-469f-a165-70867728950e";
    fn sample() -> BTreeMap<String, Vec<u8>> {
        BTreeMap::from([
            (format!("{SET}/document.utpaint"), noise(3000, 1)),
            (format!("{SET}/composite/Color.png"), fake_png(2000)),
            ("project.json".into(), b"{}".to_vec()),
            ("empty.bin".into(), Vec::new()),
            (
                "notes.txt".into(),
                "compressible text ".repeat(300).into_bytes(),
            ),
        ])
    }
    fn package_of(files: &BTreeMap<String, Vec<u8>>, level: u32) -> Package {
        Package::build(
            files
                .iter()
                .map(|(k, v)| (k.clone(), Blob::from(v.clone())))
                .collect(),
            level,
        )
        .unwrap()
    }
    /// 小さな閾値（今の形に収まらない扱いにして `PGT-4` で書く）。
    fn small(classic_total: u64) -> Thresholds {
        Thresholds {
            classic_total_bytes: classic_total,
            ..Thresholds::REAL
        }
    }
    fn same_entries(a: &Files, b: &Files) {
        assert_eq!(a.keys().collect::<Vec<_>>(), b.keys().collect::<Vec<_>>());
        for (k, v) in a {
            assert_eq!(v.bytes().unwrap(), b[k].bytes().unwrap(), "{k}");
        }
    }

    #[test]
    fn the_classic_form_is_byte_identical_to_the_archive_writer() {
        let mut cases = vec![sample()];
        // 1000 エントリ・一番長い名前・縮まない中身
        let mut many = BTreeMap::from([("document.utpaint".to_owned(), noise(50, 9))]);
        for i in 0..999 {
            many.insert(
                format!("x{i:03}-{}", "a".repeat(80)),
                noise(i % 7, i as u64),
            );
        }
        cases.push(many);
        for files in &cases {
            let old = Archive::from_entries(files.clone())
                .unwrap()
                .to_bytes()
                .unwrap();
            let new = package_of(files, 3).to_bytes().unwrap();
            assert_eq!(new, old);
        }
        // 古い版の manifest（PGT-1・2）も、その版のまま同じバイト列
        let flat = BTreeMap::from([
            ("document.utpaint".to_owned(), noise(500, 3)),
            ("composite/Color.png".to_owned(), fake_png(300)),
        ]);
        for level in [1, 2] {
            let old = Archive::build(
                flat.iter()
                    .map(|(k, v)| (k.clone(), Arc::<[u8]>::from(v.clone())))
                    .collect(),
                level,
                PGT_MIME,
                PGT_PREFIX,
            )
            .unwrap()
            .to_bytes()
            .unwrap();
            assert_eq!(
                package_of(&flat, level).to_bytes().unwrap(),
                old,
                "PGT-{level}"
            );
        }
    }

    #[test]
    fn reading_and_writing_back_a_classic_file_keeps_every_byte() {
        let bytes = Archive::from_entries(sample()).unwrap().to_bytes().unwrap();
        let p = Package::read_bytes(&bytes, &Limits::default()).unwrap();
        assert_eq!(p.manifest_version(), 3);
        assert_eq!(p.to_bytes().unwrap(), bytes);
    }

    /// ファイルから流した中身（小さく分けて書く）を deflate しても、メモリから 1 度に書いたのと同じバイト列になる（今の形のバイト一致の前提）。
    #[test]
    fn deflating_a_streamed_entry_gives_the_same_bytes_as_one_write() {
        let dir = tempdir();
        let mut files = sample();
        files.insert("big.bin".into(), {
            let mut v = "repetitive ".repeat(40_000).into_bytes();
            v.extend(noise(300_000, 4));
            v
        });
        let bytes = package_of(&files, 3).to_bytes().unwrap();
        let path = dir.join("a.pgt");
        std::fs::write(&path, &bytes).unwrap();
        // 全部をファイルの位置で持つ（メモリに残さない）
        let p = read(&Source::open_file(&path).unwrap(), &Limits::default(), 0).unwrap();
        assert!(p
            .files
            .values()
            .filter(|b| !b.is_empty())
            .all(|b| b.in_memory().is_none()));
        assert_eq!(p.to_bytes().unwrap(), bytes);
    }

    #[test]
    fn a_project_beyond_the_classic_limits_is_written_as_pgt_4_and_old_readers_refuse_it() {
        let files = sample();
        let bytes = small(1000).scoped(|| package_of(&files, 3).to_bytes().unwrap());
        let p = Package::read_bytes(&bytes, &Limits::default()).unwrap();
        assert_eq!(p.manifest_version(), 4);
        assert!(p.read_manifest().unwrap().starts_with(b"PIGMENTRA-PGT-4\n"));
        same_entries(&p.files, &package_of(&files, 3).files);
        // 今の読み手（`Archive::read`）は manifest の版で断る
        let refused = Archive::read(&bytes).unwrap_err().to_string();
        assert!(
            refused.contains("PIGMENTRA-PGT-4") && refused.contains("未対応"),
            "{refused}"
        );
        // 書き戻すと、本物の閾値なら今の形に戻る（収まるので）
        let back = p.to_bytes().unwrap();
        assert_eq!(back, package_of(&files, 3).to_bytes().unwrap());
    }

    #[test]
    fn zip64_offsets_and_end_records_are_written_only_when_needed_and_read_back() {
        let files = sample();
        // 位置の zip64（中央ディレクトリから拡張で指す）と、数の zip64（終端の記録）
        for (offset_at, count_above) in [(200, 0xFFFF), (0xFFFF_FFFF, 3), (100, 2)] {
            let t = Thresholds {
                zip64_offset_at: offset_at,
                zip64_count_above: count_above,
                ..small(1000)
            };
            let bytes = t.scoped(|| package_of(&files, 3).to_bytes().unwrap());
            let has_record = bytes.windows(4).any(|w| w == b"PK\x06\x06");
            assert_eq!(
                has_record,
                count_above < 0xFFFF || offset_at < 0xFFFF_FFFF && bytes.len() as u64 > offset_at
            );
            let p = Package::read_bytes(&bytes, &Limits::default()).unwrap();
            same_entries(&p.files, &package_of(&files, 3).files);
            assert!(Archive::read(&bytes).is_err());
        }
        // 今の形には zip64 を使わない（閾値を下げても）
        let t = Thresholds {
            zip64_offset_at: 10,
            zip64_count_above: 1,
            ..Thresholds::REAL
        };
        let bytes = t.scoped(|| package_of(&files, 3).to_bytes().unwrap());
        assert_eq!(
            bytes,
            Archive::from_entries(files).unwrap().to_bytes().unwrap()
        );
    }

    #[test]
    fn a_classic_manifest_with_zip64_structures_is_refused() {
        let files = sample();
        let p = package_of(&files, 3);
        // zip の構造は zip64（位置を拡張で指し、終端の記録もある）、manifest の版だけが 3
        let t = Thresholds {
            zip64_offset_at: 100,
            zip64_count_above: 2,
            ..Thresholds::REAL
        };
        let mut plan = p.plan().unwrap();
        plan.thresholds = t;
        plan.level = 4;
        let mut out = Cursor::new(Vec::new());
        p.write_with(&plan, &mut out).unwrap();
        let bytes = out.into_inner();
        assert!(bytes.windows(4).any(|w| w == b"PK\x06\x06"));
        let e = Package::read_bytes(&bytes, &Limits::default()).unwrap_err();
        assert!(e.to_string().contains("ZIP64"), "{e}");
        // 同じ構造で manifest の版が 4 なら読める
        let mut plan = small(1000).scoped(|| p.plan().unwrap());
        plan.thresholds = t;
        let mut out = Cursor::new(Vec::new());
        p.write_with(&plan, &mut out).unwrap();
        Package::read_bytes(&out.into_inner(), &Limits::default()).unwrap();
    }

    #[test]
    fn pgt_4_limits_come_from_the_layer_pixel_budget() {
        let mut files = sample();
        files.insert(format!("{SET}/document.utpaint.1"), noise(4000, 5));
        let bytes = small(1000).scoped(|| package_of(&files, 3).to_bytes().unwrap());
        // 正本（ヘッダー 3000 ＋ 部分 4000）が予算の 4 倍を超えれば断る（どの予算かを言う）
        let tight = Limits {
            document_bytes: 6999,
            other_bytes: OTHER_BYTES,
        };
        let e = Package::read_bytes(&bytes, &tight).unwrap_err();
        assert!(matches!(e, Error::Budget(_)), "{e:?}");
        assert!(e.to_string().contains("レイヤーのメモリ"), "{e}");
        let enough = Limits {
            document_bytes: 7000,
            other_bytes: OTHER_BYTES,
        };
        Package::read_bytes(&bytes, &enough).unwrap();
        // 全体: 正本のあるセットの数 × 正本の予算 ＋ ほか
        let others: u64 = files
            .iter()
            .filter(|(k, _)| document_owner(k).is_none())
            .map(|(_, v)| v.len() as u64)
            .sum();
        let total_tight = Limits {
            document_bytes: 7000,
            other_bytes: others - 1,
        };
        let e = Package::read_bytes(&bytes, &total_tight).unwrap_err();
        assert!(matches!(e, Error::Budget(_)), "{e:?}");
        // 1 つの部分は 256 MiB まで（宣言だけで、展開の前に断る）
        assert_eq!(
            entry_limit(&format!("{SET}/document.utpaint.7")),
            MAX_PART_BYTES
        );
        assert_eq!(
            entry_limit(&format!("{SET}/document.utpaint")),
            MAX_ONE_ENTRY
        );
        // 予算の 4 倍・既定の下限
        assert_eq!(Limits::from_layer_pixels(1).document_bytes, 4 * (256 << 20));
        assert_eq!(
            Limits::from_layer_pixels(2048 << 20).document_bytes,
            4 * (2048 << 20)
        );
    }

    #[test]
    fn pgt_4_limits_hold_at_the_largest_layer_memory_without_overflow() {
        // 設定の最大（レイヤーのメモリ 65536 MiB = 64 GiB）でも、4 倍は桁あふれせず、境目の 1 バイトで断る
        let top = Limits::from_layer_pixels(65536 << 20);
        assert_eq!(top.document_bytes, 4 * (65536u64 << 20));
        let document = format!("{SET}/document.utpaint");
        top.check([(document.as_str(), top.document_bytes)])
            .unwrap();
        let e = top
            .check([(document.as_str(), top.document_bytes + 1)])
            .unwrap_err();
        assert!(matches!(e, Error::Budget(_)), "{e:?}");
        // 全体はセットの数 × 正本の上限（2 つ目のセットも同じだけ読める）＋ほか
        let other = "sets/1a8fad5b-d9cb-469f-a165-70867728950f/document.utpaint".to_owned();
        top.check([
            (document.as_str(), top.document_bytes),
            (other.as_str(), top.document_bytes),
        ])
        .unwrap();
        // 予算が u64 の端でも掛け算で壊れない（飽和して、断る理由が出る代わりに何でも通る）
        let huge = Limits::from_layer_pixels(u64::MAX);
        assert_eq!(huge.document_bytes, u64::MAX);
        huge.check([(document.as_str(), u64::MAX), (other.as_str(), u64::MAX)])
            .unwrap();
    }

    #[test]
    fn part_names_follow_the_rules() {
        for (name, n) in [
            ("document.utpaint.1", Some(1)),
            (
                "sets/0f8fad5b-d9cb-469f-a165-70867728950e/document.utpaint.12",
                Some(12),
            ),
            ("document.utpaint.0", None),
            ("document.utpaint.01", None),
            ("document.utpaint.", None),
            ("document.utpaint.1a", None),
            ("document.utpaint.1234567890", None),
            ("document.utpaint", None),
            ("composite/document.utpaint.1", None),
        ] {
            assert_eq!(part_number(name), n, "{name}");
        }
    }

    #[test]
    fn a_damaged_entry_is_found_when_streamed_after_opening() {
        let dir = tempdir();
        let files = sample();
        let bytes = package_of(&files, 3).to_bytes().unwrap();
        let path = dir.join("b.pgt");
        std::fs::write(&path, &bytes).unwrap();
        let p = read(&Source::open_file(&path).unwrap(), &Limits::default(), 0).unwrap();
        // 開いた後に外で中身を壊す（無圧縮の PNG の中の 1 バイト）
        let png = bytes
            .windows(8)
            .position(|w| w == [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a])
            .unwrap();
        let mut damaged = bytes.clone();
        damaged[png + 100] ^= 1;
        std::fs::write(&path, &damaged).unwrap();
        let blob = &p.files[&format!("{SET}/composite/Color.png")];
        let e = blob.bytes().unwrap_err();
        assert!(matches!(e, Error::InvalidData(_)), "{e:?}");
    }

    /// 開いたファイルのハンドルは、外で改名・削除・別のファイルへの置き換えをされても、開いたときの中身を読む。置き場の名前の付け替え
    /// （保存で置き換えた後の名前）は、エントリを作り直さない（同じエントリのまま）。
    #[test]
    fn an_opened_file_is_read_through_its_handle_not_its_name() {
        let dir = tempdir();
        let files = sample();
        let bytes = package_of(&files, 3).to_bytes().unwrap();
        let path = dir.join("h.pgt");
        std::fs::write(&path, &bytes).unwrap();
        let p = read(&Source::open_file(&path).unwrap(), &Limits::default(), 0).unwrap();
        let name = format!("{SET}/composite/Color.png");
        let blob = &p.files[&name];
        assert!(blob.in_memory().is_none());
        // 動かす・別のファイルを同じ名前へ置き換える・消す（どれも、開いたときの中身を読む）
        let moved = dir.join("moved.pgt");
        std::fs::rename(&path, &moved).unwrap();
        assert_eq!(&blob.bytes().unwrap()[..], &files[&name][..]);
        std::fs::write(dir.join("other.pgt"), b"not a pgt at all").unwrap();
        std::fs::rename(dir.join("other.pgt"), &path).unwrap();
        assert_eq!(&blob.bytes().unwrap()[..], &files[&name][..]);
        std::fs::remove_file(&path).unwrap();
        std::fs::remove_file(&moved).unwrap();
        assert_eq!(&blob.bytes().unwrap()[..], &files[&name][..]);
        assert_eq!(
            p.to_bytes().unwrap(),
            bytes,
            "消えたあとでも、全部を同じバイト列で書き直せる"
        );
        // 置き場の名前の付け替えは、エントリを作り直さない
        let before = p.files[&name].clone();
        p.note_path(&dir.join("c.pgt"));
        assert!(p.files[&name].same(&before));
        assert_eq!(&p.files[&name].bytes().unwrap()[..], &files[&name][..]);
    }

    /// 全部のエントリが小さい .pgt は、開いたあとファイルを持たない（Windows で、開いている間の改名・削除・上書きを妨げない。ハンドルを
    /// 持つのは、メモリに残さない大きなエントリがあるときだけ）。
    #[test]
    fn a_package_of_only_small_entries_does_not_keep_its_file_open() {
        use pigmentra_io::package::release_at;
        let dir = tempdir();
        let files = sample();
        let path = dir.join("small.pgt");
        std::fs::write(&path, package_of(&files, 3).to_bytes().unwrap()).unwrap();
        // 全部が小さい: 全部メモリに残り、手放す相手（開いたままのハンドル）がいない
        let p = Package::open(&path, &Limits::default()).unwrap();
        assert!(p.files.values().all(|b| b.in_memory().is_some()));
        assert!(
            release_at(&path).is_empty(),
            "全部が小さい .pgt はハンドルを持たない"
        );
        // 比べる相手: 大きなエントリがあれば（メモリに残す大きさを下げて）、ハンドルを持つ
        let big = Thresholds {
            keep_in_memory: 1000,
            ..Thresholds::REAL
        }
        .scoped(|| Package::open(&path, &Limits::default()).unwrap());
        assert!(big.files.values().any(|b| b.in_memory().is_none()));
        let released = release_at(&path);
        assert!(
            !released.is_empty(),
            "大きなエントリを持つ .pgt は開いたハンドルを持つ"
        );
        released.reacquire();
        drop(big);
        assert!(
            release_at(&path).is_empty(),
            "持ち主が手放せば、ハンドルも閉じる"
        );
    }

    /// 同じファイルを何本が同時に読んでも、互いの読む位置を動かさない（ファイルのカーソルを使わず、位置を指定して読む）。
    #[test]
    fn readers_of_one_handle_do_not_move_each_other() {
        let dir = tempdir();
        let mut files = sample();
        files.insert("a.bin".into(), noise(300_000, 21));
        files.insert("b.bin".into(), noise(300_000, 22));
        let bytes = package_of(&files, 3).to_bytes().unwrap();
        let path = dir.join("two.pgt");
        std::fs::write(&path, &bytes).unwrap();
        let p = read(&Source::open_file(&path).unwrap(), &Limits::default(), 0).unwrap();
        let mut a = p.files["a.bin"].reader().unwrap();
        let mut b = p.files["b.bin"].reader().unwrap();
        let (mut got_a, mut got_b) = (Vec::<u8>::new(), Vec::<u8>::new());
        let mut chunk = [0u8; 4096];
        loop {
            let n = a.read(&mut chunk).unwrap();
            got_a.extend(&chunk[..n]);
            let m = b.read(&mut chunk).unwrap();
            got_b.extend(&chunk[..m]);
            if n == 0 && m == 0 {
                break;
            }
        }
        assert_eq!(got_a, files["a.bin"]);
        assert_eq!(got_b, files["b.bin"]);
    }

    /// 置換のために手放した（置換の規則が POSIX でないファイルシステム）ハンドルは、置換に失敗したら掴み直し、置換できたら断る。
    #[test]
    fn a_released_handle_is_taken_again_if_the_replace_fails_and_refused_if_it_succeeds() {
        use pigmentra_io::package::release_at;
        let dir = tempdir();
        let files = sample();
        let bytes = package_of(&files, 3).to_bytes().unwrap();
        let path = dir.join("r.pgt");
        std::fs::write(&path, &bytes).unwrap();
        let p = read(&Source::open_file(&path).unwrap(), &Limits::default(), 0).unwrap();
        let name = format!("{SET}/composite/Color.png");
        // 関係の無い名前は手放さない
        assert!(release_at(&dir.join("elsewhere.pgt")).is_empty());
        assert!(p.files[&name].bytes().is_ok());
        // 手放すと読めない（読もうとすると、手放したと断る）。置換に失敗したら元のファイルが残っているので、掴み直して読める
        let released = release_at(&path);
        assert!(!released.is_empty());
        let refused = p.files[&name].bytes().unwrap_err();
        assert!(
            refused.to_string().contains(pigmentra_io::SOURCE_RELEASED),
            "{refused:?}"
        );
        released.reacquire();
        assert_eq!(&p.files[&name].bytes().unwrap()[..], &files[&name][..]);
        // 置換できた（別のファイルが同じ名前にある）なら、掴み直さない
        let released = release_at(&path);
        std::fs::write(dir.join("new.pgt"), b"replaced").unwrap();
        std::fs::rename(dir.join("new.pgt"), &path).unwrap();
        released.reacquire();
        let refused = p.files[&name].bytes().unwrap_err();
        assert!(
            refused.to_string().contains(pigmentra_io::SOURCE_RELEASED),
            "{refused:?}"
        );
    }

    #[test]
    fn a_held_entry_outlives_its_old_file_and_its_folder_goes_with_the_last_holder() {
        struct Owner(PathBuf);
        impl Drop for Owner {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let dir = tempdir();
        let files = sample();
        let bytes = package_of(&files, 3).to_bytes().unwrap();
        let path = dir.join("held.pgt");
        std::fs::write(&path, &bytes).unwrap();
        let p = read(&Source::open_file(&path).unwrap(), &Limits::default(), 0).unwrap();
        // 置き場の中身のファイル（復旧の世代）は、ハードリンクで置く
        let store = dir.join("contents");
        std::fs::create_dir_all(&store).unwrap();
        let name = format!("{SET}/document.utpaint");
        let content = &files[&name];
        let stored = store.join(format!("{}.bin", hash(content)));
        std::fs::write(&stored, content).unwrap();
        let file = Blob::file(stored.clone(), &name, content.len() as u64, hash(content));
        let held_dir = dir.join("held");
        std::fs::create_dir_all(&held_dir).unwrap();
        let keep: Keep = Arc::new(Owner(held_dir.clone()));
        let held_file = file.hold_in(&held_dir, &keep).unwrap();
        // .pgt の中の位置のエントリは流して写す（確かめながら）。メモリの中身はそのまま
        let zipped = &p.files[&format!("{SET}/composite/Color.png")];
        let held_zip = zipped.hold_in(&held_dir, &keep).unwrap();
        let memory = Blob::from(vec![1u8, 2, 3]);
        assert!(memory.hold_in(&held_dir, &keep).unwrap().same(&memory));
        drop(keep);
        // 元が消えても読める（世代の整理・破棄、.pgt を動かした後）
        std::fs::remove_file(&stored).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(&held_file.bytes().unwrap()[..], &content[..]);
        assert_eq!(
            &held_zip.bytes().unwrap()[..],
            &files[&format!("{SET}/composite/Color.png")][..]
        );
        assert_eq!(held_file.sha256().unwrap(), hash(content));
        // 読み手が残っている間は、エントリを手放しても片付けない
        let reader = held_file.reader().unwrap();
        drop((held_file, held_zip));
        assert!(held_dir.is_dir());
        drop(reader);
        assert!(!held_dir.exists(), "最後の持ち主が手放すと片付く");
    }

    #[test]
    fn blobs_compare_by_content() {
        let a = Blob::from(vec![1, 2, 3]);
        assert_eq!(a, Blob::from(&[1u8, 2, 3][..]));
        assert_ne!(a, Blob::from(vec![1, 2]));
        assert_eq!(a.sha256().unwrap(), hash(&[1, 2, 3]));
        assert_eq!(a.len(), 3);
    }

    /// 試験の一時フォルダ（落とすと消える）。
    struct TempDir(PathBuf);
    impl std::ops::Deref for TempDir {
        type Target = Path;
        fn deref(&self) -> &Path {
            &self.0
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    fn tempdir() -> TempDir {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "pigmentra-package-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        TempDir(dir)
    }

    /// 外の zip の読み手（Python の zipfile・7-Zip など）で確かめるための見本を `PIGMENTRA_DUMP` のフォルダへ書く（手で回す）。
    #[test]
    #[ignore]
    fn dump_zip64_samples_for_an_external_reader() {
        let Some(dir) = std::env::var_os("PIGMENTRA_DUMP") else {
            return;
        };
        let files = sample();
        for (name, t) in [
            ("classic.pgt", Thresholds::REAL),
            ("pgt4.pgt", small(1000)),
            (
                "pgt4-zip64.pgt",
                Thresholds {
                    zip64_offset_at: 100,
                    zip64_count_above: 2,
                    ..small(1000)
                },
            ),
        ] {
            let bytes = t.scoped(|| package_of(&files, 3).to_bytes().unwrap());
            std::fs::write(Path::new(&dir).join(name), bytes).unwrap();
        }
    }

    #[test]
    fn pgt_4_copies_compressed_bytes_of_unchanged_entries_and_stores_incompressible_ones() {
        let dir = tempdir();
        let mut files = sample();
        // 4 MiB を超える、縮まないものと縮むもの
        files.insert("noise.bin".into(), noise(5 << 20, 11));
        files.insert("calm.bin".into(), "abcdefgh".repeat(700_000).into_bytes());
        let bytes = small(1000).scoped(|| package_of(&files, 3).to_bytes().unwrap());
        let method = |bytes: &[u8], name: &str| -> u16 {
            let at = bytes
                .windows(name.len() + 30)
                .position(|w| w.starts_with(b"PK\x03\x04") && &w[30..] == name.as_bytes())
                .unwrap();
            u16::from_le_bytes([bytes[at + 8], bytes[at + 9]])
        };
        assert_eq!(method(&bytes, "noise.bin"), 0, "縮まないものは圧縮しない");
        assert_eq!(method(&bytes, "calm.bin"), 8);
        // ファイルから開いて書き直すと、全部のエントリの圧縮したバイト列をそのまま写す（同じ形なら同じバイト列）
        let path = dir.join("raw.pgt");
        std::fs::write(&path, &bytes).unwrap();
        let opened = read(&Source::open_file(&path).unwrap(), &Limits::default(), 0).unwrap();
        let again = small(1000).scoped(|| opened.to_bytes().unwrap());
        assert_eq!(again, bytes);
        // 中身が同じなら、エントリでない元（外したエントリ）からも写す
        let mut fresh = Package::build(
            files
                .iter()
                .map(|(k, v)| (k.clone(), Blob::from(v.clone())))
                .collect(),
            3,
        )
        .unwrap();
        fresh.remember_donors(opened.files.values());
        let from_donors = small(1000).scoped(|| fresh.to_bytes().unwrap());
        assert_eq!(from_donors, bytes);
        // 今の形（PGT-3）は写さず、いつも今の書き手と同じ
        let classic = opened.to_bytes().unwrap();
        assert_eq!(
            classic,
            Archive::from_entries(files).unwrap().to_bytes().unwrap()
        );
    }

    /// 並べて圧縮した Deflate の流れは、普通の読み手で元に戻り、前のかたまりを辞書にして縮む（かたまりの境目の前後・ちょうどの長さ）。
    #[test]
    fn parallel_deflate_makes_one_stream_any_reader_can_inflate() {
        use std::io::Read as _;
        for len in [4 << 20, (4 << 20) + 1, (5 << 20) + 12345, 3 << 20] {
            // 1 MiB を超える周期の模様（前のかたまりの終わりを辞書にしないと縮みにくい）と、ところどころの雑音
            let mut data: Vec<u8> = (0..len).map(|i| ((i * 7 / 3) % 251) as u8).collect();
            for (k, b) in noise(len / 64, len as u64).into_iter().enumerate() {
                data[k * 64] = b;
            }
            let blob = Blob::from(data.clone());
            let mut out = Vec::new();
            let (crc, n, packed) = ParallelDeflate::run(&blob, &mut out).unwrap();
            assert_eq!(n, len as u64);
            assert_eq!(packed, out.len() as u64);
            assert_eq!(crc, crc32fast::hash(&data));
            let mut back = Vec::new();
            flate2::read::DeflateDecoder::new(&out[..])
                .read_to_end(&mut back)
                .unwrap();
            assert_eq!(back, data, "{len}");
            assert!(out.len() < len / 4, "{len}: {}", out.len());
            // 同じ入力は同じバイト列（スレッドの進み方に依らない）
            let mut again = Vec::new();
            ParallelDeflate::run(&blob, &mut again).unwrap();
            assert_eq!(again, out);
        }
    }

    /// `PGT-4` でも名前の決まりは今と同じ（危ない名前・予約の名前・正本の無いものは、書く前にも読むときにも断る）。
    #[test]
    fn pgt_4_keeps_the_name_rules() {
        for bad in [
            "../x",
            ".hidden",
            "a\\b",
            "sets/BAD/document.utpaint",
            "resources/a/b.png",
            "mimetype",
            "manifest.sha256",
        ] {
            let mut files = sample();
            files.insert(bad.into(), vec![1]);
            let built = Package::build(
                files
                    .iter()
                    .map(|(k, v)| (k.clone(), Blob::from(v.clone())))
                    .collect(),
                4,
            );
            assert!(built.is_err(), "{bad}");
        }
        let mut no_document = sample();
        no_document.retain(|k, _| !k.ends_with("document.utpaint"));
        let built = Package::build(
            no_document
                .iter()
                .map(|(k, v)| (k.clone(), Blob::from(v.clone())))
                .collect(),
            4,
        );
        assert!(built.is_err());
        // 書いた PGT-4 の manifest の名前を危ない名前に変えると、読むときに断る（manifest は圧縮しない大きさにして書き換える）
        let mut files = sample();
        files.insert("ab.bin".into(), vec![7]);
        let p = package_of(&files, 3);
        let mut plan = small(1000).scoped(|| p.plan().unwrap());
        let text = String::from_utf8(plan.manifest.to_vec())
            .unwrap()
            .replace(" ab.bin\n", " a/.b\n");
        plan.manifest = Arc::from(text.into_bytes());
        let mut out = Cursor::new(Vec::new());
        p.write_with(&plan, &mut out).unwrap();
        assert!(Package::read_bytes(&out.into_inner(), &Limits::default()).is_err());
    }

    fn pool(threads: usize) -> rayon::ThreadPool {
        rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .unwrap()
    }

    /// エントリごとの仕事を並べても、結果は 1 つずつかけたときと同じ（並び・断った理由）。どのスレッド数でも、はじめに断った要素より後ろの
    /// 理由は返らない（前の要素のほうが遅くても）。
    #[test]
    fn work_in_parallel_returns_the_results_in_order_and_the_first_failure_in_order() {
        let items: Vec<u32> = (0..200).collect();
        for threads in [1, 2, 3, 8] {
            let ok =
                pool(threads).install(|| first_failure_in_order(&items, |n| Ok(n * 2)).unwrap());
            assert_eq!(
                ok,
                items.iter().map(|n| n * 2).collect::<Vec<_>>(),
                "{threads}"
            );
            for _ in 0..10 {
                let failed = pool(threads).install(|| {
                    first_failure_in_order(&items, |n| {
                        // 前の断り（37）は遅く、後ろの断り（55・150）は速い
                        if *n == 37 {
                            std::thread::sleep(std::time::Duration::from_millis(30));
                        }
                        match n {
                            37 | 55 | 150 => Err(Error::InvalidData(format!("断り {n}"))),
                            _ => Ok(*n),
                        }
                    })
                });
                let Err(Error::InvalidData(why)) = failed else {
                    panic!("断らなかった: {failed:?}");
                };
                assert_eq!(why, "断り 37", "{threads} 本");
            }
        }
        // 空
        assert!(first_failure_in_order::<u32, u32>(&[], |_| unreachable!())
            .unwrap()
            .is_empty());
    }

    /// 1 回目の数え（全エントリの長さと SHA-256・manifest）と、書いたものの読み直し（全エントリの確かめ）は、スレッド数に依らず同じ結果・
    /// 同じ断りの理由（名前の順にいちばん前に壊れたエントリ）。壊れたものは、名前の順で前のエントリの理由が先に出る。
    #[test]
    fn planning_and_verifying_do_not_depend_on_the_thread_count() {
        let mut files = BTreeMap::new();
        for i in 0..24u64 {
            files.insert(
                format!("{SET}/layer-{i:02}.bin"),
                noise(2000 + (i as usize) * 777, i + 5),
            );
        }
        files.insert(format!("{SET}/document.utpaint"), noise(4000, 99));
        files.insert(format!("{SET}/composite/Color.png"), fake_png(2000));
        files.insert("project.json".into(), b"{}".to_vec());
        let p = package_of(&files, 3);
        let reference = pool(1).install(|| p.to_bytes().unwrap());
        for threads in [2, 3, 8] {
            assert_eq!(
                pool(threads).install(|| p.to_bytes().unwrap()),
                reference,
                "{threads} 本の plan と書き込み"
            );
        }
        // 読み直し: 同じ中身（名前・長さ・SHA-256）
        let digest = |threads: usize, bytes: &[u8]| {
            pool(threads).install(|| {
                let read = Package::read_bytes(bytes, &Limits::default()).unwrap();
                read.entries()
                    .iter()
                    .map(|(n, b)| (n.clone(), b.len(), b.sha256().unwrap()))
                    .collect::<Vec<_>>()
            })
        };
        let expected = digest(1, &reference);
        assert_eq!(expected.len(), files.len());
        for threads in [2, 8] {
            assert_eq!(digest(threads, &reference), expected, "{threads}");
        }
        // 壊す: 圧縮しないエントリ（PNG。ファイルの中の位置を印から探せる）を増やして、その中身の 2 つを書き換える
        let mut with_pngs = files.clone();
        for i in 0..6u64 {
            with_pngs.insert(
                format!("{SET}/composite/Layer{i}.png"),
                fake_png(1500 + i as usize * 100),
            );
        }
        let p = package_of(&with_pngs, 3);
        let good = p.to_bytes().unwrap();
        let find = |bytes: &[u8], from: usize, len: usize| -> usize {
            // fake_png の始まり（PNG の印）を探す
            (from..bytes.len() - len)
                .find(|&i| bytes[i..i + 8] == [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a])
                .expect("PNG の印")
        };
        let mut starts = Vec::new();
        let mut at = 0;
        for _ in 0..7 {
            at = find(&good, at, 8);
            starts.push(at);
            at += 8;
        }
        // PNG はファイルの中でも名前の順（Color.png・Layer0.png…）。Layer2 と Layer4 を壊す（名前の順で Layer2 が先に断られる）
        let mut bad = good.clone();
        for k in [3usize, 5] {
            bad[starts[k] + 100] ^= 0xff;
        }
        let reason = |threads: usize| {
            pool(threads).install(|| {
                (0..5)
                    .map(|_| match Package::read_bytes(&bad, &Limits::default()) {
                        Ok(_) => panic!("壊れたのに読めた"),
                        Err(e) => e.to_string(),
                    })
                    .collect::<Vec<_>>()
            })
        };
        let first = reason(1)[0].clone();
        assert!(first.contains("Layer2.png"), "{first}");
        for threads in [1, 2, 3, 8] {
            for (i, why) in reason(threads).iter().enumerate() {
                assert_eq!(why, &first, "{threads} 本の {i} 回目");
            }
        }
    }
}

mod brushes_sut_blob_build {
    //! 試験用の BLOB の組み立て（公開の解析の形）。

    pub fn effector(
        header_len: usize,
        flags: u32,
        pressure_min: u32,
        curves: &[&[(f64, f64)]],
    ) -> Vec<u8> {
        let mut out = Vec::new();
        let mut ints = vec![0u32; header_len / 4];
        ints[0] = header_len as u32;
        ints[1] = 1;
        ints[2] = flags;
        ints[3] = pressure_min;
        for i in ints {
            out.extend_from_slice(&i.to_be_bytes());
        }
        for curve in curves {
            for i in [12u32, curve.len() as u32, 16] {
                out.extend_from_slice(&i.to_be_bytes());
            }
            for (x, y) in *curve {
                out.extend_from_slice(&x.to_be_bytes());
                out.extend_from_slice(&y.to_be_bytes());
            }
        }
        out
    }

    fn utf16le(s: &str) -> Vec<u8> {
        s.encode_utf16().flat_map(|u| u.to_le_bytes()).collect()
    }

    /// 参照の並び。1 項目 = [元の場所, カタログの場所, 画像の名前]。
    pub fn refs(items: &[[&str; 3]]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&8u32.to_be_bytes());
        out.extend_from_slice(&(items.len() as u32).to_be_bytes());
        for [original, catalog, image] in items {
            let first = utf16le(original);
            let body_len = first.len();
            out.extend_from_slice(&(body_len as u32 + 8).to_be_bytes());
            out.extend_from_slice(&(first.len() as u32).to_be_bytes());
            out.extend_from_slice(&first);
            for (kind, s) in [(1u32, catalog), (2u32, image)] {
                let b = utf16le(s);
                out.extend_from_slice(&kind.to_be_bytes());
                out.extend_from_slice(&(b.len() as u32).to_be_bytes());
                out.extend_from_slice(&b);
            }
            out.extend_from_slice(&0u32.to_be_bytes());
        }
        out
    }
}

mod brushes_sut_tar_build {
    //! 試験用の tar の組み立て（ustar）。

    use pigmentra_io::brushes::sut::tar::BLOCK;

    pub fn header(name: &str, size: usize, typeflag: u8) -> [u8; BLOCK] {
        let mut h = [0u8; BLOCK];
        let n = name.as_bytes();
        h[..n.len().min(100)].copy_from_slice(&n[..n.len().min(100)]);
        h[100..107].copy_from_slice(b"0000644");
        h[108..115].copy_from_slice(b"0000000");
        h[116..123].copy_from_slice(b"0000000");
        h[124..135].copy_from_slice(format!("{size:011o}").as_bytes());
        h[136..147].copy_from_slice(b"00000000000");
        h[156] = typeflag;
        h[257..262].copy_from_slice(b"ustar");
        h[263..265].copy_from_slice(b"00");
        for b in &mut h[148..156] {
            *b = b' ';
        }
        let sum: u32 = h.iter().map(|&b| b as u32).sum();
        h[148..155].copy_from_slice(format!("{sum:06o}\0").as_bytes());
        h[155] = b' ';
        h
    }

    pub fn tar(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut out = Vec::new();
        for (name, data) in files {
            out.extend_from_slice(&header(name, data.len(), b'0'));
            out.extend_from_slice(data);
            out.resize(out.len().div_ceil(BLOCK) * BLOCK, 0);
        }
        out.extend_from_slice(&[0u8; BLOCK * 2]);
        out
    }
}
