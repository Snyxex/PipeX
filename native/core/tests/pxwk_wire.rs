use pipex_core::pxwk_wire::{encode, frame_header, Decoder, Error, Limits, END, MAGIC};

const PACKET: &[u8] =
    b"PXWK\x01\x00\x00\x00\x03abc\x00\x00\x00\x00\x00\x00\x00\x02\x00\xff\xff\xff\xff\xff";

fn limits() -> Limits {
    Limits {
        max_input: 128,
        max_frame_bytes: 8,
        max_frames: 3,
    }
}

fn collect(chunks: &[&[u8]]) -> Result<Vec<Vec<u8>>, Error> {
    let mut decoder = Decoder::new(limits());
    let mut frames = Vec::new();
    for chunk in chunks {
        decoder.push(chunk, |bytes| {
            frames.push(bytes.to_vec());
            Ok(())
        })?;
    }
    decoder.finish()?;
    Ok(frames)
}

#[test]
fn exact_wire_bytes_and_all_split_positions() {
    let frames = [b"abc".as_slice(), b"", b"\x00\xff"];
    assert_eq!(encode(&frames, limits(), 26).unwrap(), PACKET);
    let expected = frames.map(<[u8]>::to_vec).to_vec();
    for split in 0..=PACKET.len() {
        assert_eq!(
            collect(&[&PACKET[..split], &PACKET[split..]]).unwrap(),
            expected
        );
    }
    let chunks = PACKET.chunks(1).collect::<Vec<_>>();
    assert_eq!(collect(&chunks).unwrap(), expected);
}

#[test]
fn empty_stream_and_empty_frame_are_distinct() {
    let empty = [MAGIC.as_slice(), END.as_slice()].concat();
    assert_eq!(encode(&[], limits(), 9).unwrap(), empty);
    assert!(collect(&[&empty]).unwrap().is_empty());
    let one = encode(&[b""], limits(), 13).unwrap();
    assert_eq!(collect(&[&one]).unwrap(), vec![Vec::<u8>::new()]);
}

#[test]
fn every_truncated_prefix_and_trailing_data_fail() {
    for end in 0..PACKET.len() {
        assert_eq!(collect(&[&PACKET[..end]]), Err(Error::Incomplete));
    }
    assert_eq!(collect(&[PACKET, b"x"]), Err(Error::Trailing));
    let mut wrong = PACKET.to_vec();
    wrong[4] = 2;
    assert_eq!(collect(&[&wrong]), Err(Error::Header));
}

#[test]
fn limits_and_reserved_marker_are_enforced() {
    assert_eq!(frame_header(9, 8), Err(Error::FrameLimit));
    assert_eq!(
        frame_header(u32::MAX as usize, u32::MAX),
        Err(Error::FrameLimit)
    );
    assert_eq!(
        encode(&[b"abc", b"", b"\x00\xff"], limits(), 25),
        Err(Error::OutputLimit)
    );
    assert_eq!(
        encode(&[b"", b"", b"", b""], limits(), 100),
        Err(Error::FrameCount)
    );
    let mut decoder = Decoder::new(Limits {
        max_frames: 0,
        ..limits()
    });
    assert_eq!(
        decoder.push(PACKET, |_| panic!("unexpected frame")),
        Err(Error::FrameCount)
    );
    let mut decoder = Decoder::new(Limits {
        max_input: 4,
        ..limits()
    });
    assert_eq!(
        decoder.push(PACKET, |_| panic!("unexpected frame")),
        Err(Error::InputLimit)
    );
    let mut decoder = Decoder::new(limits());
    assert_eq!(
        decoder.push(b"PXWK\x01\x00\x00\x00\x09", |_| panic!("unexpected frame")),
        Err(Error::FrameLimit)
    );
}

#[test]
fn consumer_and_incomplete_errors_are_sticky() {
    let mut decoder = Decoder::new(limits());
    assert_eq!(
        decoder.push(PACKET, |_| Err(Error::Consumer)),
        Err(Error::Consumer)
    );
    assert_eq!(decoder.frames(), 0);
    assert_eq!(decoder.push(&[], |_| Ok(())), Err(Error::Consumer));
    assert_eq!(decoder.finish(), Err(Error::Consumer));
    let mut decoder = Decoder::new(limits());
    decoder.push(&MAGIC, |_| Ok(())).unwrap();
    assert_eq!(decoder.finish(), Err(Error::Incomplete));
    assert_eq!(decoder.push(&END, |_| Ok(())), Err(Error::Incomplete));
}
