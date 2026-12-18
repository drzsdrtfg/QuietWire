#![cfg(feature = "studio")]
use std::{
    io::{Read, Write},
    process::{Command, Stdio},
};
fn worker() -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_quietwire"));
    cmd.arg("--studio-worker").env("ORT_DISABLE_TELEMETRY", "1");
    cmd
}
#[test]
fn rejects_missing_opt_out_and_invalid_runtime() {
    assert!(!worker()
        .env_remove("ORT_DISABLE_TELEMETRY")
        .stdin(Stdio::null())
        .status()
        .unwrap()
        .success());
    let base = std::env::current_dir()
        .unwrap()
        .join("target")
        .join("studio-invalid")
        .join(std::process::id().to_string());
    let dir = base.join("QuietWire").join("Studio-1.32.0");
    std::fs::create_dir_all(&dir).unwrap();
    let dll = dir.join("onnxruntime.dll");
    std::fs::write(&dll, b"bad").unwrap();
    assert!(!worker()
        .env("LOCALAPPDATA", &base)
        .stdin(Stdio::null())
        .status()
        .unwrap()
        .success());
    assert_eq!(std::fs::read(dll).unwrap(), b"bad");
}
#[test]
fn model_suppresses_stationary_noise() {
    let mut child = worker()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut pipe = child.stdout.take().unwrap();
    let mut hello = [0; 4];
    pipe.read_exact(&mut hello).unwrap();
    assert_eq!(&hello, b"DFOK");
    let (mut before, mut after, mut seed) = (0u64, 0u64, 6531u32);
    for n in 0..180 {
        let mut frame = [0u8; 960];
        for pair in frame.as_chunks_mut::<2>().0 {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let x = (seed as i16) / 40;
            pair.copy_from_slice(&x.to_le_bytes());
            if n > 60 {
                before += x.unsigned_abs() as u64;
            }
        }
        child.stdin.as_mut().unwrap().write_all(&frame).unwrap();
        pipe.read_exact(&mut frame).unwrap();
        if n > 60 {
            after += frame
                .as_chunks::<2>()
                .0
                .iter()
                .map(|p| i16::from_le_bytes(*p).unsigned_abs() as u64)
                .sum::<u64>();
        }
    }
    drop(child.stdin.take());
    assert!(child.wait().unwrap().success());
    assert!(after < before / 2, "remaining {after} of {before}");
}
