use std::{
    collections::VecDeque,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use rustfft::{FftPlanner, num_complex::Complex};

#[derive(Clone, Debug, Default)]
pub struct AudioSnapshot {
    pub bands: [f32; 3],
    pub beat: bool,
}

pub struct Analyzer {
    planner: FftPlanner<f32>,
    spectrum: Vec<Complex<f32>>,
    scratch: Vec<Complex<f32>>,
    window: Vec<f32>,
    sample_rate: u32,
    previous_bass: f32,
    flux: VecDeque<f32>,
    peaks: [f32; 3],
    last_beat: f64,
}

impl Analyzer {
    pub fn new(sample_rate: u32) -> Self {
        Self {
            planner: FftPlanner::new(),
            spectrum: vec![],
            scratch: vec![],
            window: vec![],
            sample_rate,
            previous_bass: 0.0,
            flux: VecDeque::with_capacity(40),
            peaks: [0.02; 3],
            last_beat: f64::NEG_INFINITY,
        }
    }

    pub fn analyze(&mut self, samples: &[f32], now: f64) -> AudioSnapshot {
        if samples.len() < 64 || samples.iter().any(|sample| !sample.is_finite()) {
            return AudioSnapshot::default();
        }
        let mean = samples.iter().sum::<f32>() / samples.len() as f32;
        let rms = (samples
            .iter()
            .map(|sample| (sample - mean).powi(2))
            .sum::<f32>()
            / samples.len() as f32)
            .sqrt();
        if rms < 0.001 {
            self.previous_bass = 0.0;
            self.push_flux(0.0);
            return AudioSnapshot::default();
        }
        let n = samples.len();
        let fft = self.planner.plan_fft_forward(n);
        if self.window.len() != n {
            self.window = (0..n)
                .map(|i| {
                    (std::f32::consts::PI * i as f32 / (n - 1) as f32)
                        .sin()
                        .powi(2)
                        * 4.0
                        / (n - 1) as f32
                })
                .collect();
            self.spectrum.resize(n, Complex::default());
            self.scratch
                .resize(fft.get_inplace_scratch_len(), Complex::default());
        }
        let spectrum = &mut self.spectrum;
        for (i, x) in samples.iter().enumerate() {
            spectrum[i] = Complex::new((x - mean) * self.window[i], 0.0);
        }
        fft.process_with_scratch(spectrum, &mut self.scratch);
        let energy = |low: f32, high: f32| {
            spectrum
                .iter()
                .enumerate()
                .filter_map(|(index, sample)| {
                    let hz = index as f32 * self.sample_rate as f32 / spectrum.len() as f32;
                    (hz >= low && hz < high).then_some(sample.norm_sqr())
                })
                .sum::<f32>()
                .sqrt()
        };
        let raw = [
            energy(20.0, 250.0),
            energy(250.0, 2500.0),
            energy(2500.0, 12000.0),
        ];
        for (peak, &value) in self.peaks.iter_mut().zip(raw.iter()) {
            *peak = value.max((*peak * 0.985).max(0.02));
        }
        let bands = std::array::from_fn(|index| (raw[index] / self.peaks[index]).min(1.0));
        let flux = (bands[0] - self.previous_bass).max(0.0);
        self.previous_bass = bands[0];
        let average = self.flux.iter().sum::<f32>() / self.flux.len().max(1) as f32;
        let standard_deviation = (self
            .flux
            .iter()
            .map(|value| (value - average).powi(2))
            .sum::<f32>()
            / self.flux.len().max(1) as f32)
            .sqrt();
        let beat = flux > (average + 1.5 * standard_deviation).clamp(0.08, 0.8)
            && now - self.last_beat >= 0.2;
        if beat {
            self.last_beat = now;
        }
        self.push_flux(flux);
        AudioSnapshot { bands, beat }
    }

    fn push_flux(&mut self, value: f32) {
        if self.flux.len() == 40 {
            self.flux.pop_front();
        }
        self.flux.push_back(value);
    }
}

#[derive(Clone, Debug)]
pub struct AudioStatus {
    pub text: String,
    pub updated: Instant,
}

/// WASAPI-only playback loopback. The capture worker never opens a microphone.
pub struct Loopback {
    latest: Arc<Mutex<Option<(Instant, AudioSnapshot)>>>,
    status: Arc<Mutex<AudioStatus>>,
    stop: Arc<AtomicBool>,
    worker: Option<thread::JoinHandle<()>>,
}

impl Loopback {
    pub fn start() -> Self {
        let latest = Arc::new(Mutex::new(None));
        let status = Arc::new(Mutex::new(AudioStatus {
            text: "Starting WASAPI loopback".into(),
            updated: Instant::now(),
        }));
        let stop = Arc::new(AtomicBool::new(false));
        let worker = {
            let latest = latest.clone();
            let status = status.clone();
            let stop = stop.clone();
            thread::Builder::new()
                .name("WASAPI loopback".into())
                .spawn(move || capture_loop(latest, status, stop))
                .expect("could not start audio worker")
        };
        Self {
            latest,
            status,
            stop,
            worker: Some(worker),
        }
    }
    pub fn snapshot(&self) -> Option<AudioSnapshot> {
        let mut slot = self.latest.lock().ok()?;
        let (when, data) = slot.as_mut()?;
        let result = (when.elapsed() < Duration::from_millis(300)).then_some(data.clone());
        data.beat = false;
        result
    }
    pub fn status(&self) -> String {
        self.status
            .lock()
            .map(|status| status.text.clone())
            .unwrap_or_else(|_| "Audio unavailable".into())
    }
}

impl Drop for Loopback {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            worker.thread().unpark();
            let _ = worker.join();
        }
    }
}

#[cfg(windows)]
fn capture_loop(
    latest: Arc<Mutex<Option<(Instant, AudioSnapshot)>>>,
    status: Arc<Mutex<AudioStatus>>,
    stop: Arc<AtomicBool>,
) {
    use std::collections::VecDeque;
    use wasapi::{AudioClient, Direction, SampleType, StreamMode, WaveFormat};
    if let Err(err) = wasapi::initialize_mta().ok() {
        status.lock().unwrap().text = err.to_string();
        return;
    }
    let epoch = Instant::now();
    while !stop.load(Ordering::Acquire) {
        let result: Result<(), String> = (|| {
            // The default render client follows Windows default-output changes.
            let mut client = AudioClient::new_default_device_client(Direction::Render)
                .map_err(|error| error.to_string())?;
            let format = WaveFormat::new(32, 32, SampleType::Float, 48_000, 2, None);
            client
                .initialize_client(
                    &format,
                    Direction::Capture,
                    StreamMode::EventsShared {
                        autoconvert: true,
                        buffer_duration_hns: 200_000,
                    },
                    None,
                )
                .map_err(|error| error.to_string())?;
            let event = client
                .set_get_eventhandle()
                .map_err(|error| error.to_string())?;
            let capture = client
                .get_audiocaptureclient()
                .map_err(|error| error.to_string())?;
            client.start_stream().map_err(|error| error.to_string())?;
            *status.lock().expect("audio status lock poisoned") = AudioStatus {
                text: "Listening to default playback device".into(),
                updated: Instant::now(),
            };
            let mut bytes = VecDeque::with_capacity(32_768);
            let mut analyzer = Analyzer::new(48_000);
            while !stop.load(Ordering::Acquire) {
                let _ = event.wait_for_event(50);
                while capture
                    .get_next_packet_size()
                    .map_err(|error| error.to_string())?
                    .unwrap_or(0)
                    > 0
                    && bytes.len() < 65536
                {
                    capture
                        .read_from_device_to_deque(&mut bytes)
                        .map_err(|error| error.to_string())?;
                }
                while bytes.len() >= 2048 * 8 {
                    let frame: [f32; 2048] = std::array::from_fn(|_| {
                        let left = f32::from_le_bytes([
                            bytes.pop_front().unwrap(),
                            bytes.pop_front().unwrap(),
                            bytes.pop_front().unwrap(),
                            bytes.pop_front().unwrap(),
                        ]);
                        let right = f32::from_le_bytes([
                            bytes.pop_front().unwrap(),
                            bytes.pop_front().unwrap(),
                            bytes.pop_front().unwrap(),
                            bytes.pop_front().unwrap(),
                        ]);
                        (left + right) / 2.0
                    });
                    let mut snapshot = analyzer.analyze(&frame, epoch.elapsed().as_secs_f64());
                    let mut slot = latest.lock().unwrap();
                    if let Some((when, old)) = slot.as_ref() {
                        snapshot.beat |= old.beat && when.elapsed() < Duration::from_millis(150);
                    }
                    *slot = Some((Instant::now(), snapshot));
                }
            }
            let _ = client.stop_stream();
            Ok(())
        })();
        if let Err(error) = result {
            *latest.lock().expect("audio latest lock poisoned") = None;
            *status.lock().expect("audio status lock poisoned") = AudioStatus {
                text: format!("Audio unavailable; retrying: {error}"),
                updated: Instant::now(),
            };
            thread::park_timeout(Duration::from_secs(1));
        }
    }
    unsafe {
        wasapi::deinitialize();
    }
}

#[cfg(not(windows))]
fn capture_loop(
    _: Arc<Mutex<Option<(Instant, AudioSnapshot)>>>,
    status: Arc<Mutex<AudioStatus>>,
    stop: Arc<AtomicBool>,
) {
    *status.lock().expect("audio status lock poisoned") = AudioStatus {
        text: "WASAPI is available only on Windows".into(),
        updated: Instant::now(),
    };
    while !stop.load(Ordering::Acquire) {
        thread::sleep(Duration::from_millis(100));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn separates_three_frequency_bands() {
        for (frequency, target) in [(100.0, 0), (1_000.0, 1), (6_000.0, 2)] {
            let samples: Vec<_> = (0..2048)
                .map(|index| (std::f32::consts::TAU * frequency * index as f32 / 48_000.0).sin())
                .collect();
            let snapshot = Analyzer::new(48_000).analyze(&samples, 0.0);
            assert_eq!(
                snapshot
                    .bands
                    .iter()
                    .enumerate()
                    .max_by(|a, b| a.1.total_cmp(b.1))
                    .unwrap()
                    .0,
                target
            );
        }
    }
    #[test]
    fn rejects_silence_and_invalid_samples() {
        assert_eq!(
            Analyzer::new(48_000).analyze(&[0.0; 128], 0.0).bands,
            [0.0; 3]
        );
        assert_eq!(
            Analyzer::new(48_000).analyze(&[f32::NAN; 128], 0.0).bands,
            [0.0; 3]
        );
    }
}
