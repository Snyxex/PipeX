use pipex_core::frame_limits::{Error, Scanner};

#[test]
fn ts_frame_vectors_whole_and_fragmented() {
    for line in include_str!("../../../test/fixtures/frame-limits.txt")
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
    {
        let fields: Vec<_> = line.split_whitespace().collect();
        let [name, bytes, frames, hex, outcome] = fields.as_slice() else {
            panic!("bad fixture: {line}")
        };
        let new = || Scanner::new(bytes.parse().unwrap(), frames.parse().unwrap());
        let data: Vec<_> = hex
            .trim_matches('-')
            .as_bytes()
            .chunks_exact(2)
            .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
            .collect();
        let ends: Result<Vec<usize>, Error> = match *outcome {
            "invalid" => Err(Error::Invalid),
            "incomplete" => Err(Error::Incomplete),
            "size" => Err(Error::Size),
            "count" => Err(Error::Count),
            "-" => Ok(Vec::new()),
            offsets => Ok(offsets.split(',').map(|s| s.parse().unwrap()).collect()),
        };
        let expected = ends.as_ref().map(|v| v.len() as u64).map_err(|e| *e);
        for split in 0..=data.len() {
            let mut scanner = new();
            let (a, b) = data.split_at(split);
            let first = scanner.scan(a);
            if let Ok(offsets) = &ends {
                assert_eq!(
                    first,
                    Ok(offsets.partition_point(|n| *n <= split) as u64),
                    "{name} at {split}"
                );
            }
            let result = first
                .and_then(|_| scanner.scan(b))
                .and_then(|_| scanner.finish());
            assert_eq!(result, expected, "{name} at {split}");
        }
        let mut scanner = new();
        let scanned = data
            .iter()
            .try_for_each(|b| scanner.scan(std::slice::from_ref(b)).map(|_| ()));
        if expected == Err(Error::Incomplete) {
            assert!(scanned.is_ok(), "{name} rejected before EOF");
        }
        assert_eq!(
            scanned.and_then(|_| scanner.finish()),
            expected,
            "{name} bytewise"
        );
    }
}
