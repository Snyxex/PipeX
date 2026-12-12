//! Internal file signature policy, not a signing or verification implementation.
pub const PQ_CONTEXT: &[u8] = b"PipeX detached file signature v1 SHA-512";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Digest {
    Sha256,
    Sha512,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyRole {
    Public,
    Private,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operation {
    Sign,
    Verify,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scheme {
    RsaPss,
    MlDsa,
    SlhDsa,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    UnsupportedKey,
    WrongRole,
    PostQuantumRequired,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Policy {
    pub scheme: Scheme,
    pub digest: Digest,
    pub context: Option<&'static [u8]>,
    /// For RSA-PSS only: salt length equals digest length.
    pub pss_salt_bytes: Option<usize>,
}

/// Match the reference Node KeyObject algorithm names. The caller must
/// obtain the name and role from a trusted key implementation, not metadata
/// supplied by the signature sender.
pub fn policy(
    key_type: &str,
    role: KeyRole,
    operation: Operation,
    require_post_quantum: bool,
) -> Result<Policy, Error> {
    let expected_role = match operation {
        Operation::Sign => KeyRole::Private,
        Operation::Verify => KeyRole::Public,
    };
    if role != expected_role {
        return Err(Error::WrongRole);
    }
    let scheme = match key_type {
        "rsa" => Scheme::RsaPss,
        "ml-dsa-44" | "ml-dsa-65" | "ml-dsa-87" => Scheme::MlDsa,
        "slh-dsa-sha2-128f" | "slh-dsa-sha2-128s" | "slh-dsa-sha2-192f" | "slh-dsa-sha2-192s"
        | "slh-dsa-sha2-256f" | "slh-dsa-sha2-256s" | "slh-dsa-shake-128f"
        | "slh-dsa-shake-128s" | "slh-dsa-shake-192f" | "slh-dsa-shake-192s"
        | "slh-dsa-shake-256f" | "slh-dsa-shake-256s" => Scheme::SlhDsa,
        _ => return Err(Error::UnsupportedKey),
    };
    if scheme == Scheme::RsaPss {
        if require_post_quantum {
            return Err(Error::PostQuantumRequired);
        }
        Ok(Policy {
            scheme,
            digest: Digest::Sha256,
            context: None,
            pss_salt_bytes: Some(32),
        })
    } else {
        Ok(Policy {
            scheme,
            digest: Digest::Sha512,
            context: Some(PQ_CONTEXT),
            pss_salt_bytes: None,
        })
    }
}
