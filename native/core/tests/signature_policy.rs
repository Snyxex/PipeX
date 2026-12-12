use pipex_core::signature_policy::{policy, Digest, Error, KeyRole, Operation, Scheme, PQ_CONTEXT};

#[test]
fn rsa_pss_preserves_digest_and_salt_policy() {
    for (role, operation) in [
        (KeyRole::Private, Operation::Sign),
        (KeyRole::Public, Operation::Verify),
    ] {
        let p = policy("rsa", role, operation, false).unwrap();
        assert_eq!(p.scheme, Scheme::RsaPss);
        assert_eq!(p.digest, Digest::Sha256);
        assert_eq!(p.pss_salt_bytes, Some(32));
        assert_eq!(p.context, None);
        assert_eq!(
            policy("rsa", role, operation, true),
            Err(Error::PostQuantumRequired)
        );
    }
}

#[test]
fn all_pq_variants_preserve_domain_and_prehash() {
    let names = [
        "ml-dsa-44",
        "ml-dsa-65",
        "ml-dsa-87",
        "slh-dsa-sha2-128f",
        "slh-dsa-sha2-128s",
        "slh-dsa-sha2-192f",
        "slh-dsa-sha2-192s",
        "slh-dsa-sha2-256f",
        "slh-dsa-sha2-256s",
        "slh-dsa-shake-128f",
        "slh-dsa-shake-128s",
        "slh-dsa-shake-192f",
        "slh-dsa-shake-192s",
        "slh-dsa-shake-256f",
        "slh-dsa-shake-256s",
    ];
    assert_eq!(PQ_CONTEXT, b"PipeX detached file signature v1 SHA-512");
    for name in names {
        for (role, operation) in [
            (KeyRole::Private, Operation::Sign),
            (KeyRole::Public, Operation::Verify),
        ] {
            let p = policy(name, role, operation, true).unwrap();
            assert_eq!(
                p.scheme,
                if name.starts_with("ml-") {
                    Scheme::MlDsa
                } else {
                    Scheme::SlhDsa
                }
            );
            assert_eq!(p.digest, Digest::Sha512);
            assert_eq!(p.context, Some(PQ_CONTEXT));
            assert_eq!(p.pss_salt_bytes, None);
        }
    }
}

#[test]
fn rejects_unsupported_keys_and_wrong_roles() {
    for name in [
        "rsa-pss",
        "ed25519",
        "ec",
        "ml-dsa-45",
        "slh-dsa-sha2-128",
        "ML-DSA-44",
        "",
    ] {
        assert_eq!(
            policy(name, KeyRole::Public, Operation::Verify, false),
            Err(Error::UnsupportedKey)
        );
    }
    assert_eq!(
        policy("ml-dsa-44", KeyRole::Public, Operation::Sign, true),
        Err(Error::WrongRole)
    );
    assert_eq!(
        policy("rsa", KeyRole::Private, Operation::Verify, false),
        Err(Error::WrongRole)
    );
}
