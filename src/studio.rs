//! Ceva DPDFNet2 HR runs locally while the Studio voice model is selected.
//! The pinned model has fixed shapes. The runtime never sees a path to a model.
use ort_sys::*;
use ring::digest::{digest, SHA256};
use rustfft::{num_complex::Complex32, FftPlanner};
use std::{
    ffi::CStr,
    fs::{self, OpenOptions},
    io::{self, Read, Write},
    os::windows::{ffi::OsStrExt, fs::OpenOptionsExt},
    ptr::{null, null_mut},
};
use windows_sys::Win32::System::LibraryLoader::*;
pub(crate) const MODEL: &[u8] = include_bytes!("../.build/studio/dpdfnet2_48khz_hr.onnx");
pub(crate) const RUNTIME: &[u8] =
    include_bytes!("../.build/studio/onnxruntime-win-x64-1.32.0/lib/onnxruntime.dll");
pub(crate) const NOTICES: &[u8] = include_bytes!("../.build/studio/StudioNotices.txt");
const MODEL_HASH: &str = "7f0575a5cec0ba4ffd8f8bd657e06d007e4ccdd955d76faab922b9d3291dc14b";
const DLL_HASH: &str = "348c3d29d6995eee37e3451825eaddb7ea7400be3afda6ca2286b12bc775f042";
const STATE: usize = 56436;
const BLOCK: usize = 480;
const N: usize = BLOCK * 2;

fn invalid() -> io::Error {
    io::ErrorKind::InvalidData.into()
}
fn verify(data: &[u8], expected: &str) -> io::Result<()> {
    let hash = digest(&SHA256, data)
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    if hash != expected {
        return Err(invalid());
    }
    Ok(())
}
fn install_once(path: &std::path::Path, bytes: &[u8]) -> io::Result<()> {
    if path.exists() {
        return Ok(());
    }
    // Avoid partially written files after a cancelled warm-up. Never replace
    // an existing DLL. The locked copy is verified again immediately before use.
    let temp = path.with_extension(format!("{}.tmp", std::process::id()));
    let mut f = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&temp)?;
    let result = f.write_all(bytes);
    drop(f);
    let result = result.and_then(|_| fs::hard_link(&temp, path));
    let _ = fs::remove_file(&temp);
    match result {
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Ok(()),
        r => r,
    }
}

fn runtime() -> io::Result<&'static OrtApi> {
    // Require the opt-out even when the child is invoked manually.
    if std::env::var("ORT_DISABLE_TELEMETRY").as_deref() != Ok("1") {
        return Err(invalid());
    }
    verify(MODEL, MODEL_HASH)?;
    let root = std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or_else(invalid)?);
    if !root.is_absolute() {
        return Err(invalid());
    }
    let dir = root.join("QuietWire").join("Studio-1.32.0");
    fs::create_dir_all(&dir)?;
    let path = dir.join("onnxruntime.dll");
    install_once(&dir.join("StudioNotices.txt"), NOTICES)?;
    install_once(&path, RUNTIME)?;
    let mut file = OpenOptions::new().read(true).share_mode(1).open(&path)?;
    if file.metadata()?.len() != RUNTIME.len() as u64 {
        return Err(invalid());
    }
    let mut buf = Vec::with_capacity(RUNTIME.len());
    file.read_to_end(&mut buf)?;
    verify(&buf, DLL_HASH)?;
    let wide: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
    // Only the pinned, absolute module and system dependencies. The module
    // remains loaded until this short-lived child process exits.
    unsafe {
        let dll = LoadLibraryExW(wide.as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
        if dll.is_null() {
            return Err(io::Error::last_os_error());
        }
        let symbol = GetProcAddress(dll, c"OrtGetApiBase".as_ptr().cast()).ok_or_else(invalid)?;
        let get: unsafe extern "system" fn() -> *const OrtApiBase = std::mem::transmute(symbol);
        let base = get().as_ref().ok_or_else(invalid)?;
        (base.GetApi)(ORT_API_VERSION).as_ref().ok_or_else(invalid)
    }
}

// One session per stream, used exclusively by the worker's main thread.
struct Engine {
    api: &'static OrtApi,
    env: *mut OrtEnv,
    options: *mut OrtSessionOptions,
    session: *mut OrtSession,
    memory: *mut OrtMemoryInfo,
    metadata: *mut OrtModelMetadata,
    values: [*mut OrtValue; 4],
    // The vectors' allocations never move or resize after tensor creation.
    data: [Vec<f32>; 4],
}
impl Drop for Engine {
    fn drop(&mut self) {
        unsafe {
            let a = self.api;
            for v in self.values {
                if !v.is_null() {
                    (a.ReleaseValue)(v)
                }
            }
            if !self.metadata.is_null() {
                (a.ReleaseModelMetadata)(self.metadata)
            }
            if !self.memory.is_null() {
                (a.ReleaseMemoryInfo)(self.memory)
            }
            if !self.session.is_null() {
                (a.ReleaseSession)(self.session)
            }
            if !self.options.is_null() {
                (a.ReleaseSessionOptions)(self.options)
            }
            if !self.env.is_null() {
                (a.ReleaseEnv)(self.env)
            }
        }
    }
}
fn check(api: &OrtApi, status: OrtStatusPtr) -> io::Result<()> {
    if status.0.is_null() {
        return Ok(());
    }
    unsafe {
        (api.ReleaseStatus)(status.0);
    }
    Err(invalid())
}

impl Engine {
    fn new() -> io::Result<Self> {
        let a = runtime()?;
        let mut engine = Self {
            api: a,
            env: null_mut(),
            options: null_mut(),
            session: null_mut(),
            memory: null_mut(),
            metadata: null_mut(),
            values: [null_mut(); 4],
            data: [
                vec![0.; 962],
                vec![0.; STATE],
                vec![0.; 962],
                vec![0.; STATE],
            ],
        };
        unsafe {
            check(
                a,
                (a.CreateEnv)(
                    OrtLoggingLevel::ORT_LOGGING_LEVEL_ERROR,
                    c"QuietWire".as_ptr(),
                    &mut engine.env,
                ),
            )?;
            check(a, (a.DisableTelemetryEvents)(engine.env))?;
            check(a, (a.CreateSessionOptions)(&mut engine.options))?;
            check(a, (a.SetIntraOpNumThreads)(engine.options, 1))?;
            check(a, (a.SetInterOpNumThreads)(engine.options, 1))?;
            check(
                a,
                (a.CreateSessionFromArray)(
                    engine.env,
                    MODEL.as_ptr().cast(),
                    MODEL.len(),
                    engine.options,
                    &mut engine.session,
                ),
            )?;
            check(
                a,
                (a.CreateCpuMemoryInfo)(
                    OrtAllocatorType::OrtArenaAllocator,
                    OrtMemType::OrtMemTypeDefault,
                    &mut engine.memory,
                ),
            )?;
            check(
                a,
                (a.SessionGetModelMetadata)(engine.session, &mut engine.metadata),
            )?;
            engine.init_norms()?;
            for i in 0..4 {
                let shape: &[i64] = if i % 2 == 0 {
                    &[1, 1, 481, 2]
                } else {
                    &[STATE as i64]
                };
                let data = engine.data[i].as_mut_slice();
                check(
                    a,
                    (a.CreateTensorWithDataAsOrtValue)(
                        engine.memory,
                        data.as_mut_ptr().cast(),
                        size_of_val(data),
                        shape.as_ptr(),
                        shape.len(),
                        ONNXTensorElementDataType::ONNX_TENSOR_ELEMENT_DATA_TYPE_FLOAT,
                        &mut engine.values[i],
                    ),
                )?;
            }
        }
        Ok(engine)
    }
    unsafe fn init_norms(&mut self) -> io::Result<()> {
        let a = self.api;
        let mut alloc = null_mut();
        check(a, (a.GetAllocatorWithDefaultOptions)(&mut alloc))?;
        for (key, range) in [(c"erb_norm_init", 0..481), (c"spec_norm_init", 481..577)] {
            let mut raw = null_mut();
            check(
                a,
                (a.ModelMetadataLookupCustomMetadataMap)(
                    self.metadata,
                    alloc,
                    key.as_ptr(),
                    &mut raw,
                ),
            )?;
            if raw.is_null() {
                return Err(invalid());
            }
            let text = CStr::from_ptr(raw).to_owned();
            check(a, (a.AllocatorFree)(alloc, raw.cast()))?;
            let values = text
                .to_str()
                .map_err(|_| invalid())?
                .split(',')
                .map(str::parse::<f32>)
                .collect::<Result<Vec<_>, _>>()
                .map_err(|_| invalid())?;
            if values.len() != range.len() || !values.iter().all(|n| n.is_finite()) {
                return Err(invalid());
            }
            self.data[1][range].copy_from_slice(&values);
        }
        Ok(())
    }
    fn infer(&mut self, fft: &mut [Complex32; N]) -> io::Result<()> {
        for (dst, x) in self.data[0]
            .as_chunks_mut::<2>()
            .0
            .iter_mut()
            .zip(fft.iter())
        {
            *dst = [x.re, x.im];
        }
        let inputs = [self.values[0].cast_const(), self.values[1].cast_const()];
        let names = [c"spec".as_ptr(), c"state_in".as_ptr()];
        let outputs = [c"spec_e".as_ptr(), c"state_out".as_ptr()];
        unsafe {
            check(
                self.api,
                (self.api.Run)(
                    self.session,
                    null(),
                    names.as_ptr(),
                    inputs.as_ptr(),
                    2,
                    outputs.as_ptr(),
                    2,
                    self.values[2..].as_mut_ptr(),
                ),
            )?;
        }
        // Swap the handles, not the allocations. Each output is the next RNN input.
        self.values.swap(1, 3);
        for (x, pair) in fft.iter_mut().zip(self.data[2].as_chunks::<2>().0) {
            *x = Complex32::new(pair[0], pair[1]);
        }
        for i in 1..BLOCK {
            fft[N - i] = fft[i].conj();
        }
        Ok(())
    }
}

pub fn worker() -> io::Result<()> {
    let mut engine = Engine::new()?;
    let mut planner = FftPlanner::<f32>::new();
    let forward = planner.plan_fft_forward(N);
    let inverse = planner.plan_fft_inverse(N);
    let mut scratch = vec![
        Complex32::default();
        forward
            .get_inplace_scratch_len()
            .max(inverse.get_inplace_scratch_len())
    ];
    let mut fft = [Complex32::default(); N];
    let window: [f32; N] = std::array::from_fn(|i| {
        let phase = std::f32::consts::PI * (i as f32 + 0.5) / N as f32;
        (std::f32::consts::FRAC_PI_2 * phase.sin().powi(2)).sin()
    });
    let mut past = [0.0; BLOCK];
    let mut overlap = [0.0; BLOCK];
    let mut bytes = [0u8; 960];
    let mut input = io::stdin().lock();
    let mut output = io::stdout().lock();
    output.write_all(b"DFOK")?;
    output.flush()?;
    while input.read_exact(&mut bytes).is_ok() {
        for (i, pair) in bytes.as_chunks::<2>().0.iter().enumerate() {
            let x = i16::from_le_bytes(*pair) as f32 / 32768.;
            fft[i] = Complex32::new(past[i] * window[i], 0.);
            fft[i + BLOCK] = Complex32::new(x * window[i + BLOCK], 0.);
            past[i] = x;
        }
        forward.process_with_scratch(&mut fft, &mut scratch);
        engine.infer(&mut fft)?;
        inverse.process_with_scratch(&mut fft, &mut scratch);
        for (i, pair) in bytes.as_chunks_mut::<2>().0.iter_mut().enumerate() {
            let y = overlap[i] + fft[i].re * window[i] / N as f32;
            overlap[i] = fft[i + BLOCK].re * window[i + BLOCK] / N as f32;
            if !y.is_finite() {
                return Err(invalid());
            }
            *pair = ((y * 32768.).round() as i16).to_le_bytes();
        }
        output.write_all(&bytes)?;
        output.flush()?;
    }
    Ok(())
}
