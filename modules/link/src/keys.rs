//! The keys of one device.

use crate::{LinkError, Result, hash, hex, random, unhex};
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use snow::Builder;
use zeroize::{Zeroize, ZeroizeOnDrop};

/// The key of what the devices keep: notes and lists of them.
#[derive(Clone, PartialEq, Eq, Zeroize, ZeroizeOnDrop)]
pub struct Key(pub [u8; 32]);

impl Key {
    pub fn new() -> Result<Self> {
        Ok(Self(random()?))
    }
}

impl std::fmt::Debug for Key {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Key(..)")
    }
}

impl Serialize for Key {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        serializer.serialize_str(&hex(&self.0))
    }
}

impl<'de> Deserialize<'de> for Key {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        let text = zeroize::Zeroizing::new(String::deserialize(deserializer)?);

        to_32(&text)
            .map(Self)
            .ok_or_else(|| serde::de::Error::custom("not a key"))
    }
}

pub(crate) fn to_32(text: &str) -> Option<[u8; 32]> {
    unhex(text)?.try_into().ok()
}

/// What only this device has.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Identity {
    /// X25519: proves who calls, and opens what is wrapped for this device.
    call: Key,
    call_public: String,
    /// Ed25519: signs.
    sign: Key,
}

/// What the others know of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Public {
    pub call: String,
    pub sign: String,
}

const WRAP: &str = "Noise_N_25519_ChaChaPoly_SHA256";

impl Identity {
    pub fn new() -> Result<Self> {
        let pair = Builder::new(WRAP.parse()?).generate_keypair()?;
        let call = pair.private.try_into().map_err(|_| LinkError::Crypto)?;

        Ok(Self {
            call: Key(call),
            call_public: hex(&pair.public),
            sign: Key::new()?,
        })
    }

    pub fn public(&self) -> Public {
        Public {
            call: self.call_public.clone(),
            sign: hex(self.signer().verifying_key().as_bytes()),
        }
    }

    pub fn id(&self) -> String {
        self.public().id()
    }

    pub(crate) fn call(&self) -> &[u8; 32] {
        &self.call.0
    }

    fn signer(&self) -> SigningKey {
        SigningKey::from_bytes(&self.sign.0)
    }

    /// `what` says what kind of thing it is: a signature of one is none of another.
    pub(crate) fn sign(&self, what: &str, bytes: &[u8]) -> String {
        hex(&self
            .signer()
            .sign(&hash(&[what.as_bytes(), bytes]))
            .to_bytes())
    }

    /// Open what [`Public::wrap`] closed for this device.
    pub(crate) fn unwrap_for_me(&self, about: &[u8], wrapped: &str) -> Option<Vec<u8>> {
        let wrapped = unhex(wrapped)?;
        let mut noise = Builder::new(WRAP.parse().ok()?)
            .prologue(about)
            .ok()?
            .local_private_key(&self.call.0)
            .ok()?
            .build_responder()
            .ok()?;
        let mut plain = vec![0; wrapped.len()];
        let length = noise.read_message(&wrapped, &mut plain).ok()?;

        plain.truncate(length);
        Some(plain)
    }
}

impl Public {
    /// What a device is called everywhere: it belongs to these keys and no others.
    pub fn id(&self) -> String {
        hex(&hash(&[
            b"aujar link device",
            self.call.as_bytes(),
            self.sign.as_bytes(),
        ])[..16])
    }

    /// Two keys, written the one way they are written here.
    pub(crate) fn is_sane(&self) -> bool {
        [&self.call, &self.sign]
            .into_iter()
            .all(|key| to_32(key).is_some_and(|bytes| hex(&bytes) == *key))
    }

    pub(crate) fn has_signed(&self, what: &str, bytes: &[u8], signature: &str) -> bool {
        (|| {
            let key = VerifyingKey::from_bytes(&to_32(&self.sign)?).ok()?;
            let signature = Signature::from_bytes(&unhex(signature)?.try_into().ok()?);

            // The strict one: a key that fits every signature is none.
            key.verify_strict(&hash(&[what.as_bytes(), bytes]), &signature)
                .ok()
        })()
        .is_some()
    }

    /// Close `plain` so that only this device opens it, also while it is off.
    pub(crate) fn wrap(&self, about: &[u8], plain: &[u8]) -> Result<String> {
        let to = to_32(&self.call).ok_or(LinkError::Damaged)?;
        let mut noise = Builder::new(WRAP.parse()?)
            .prologue(about)?
            .remote_public_key(&to)?
            .build_initiator()?;
        let mut wrapped = vec![0; plain.len() + 48];
        let length = noise.write_message(plain, &mut wrapped)?;

        Ok(hex(&wrapped[..length]))
    }
}

// region:    --- Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_device_it_is_for_opens_what_is_wrapped() {
        let (a, b) = (Identity::new().unwrap(), Identity::new().unwrap());
        let wrapped = a.public().wrap(b"group", b"the key").unwrap();

        assert_eq!(a.unwrap_for_me(b"group", &wrapped).unwrap(), b"the key");
        assert_eq!(a.unwrap_for_me(b"other", &wrapped), None);
        assert_eq!(b.unwrap_for_me(b"group", &wrapped), None);
        assert_eq!(a.unwrap_for_me(b"group", "zz"), None);
    }

    #[test]
    fn a_signature_is_for_one_thing_of_one_device() {
        let (a, b) = (Identity::new().unwrap(), Identity::new().unwrap());
        let signature = a.sign("list", b"one");

        assert!(a.public().has_signed("list", b"one", &signature));
        assert!(!a.public().has_signed("list", b"two", &signature));
        assert!(!a.public().has_signed("sheet", b"one", &signature));
        assert!(!b.public().has_signed("list", b"one", &signature));
        assert!(!a.public().has_signed("list", b"one", ""));
    }

    #[test]
    fn an_identity_is_read_again_and_not_shown() {
        let one = Identity::new().unwrap();
        let text = serde_json::to_string(&one).unwrap();
        let again: Identity = serde_json::from_str(&text).unwrap();

        assert_eq!(again.id(), one.id());
        assert!(again.public().is_sane());
        assert!(!format!("{one:?}").contains(&hex(&one.call.0)));
        assert!(serde_json::from_str::<Key>("\"é\"").is_err());
    }
}

// endregion: --- Tests
