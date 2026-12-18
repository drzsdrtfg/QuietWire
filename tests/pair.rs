#[path = "../src/protocol.rs"]
mod protocol;
use std::{
    io::{BufRead, BufReader, Read, Write},
    process::{ChildStdin, ChildStdout, Command, Stdio},
};

struct Pipe(ChildStdin, ChildStdout);
impl Read for Pipe {
    fn read(&mut self, data: &mut [u8]) -> std::io::Result<usize> {
        self.1.read(data)
    }
}
impl Write for Pipe {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        self.0.write(data)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.0.flush()
    }
}

#[test]
fn java_to_rust() {
    std::fs::create_dir_all("target/peer").unwrap();
    assert!(Command::new("javac")
        .args([
            "-d",
            "target/peer",
            "android/src/Session.java",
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
    let mut pipe = Pipe(child.stdin.take().unwrap(), child.stdout.take().unwrap());
    let mut session = protocol::Session::pair(&mut pipe).unwrap();
    assert_eq!(
        session.code,
        BufReader::new(child.stderr.take().unwrap())
            .lines()
            .next()
            .unwrap()
            .unwrap()
    );
    for muted in [false, true, false] {
        session.command(&mut pipe, muted).unwrap();
    }
    let mut packet = [0u8; protocol::PACKET];
    for i in 0..128 {
        pipe.read_exact(&mut packet).unwrap();
        let mut copy = packet;
        if i == 127 {
            packet[1] ^= 1;
            assert!(session.open(&mut packet).is_err());
            assert!(session.open(&mut copy).is_err());
        } else {
            let frame = session.open(&mut packet).unwrap();
            assert_eq!(frame.len(), 961);
            for (j, b) in frame.iter().enumerate() {
                assert_eq!(*b, (i + j) as u8);
            }
        }
    }
    assert!(child.wait().unwrap().success());
}
