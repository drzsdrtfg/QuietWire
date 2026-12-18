#[path = "../src/codec.rs"]
mod codec;
#[path = "../src/framing.rs"]
mod framing;
#[path = "../src/protocol.rs"]
mod protocol;
use framing::*;
use std::{
    io::{BufRead, BufReader, Read, Write},
    process::{ChildStdin, ChildStdout, Command, Stdio},
    time::Duration,
};

struct Pipe(ChildStdin, BufReader<ChildStdout>, Decoder);
impl Channel for Pipe {
    fn send(&mut self, kind: u8, payload: &[u8]) -> Result<()> {
        self.0
            .write_all(&encode(kind, payload))
            .map_err(|_| "write")
    }
    fn next(&mut self, _wait: Duration) -> Result<Option<Message>> {
        let mut b = [0];
        while self.1.read_exact(&mut b).is_ok() {
            if let Some(msg) = self.2.push(b[0]) {
                return Ok(Some(msg));
            }
        }
        Err("EOF")
    }
}
#[test]
fn java_to_rust_usb_midi_with_loss_and_tampering() {
    std::fs::create_dir_all("target/peer").unwrap();
    assert!(Command::new("javac")
        .args([
            "-d",
            "target/peer",
            "android/src/Session.java",
            "android/src/Framing.java",
            "android/src/VoiceCodec.java",
            "tests/Peer.java"
        ])
        .status()
        .unwrap()
        .success());
    let mut child = Command::new("java")
        .args(["-cp", "target/peer", "app.quietwire.usb.Peer"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut pipe = Pipe(
        child.stdin.take().unwrap(),
        BufReader::new(child.stdout.take().unwrap()),
        Decoder::default(),
    );
    let hello = pipe.next(Duration::ZERO).unwrap().unwrap();
    assert_eq!(hello.kind, HELLO);
    let mut session = protocol::Session::pair(&mut pipe, &hello.body).unwrap();
    assert_eq!(
        session.code,
        BufReader::new(child.stderr.take().unwrap())
            .lines()
            .next()
            .unwrap()
            .unwrap()
    );
    for command in [1, 0, 1] {
        session.command(&mut pipe, command).unwrap();
    }
    let mut packet = || {
        let msg = pipe.next(Duration::ZERO).unwrap().unwrap();
        assert_eq!(msg.kind, AUDIO);
        msg.body
    };
    for state in [2, 0, 3] {
        let mut m = packet();
        let mut copy = m.clone();
        assert_eq!(session.open(&mut m).unwrap().0, [state]);
        assert!(session.open(&mut copy).is_err());
    }
    let mut noise = 0f64;
    let mut power = 0f64;
    for i in 0..200 {
        let mut a = packet();
        let mut b = packet();
        if i == 30 {
            continue;
        }
        let (pcm, gap) = session.open(&mut a).unwrap();
        assert_eq!(gap, if i == 31 { 2 } else { 0 });
        let original = codec::decode(pcm).unwrap();
        let mut tampered = b.clone();
        tampered[13] ^= 1;
        assert!(session.open(&mut tampered).is_err());
        let decoded = codec::decode(session.open(&mut b).unwrap().0).unwrap();
        for j in 0..protocol::SAMPLES {
            let x = i16::from_le_bytes(original.as_chunks::<2>().0[j]) as f64;
            let y = i16::from_le_bytes(decoded.as_chunks::<2>().0[j]) as f64;
            let expected = (((i * 480 + j) as f64 * std::f64::consts::TAU * 440. / 48000.).sin()
                * 14500.)
                .round();
            assert!((x - expected).abs() <= 1.);
            noise += (x - y).powi(2);
            power += x * x;
        }
    }
    assert!(10. * (power / noise).log10() > 30.);
    // Remove one entire authenticated packet, then recover its samples from
    // the next packet. The encoder must forget all prior data at mute.
    let mut previous = Vec::new();
    for i in 0..5 {
        let mut bytes = packet();
        if i == 2 {
            continue;
        }
        let (data, gap) = session.open(&mut bytes).unwrap();
        assert_eq!(gap, u32::from(i == 3));
        let [backup, current] = codec::blocks(data, gap, true).unwrap();
        let now = codec::decode(current.unwrap()).unwrap();
        let sample = |data: &[u8]| i16::from_le_bytes([data[380], data[381]]) as i32;
        assert!((sample(&now) - (3000 + i * 2000)).abs() < 12);
        if i == 3 {
            let recovered = codec::decode(backup.unwrap()).unwrap();
            assert!((sample(&recovered) - 7000).abs() < 12);
        } else {
            assert!(backup.is_none());
            if i == 1 {
                assert_eq!(previous, &data[124..]);
            } else {
                assert!(data[124..].iter().all(|v| *v == 0));
            }
        }
        previous = data[..124].to_vec();
    }
    session.command(&mut pipe, 2).unwrap();
    assert!(child.wait().unwrap().success());
}
#[test]
fn rejects_bad_commitment_and_old_client() {
    struct Dummy;
    impl Channel for Dummy {
        fn send(&mut self, _: u8, _: &[u8]) -> Result<()> {
            Ok(())
        }
        fn next(&mut self, _: Duration) -> Result<Option<Message>> {
            Ok(Some(Message {
                kind: PHONE_KEY,
                body: vec![0; 65],
            }))
        }
    }
    let mut test = [0; 36];
    for magic in [b"QW01", b"QW02"] {
        test[..4].copy_from_slice(magic);
        assert!(protocol::Session::pair(&mut Dummy, &test).is_err());
    }
}
