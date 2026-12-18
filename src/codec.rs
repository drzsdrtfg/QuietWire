const STEP: [i32; 89] = [
    7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 21, 23, 25, 28, 31, 34, 37, 41, 45, 50, 55, 60, 66,
    73, 80, 88, 97, 107, 118, 130, 143, 157, 173, 190, 209, 230, 253, 279, 307, 337, 371, 408, 449,
    494, 544, 598, 658, 724, 796, 876, 963, 1060, 1166, 1282, 1411, 1552, 1707, 1878, 2066, 2272,
    2499, 2749, 3024, 3327, 3660, 4026, 4428, 4871, 5358, 5894, 6484, 7132, 7845, 8630, 9493,
    10442, 11487, 12635, 13899, 15289, 16818, 18500, 20350, 22385, 24623, 27086, 29794, 32767,
];
const CHANGE: [i32; 8] = [-1, -1, -1, -1, 2, 4, 6, 8];

pub fn decode(frame: &[u8]) -> Result<[u8; 960], &'static str> {
    if frame.len() == 961 && frame[0] == 4 {
        return Ok(frame[1..].try_into().unwrap());
    }
    let protected = frame.len() == 124 && frame[0] == 5;
    if !(protected || (frame.len() == 244 && frame[0] == 1)) || frame[3] > 88 {
        return Err("Invalid voice block.");
    }
    let mut level = i16::from_le_bytes([frame[1], frame[2]]) as i32;
    let mut idx = frame[3] as i32;
    let mut audio = [0; 960];
    audio[..2].copy_from_slice(&frame[1..3]);
    let size = if protected { 480 } else { 960 };
    for (i, sample) in audio[2..size].as_chunks_mut::<2>().0.iter_mut().enumerate() {
        let n = (frame[4 + i / 2] >> ((i % 2) * 4)) & 15;
        let step = STEP[idx as usize];
        let mut diff = step >> 3;
        for bit in 0..3 {
            if n & (4 >> bit) != 0 {
                diff += step >> bit;
            }
        }
        level = (level + if n & 8 == 0 { diff } else { -diff }).clamp(-32768, 32767);
        idx = (idx + CHANGE[(n & 7) as usize]).clamp(0, 88);
        *sample = (level as i16).to_le_bytes();
    }
    if protected {
        let sample =
            |data: &[u8], i: usize| i16::from_le_bytes([data[i * 2], data[i * 2 + 1]]) as i32;
        for i in (0..240).rev() {
            let a = sample(&audio, i);
            let b = sample(&audio, (i + 1).min(239));
            audio[i * 4..i * 4 + 2].copy_from_slice(&(a as i16).to_le_bytes());
            audio[i * 4 + 2..i * 4 + 4].copy_from_slice(&(((a + b) / 2) as i16).to_le_bytes());
        }
    }
    Ok(audio)
}
// The backup is inside the authenticated frame. Never replay it across a mute.
pub fn blocks(
    frame: &[u8],
    gap: u32,
    continuous: bool,
) -> Result<[Option<&[u8]>; 2], &'static str> {
    if frame.len() == 248 && frame[0] == 5 {
        let (now, prev) = frame.split_at(124);
        if !matches!(prev[0], 0 | 5) {
            return Err("Invalid recovery frame.");
        }
        let recover = continuous && gap > 0 && prev[0] == 5;
        Ok([recover.then_some(prev), Some(now)])
    } else {
        Ok([None, Some(frame)])
    }
}
#[test]
fn no_recovery_across_mute() {
    let mut f = [0u8; 248];
    f[0] = 5;
    f[124] = 5;
    assert!(blocks(&f, 1, false).unwrap()[0].is_none());
    assert!(blocks(&f, 0, true).unwrap()[0].is_none());
    assert!(blocks(&f, 1, true).unwrap()[0].is_some());
    f[124] = 0;
    assert!(blocks(&f, 1, true).unwrap()[0].is_none());
}
#[test]
fn rejects_malformed_audio() {
    assert!(decode(&[]).is_err());
    let mut frame = [1; 244];
    frame[3] = 89;
    assert!(decode(&frame).is_err());
    assert!(decode(&[2; 961]).is_err());
}
