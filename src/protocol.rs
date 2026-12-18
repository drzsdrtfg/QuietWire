//! Wire format shared with android/src/Session.java. One key per connection.
use crate::framing::{Channel, CONTROL, PC_KEY, PHONE_KEY};
use ring::{aead, agreement, digest, hkdf, rand};
use std::time::{Duration, Instant};

const MAGIC: &[u8; 4] = b"QW02";
pub const SAMPLES: usize = 480;
pub const LOST: &str = "No verified audio or heartbeat for 1.8 s.";
const TIMEOUT: Duration = Duration::from_millis(1800);
type Frame<'a> = (&'a [u8], u32);

#[derive(Debug, PartialEq, Eq)]
enum Rejection {
    Malformed,
    Stale,
    Authentication,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct Rejected {
    pub malformed: u32,
    pub stale: u32,
    pub authentication: u32,
}

// Each audio packet is independently authenticated. A rejected packet is
// neither a frame nor a heartbeat, and cannot move the receive sequence.
pub struct AudioReceiver {
    last_verified: Instant,
    pub rejected: Rejected,
}
impl AudioReceiver {
    pub fn new(now: Instant) -> Self {
        Self {
            last_verified: now,
            rejected: Rejected::default(),
        }
    }

    pub fn remaining(&self, now: Instant) -> Result<Duration, &'static str> {
        let remaining = TIMEOUT.saturating_sub(now.saturating_duration_since(self.last_verified));
        if remaining.is_zero() {
            Err(LOST)
        } else {
            Ok(remaining)
        }
    }

    pub fn receive<'a>(
        &mut self,
        session: &mut Session,
        packet: &'a mut [u8],
        now: Instant,
    ) -> Result<Option<Frame<'a>>, &'static str> {
        self.remaining(now)?;
        let counter = match session.open(packet) {
            Ok(frame) => {
                self.last_verified = now;
                return Ok(Some(frame));
            }
            Err(Rejection::Malformed) => &mut self.rejected.malformed,
            Err(Rejection::Stale) => &mut self.rejected.stale,
            Err(Rejection::Authentication) => &mut self.rejected.authentication,
        };
        *counter = counter.saturating_add(1);
        Ok(None)
    }
}

pub struct Session {
    pub code: String,
    key: aead::LessSafeKey,
    control: aead::LessSafeKey,
    commands: u32,
    sequence: u32,
}

impl Session {
    pub fn pair(io: &mut impl Channel, hello: &[u8]) -> Result<Self, &'static str> {
        const BAD: &str = "Pairing failed. Reopen QuietWire on the phone.";
        if hello.len() != 36 || &hello[..4] != MAGIC {
            return Err(BAD);
        }
        let private = agreement::EphemeralPrivateKey::generate(
            &agreement::ECDH_P256,
            &rand::SystemRandom::new(),
        )
        .map_err(|_| BAD)?;
        let pc = private.compute_public_key().map_err(|_| BAD)?;
        io.send(PC_KEY, pc.as_ref())?;
        let deadline = Instant::now() + Duration::from_secs(3);
        let phone: [u8; 65] = loop {
            let Some(msg) = io.next(deadline.saturating_duration_since(Instant::now()))? else {
                return Err(BAD);
            };
            if msg.kind == PHONE_KEY {
                break msg.body.try_into().map_err(|_| BAD)?;
            }
            if Instant::now() >= deadline {
                return Err(BAD);
            }
        };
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

    pub fn command(&mut self, out: &mut impl Channel, command: u8) -> Result<(), &'static str> {
        if self.commands >= i32::MAX as u32 {
            return Err("Session expired.");
        }
        let mut nonce = [0u8; 12];
        nonce[8..].copy_from_slice(&self.commands.to_be_bytes());
        let mut packet = self.commands.to_be_bytes().to_vec();
        self.commands += 1;
        let mut data = [command];
        let tag = self
            .control
            .seal_in_place_separate_tag(
                aead::Nonce::assume_unique_for_key(nonce),
                aead::Aad::empty(),
                &mut data,
            )
            .map_err(|_| "Control error.")?;
        packet.extend(data);
        packet.extend(tag.as_ref());
        out.send(CONTROL, &packet)
    }

    fn open<'a>(&mut self, packet: &'a mut [u8]) -> Result<Frame<'a>, Rejection> {
        if !matches!(packet.len(), 21 | 264 | 268 | 981) {
            return Err(Rejection::Malformed);
        }
        let n = u32::from_be_bytes(packet[..4].try_into().unwrap());
        if n < self.sequence {
            return Err(Rejection::Stale);
        }
        if n >= i32::MAX as u32 {
            return Err(Rejection::Malformed);
        }
        let mut nonce = [0; 12];
        nonce[8..].copy_from_slice(&n.to_be_bytes());
        let data = self
            .key
            .open_in_place(
                aead::Nonce::assume_unique_for_key(nonce),
                aead::Aad::empty(),
                &mut packet[4..],
            )
            .map_err(|_| Rejection::Authentication)?;
        let gap = n - self.sequence;
        self.sequence = n + 1;
        Ok((data, gap))
    }
}
