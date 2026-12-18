use std::{
    io::{Read, Write},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

#[test]
#[ignore = "put verified DeepFilter.dll next to the release executable first"]
fn strong_mode() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_quietwire"))
        .arg("--strong-worker")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut output = child.stdout.take().unwrap();
    let mut ready = [0; 4];
    output.read_exact(&mut ready).unwrap();
    assert_eq!(&ready, b"DFOK");
    let start = Instant::now();
    let mut seed = 0x45678u32;
    let mut direct = 0u64;
    let mut result = 0u64;
    for frame in 0..120u32 {
        let mut bytes = [0u8; 960];
        for pair in bytes.as_chunks_mut::<2>().0 {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let sample = (seed as i16) / 32;
            pair.copy_from_slice(&sample.to_le_bytes());
            if frame > 40 {
                direct += sample.unsigned_abs() as u64;
            }
        }
        child.stdin.as_mut().unwrap().write_all(&bytes).unwrap();
        output.read_exact(&mut bytes).unwrap();
        if frame > 40 {
            result += bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|b| i16::from_le_bytes(*b).unsigned_abs() as u64)
                .sum::<u64>();
        }
        std::thread::sleep(
            Duration::from_millis(10 * (frame + 1) as u64).saturating_sub(start.elapsed()),
        );
    }
    drop(child.stdin.take());
    assert!(child.wait().unwrap().success());
    assert!(result < direct / 2, "remaining {result} of {direct}");
}
