//! Wire format shared with android/src/Session.java. One key per connection.
use ring::{aead, agreement, digest, hkdf, rand};
use std::io::{Read, Write};

const MAGIC: &[u8; 4] = b"QW01";
pub const SAMPLES: usize = 480;
pub const PACKET: usize = 1 + SAMPLES * 2 + 16;

pub struct Session {
    pub code: String,
    key: aead::LessSafeKey,
    control: aead::LessSafeKey,
    commands: u32,
    sequence: u32,
}

impl Session {
    pub fn pair(io: &mut (impl Read + Write)) -> Result<Self, &'static str> {
        const BAD: &str = "Pairing failed. Reopen QuietWire on the phone.";
        let mut hello = [0; 36];
        io.read_exact(&mut hello).map_err(|_| BAD)?;
        if &hello[..4] != MAGIC {
            return Err(BAD);
        }
        let private = agreement::EphemeralPrivateKey::generate(
            &agreement::ECDH_P256,
            &rand::SystemRandom::new(),
        )
        .map_err(|_| BAD)?;
        let pc = private.compute_public_key().map_err(|_| BAD)?;
        io.write_all(pc.as_ref()).map_err(|_| BAD)?;
        let mut phone = [0; 65];
        io.read_exact(&mut phone).map_err(|_| BAD)?;
        // The phone commits to its key before it learns the PC key.
        if digest::digest(&digest::SHA256, &phone).as_ref() != &hello[4..] {
            return Err(BAD);
        }
        let mut transcript = digest::Context::new(&digest::SHA256);
        for part in [MAGIC.as_slice(), phone.as_slice(), pc.as_ref()] {
            transcript.update(part);
        }
        let salt = hkdf::Salt::new(hkdf::HKDF_SHA256, transcript.finish().as_ref());
        let peer = agreement::UnparsedPublicKey::new(&agreement::ECDH_P256, phone);
        let prk = agreement::agree_ephemeral(private, &peer, |secret| salt.extract(secret))
            .map_err(|_| BAD)?;
        let key = aead::UnboundKey::from(
            prk.expand(&[b"audio"], &aead::AES_256_GCM)
                .map_err(|_| BAD)?,
        );
        let control = aead::UnboundKey::from(
            prk.expand(&[b"control"], &aead::AES_256_GCM)
                .map_err(|_| BAD)?,
        );
        let mut check = [0; 32];
        prk.expand(&[b"check"], hkdf::HKDF_SHA256)
            .map_err(|_| BAD)?
            .fill(&mut check)
            .map_err(|_| BAD)?;
        let n = u32::from_be_bytes(check[..4].try_into().unwrap()) % 1_000_000;
        Ok(Self {
            code: format!("{:03} {:03}", n / 1000, n % 1000),
            key: aead::LessSafeKey::new(key),
            control: aead::LessSafeKey::new(control),
            commands: 0,
            sequence: 0,
        })
    }

    pub fn command(&mut self, out: &mut impl Write, muted: bool) -> Result<(), &'static str> {
        let mut nonce = [0; 12];
        nonce[8..].copy_from_slice(&self.commands.to_be_bytes());
        self.commands = self.commands.checked_add(1).ok_or("Session expired.")?;
        let mut packet = vec![u8::from(!muted)];
        self.control
            .seal_in_place_append_tag(
                aead::Nonce::assume_unique_for_key(nonce),
                aead::Aad::empty(),
                &mut packet,
            )
            .map_err(|_| "Control error.")?;
        out.write_all(&packet).map_err(|_| "Phone disconnected.")
    }

    pub fn open<'a>(&mut self, packet: &'a mut [u8; PACKET]) -> Result<&'a [u8], &'static str> {
        let mut nonce = [0; 12];
        nonce[8..].copy_from_slice(&self.sequence.to_be_bytes());
        self.sequence = self.sequence.checked_add(1).ok_or("Session expired.")?;
        let data = self
            .key
            .open_in_place(
                aead::Nonce::assume_unique_for_key(nonce),
                aead::Aad::empty(),
                packet,
            )
            .map_err(|_| "Audio verification failed. Disconnected.")?;
        Ok(data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_wrong_protocol_and_bad_commitment() {
        let mut bad = std::io::Cursor::new([0u8; 166]);
        assert!(Session::pair(&mut bad).is_err());
        bad.set_position(0);
        bad.get_mut()[..4].copy_from_slice(MAGIC);
        assert!(Session::pair(&mut bad).is_err());
    }
}
