use pipex_core::hmac_wire::{sign_with, verify_with, Algorithm, Error, Tag};
use pipex_core::pipeline::Limits;

fn limits(input: u64, output: u64) -> Limits {
    Limits {
        max_input: input,
        max_output: output,
    }
}

// These deliberately synthetic callbacks test framing only, not cryptography.
#[test]
fn signing_appends_the_exact_provider_tag() {
    for algorithm in [Algorithm::Sha256, Algorithm::Sha512] {
        let input = b"abc";
        let size = input.len() + algorithm.tag_len();
        let tagged = sign_with(input, algorithm, limits(3, size as u64), |data| {
            assert_eq!(data, input);
            Ok(match algorithm {
                Algorithm::Sha256 => Tag::Sha256([0x42; 32]),
                Algorithm::Sha512 => Tag::Sha512([0x42; 64]),
            })
        })
        .unwrap();
        assert_eq!(&tagged[..3], input);
        assert_eq!(tagged.len(), size);
        assert!(tagged[3..].iter().all(|byte| *byte == 0x42));
    }
}

#[test]
fn verification_returns_original_slice_only_after_provider_success() {
    let input = [b"abc".as_slice(), &[0x42; 32]].concat();
    let result = verify_with(&input, Algorithm::Sha256, limits(35, 3), |data, tag| {
        assert_eq!(data, b"abc");
        assert_eq!(tag, &[0x42; 32]);
        Ok(())
    })
    .unwrap();
    assert_eq!(result, b"abc");
    assert_eq!(result.as_ptr(), input.as_ptr());

    assert_eq!(
        verify_with(&input, Algorithm::Sha256, limits(35, 3), |_, _| {
            Err(Error::Authentication)
        }),
        Err(Error::Authentication)
    );
}

#[test]
fn invalid_budgets_and_truncation_do_not_invoke_provider() {
    assert_eq!(
        sign_with(b"abc", Algorithm::Sha256, limits(2, 2), |_| {
            panic!("provider called on excessive input")
        }),
        Err(Error::InputLimit)
    );
    assert_eq!(
        sign_with(b"abc", Algorithm::Sha256, limits(3, 34), |_| {
            panic!("provider called on excessive output")
        }),
        Err(Error::OutputLimit)
    );
    assert_eq!(
        verify_with(&[0; 31], Algorithm::Sha256, limits(31, 31), |_, _| {
            panic!("provider called on truncated tag")
        }),
        Err(Error::Truncated)
    );
    assert_eq!(
        verify_with(&[0; 35], Algorithm::Sha256, limits(35, 2), |_, _| {
            panic!("provider called on excessive output")
        }),
        Err(Error::OutputLimit)
    );
    assert_eq!(
        verify_with(&[0; 35], Algorithm::Sha256, limits(34, 3), |_, _| {
            panic!("provider called on excessive input")
        }),
        Err(Error::InputLimit)
    );
}

#[test]
fn rejects_mismatched_provider_tag_and_preserves_provider_failure() {
    assert_eq!(
        sign_with(b"", Algorithm::Sha256, limits(1, 32), |_| {
            Ok(Tag::Sha512([0; 64]))
        }),
        Err(Error::Provider)
    );
    assert_eq!(
        sign_with(b"", Algorithm::Sha256, limits(1, 32), |_| {
            Err(Error::Provider)
        }),
        Err(Error::Provider)
    );
}

#[test]
fn plugin_budget_includes_previous_stage_output_and_empty_payload() {
    let tagged = sign_with(b"abc", Algorithm::Sha256, limits(1, 35), |_| {
        Ok(Tag::Sha256([0; 32]))
    })
    .unwrap();
    assert_eq!(tagged.len(), 35);
    let empty = sign_with(b"", Algorithm::Sha512, limits(0, 64), |_| {
        Ok(Tag::Sha512([0; 64]))
    })
    .unwrap();
    assert_eq!(empty.len(), 64);
    assert_eq!(
        verify_with(&empty, Algorithm::Sha512, limits(64, 0), |data, _| {
            assert!(data.is_empty());
            Ok(())
        })
        .unwrap(),
        b""
    );
}
