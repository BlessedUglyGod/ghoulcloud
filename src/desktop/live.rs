//! A SoundCloud track while it plays. Pieces come one after another into memory, are decoded about
//! ten seconds ahead and forgotten. Nothing is written to disk.
use super::api;
use ghoulcloud::hls::Playlist;
use std::{
    collections::VecDeque,
    io::Read,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc, Arc,
    },
    thread,
    time::Duration,
};
use symphonia::core::{
    audio::SampleBuffer,
    codecs::{DecoderOptions, CODEC_TYPE_NULL},
    errors::Error,
    formats::FormatOptions,
    io::{MediaSourceStream, ReadOnlySource},
    meta::MetadataOptions,
    probe::Hint,
};

/// Decoded packets in store, 21 to 26 ms each.
const AHEAD: usize = 420;

/// The pieces as one endless file, fetched when the decoder gets there.
struct Tape {
    list: Arc<Playlist>,
    next: usize,
    bytes: VecDeque<u8>,
    broken: Arc<AtomicBool>,
}
impl Read for Tape {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        while self.bytes.is_empty() {
            let Some(p) = self.list.pieces.get(self.next) else {
                return Ok(0);
            };
            let mut got = Err(String::new());
            for wait in [0, 1, 3] {
                thread::sleep(Duration::from_secs(wait));
                got = api::media(&p.url, 8 * 1024 * 1024);
                if got.is_ok() {
                    break;
                }
            }
            match got {
                Ok(b) => self.bytes = b.into(),
                Err(e) => {
                    self.broken.store(true, Ordering::Release);
                    return Err(std::io::Error::other(e));
                }
            }
            self.next += 1;
        }
        self.bytes.read(buf)
    }
}

pub(super) struct Live {
    rx: mpsc::Receiver<Vec<f32>>,
    now: Vec<f32>,
    at: usize,
    channels: u16,
    rate: u32,
    starved: Arc<AtomicU64>,
    broken: Arc<AtomicBool>,
}
/// What the deck needs to know about a stream after the sink has swallowed it.
#[derive(Clone)]
pub(super) struct Pulse {
    starved: Arc<AtomicU64>,
    broken: Arc<AtomicBool>,
    per_second: f64,
}
impl Pulse {
    /// Silence that was put in while the network was late. It is not part of the track.
    pub(super) fn waited(&self) -> Duration {
        Duration::from_secs_f64(self.starved.load(Ordering::Relaxed) as f64 / self.per_second)
    }
    pub(super) fn broken(&self) -> bool {
        self.broken.load(Ordering::Acquire)
    }
}
impl Live {
    /// Returns when the first sound is decoded. Runs on a loader thread, never on the deck's own.
    pub(super) fn open(list: Arc<Playlist>, from: f32) -> Result<Self, String> {
        const BAD: &str = "SoundCloud sent an unknown stream";
        let (first, inside) = list.at(from);
        let broken = Arc::new(AtomicBool::new(false));
        let mut bytes = VecDeque::new();
        if let Some(init) = &list.init {
            bytes.extend(api::media(init, 1024 * 1024)?);
        }
        let mp4 = list.init.is_some();
        let tape = Tape {
            list,
            next: first,
            bytes,
            broken: broken.clone(),
        };
        let (tx, rx) = mpsc::sync_channel::<Vec<f32>>(AHEAD);
        let (told, format) = mpsc::channel::<Result<(u16, u32), String>>();
        let flag = broken.clone();
        thread::Builder::new()
            .name("stream".into())
            .spawn(move || {
                let mut hint = Hint::new();
                hint.with_extension(if mp4 { "m4a" } else { "mp3" });
                let source =
                    MediaSourceStream::new(Box::new(ReadOnlySource::new(tape)), Default::default());
                let opened = symphonia::default::get_probe().format(
                    &hint,
                    source,
                    &FormatOptions::default(),
                    &MetadataOptions::default(),
                );
                let fail = |e: &str| {
                    let _ = told.send(Err(if flag.load(Ordering::Acquire) {
                        "Could not reach SoundCloud".into()
                    } else {
                        e.to_owned()
                    }));
                };
                let Ok(opened) = opened else { return fail(BAD) };
                let mut format = opened.format;
                let Some((track, params)) = format
                    .tracks()
                    .iter()
                    .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
                    .map(|t| (t.id, t.codec_params.clone()))
                else {
                    return fail(BAD);
                };
                let Ok(mut decoder) =
                    symphonia::default::get_codecs().make(&params, &DecoderOptions::default())
                else {
                    return fail(BAD);
                };
                let mut skip: Option<usize> = None;
                let mut spoke = false;
                while let Ok(packet) = format.next_packet() {
                    if packet.track_id() != track {
                        continue;
                    }
                    let audio = match decoder.decode(&packet) {
                        Ok(a) if a.frames() > 0 => a,
                        Ok(_) | Err(Error::DecodeError(_)) => continue,
                        Err(_) => break,
                    };
                    let spec = *audio.spec();
                    let channels = spec.channels.count();
                    let mut b = SampleBuffer::<f32>::new(audio.capacity() as u64, spec);
                    b.copy_interleaved_ref(audio);
                    let left = skip.get_or_insert((inside * spec.rate as f32) as usize * channels);
                    let from = (*left).min(b.len());
                    *left -= from;
                    if from == b.len() {
                        continue;
                    }
                    if !spoke {
                        spoke = true;
                        let _ = told.send(Ok((channels as u16, spec.rate)));
                    }
                    // The deck let go of this stream: stop loading at once.
                    if tx.send(b.samples()[from..].to_vec()).is_err() {
                        return;
                    }
                }
                if !spoke {
                    fail(BAD);
                }
            })
            .map_err(|e| e.to_string())?;
        let (channels, rate) = format.recv().map_err(|_| BAD.to_string())??;
        Ok(Self {
            rx,
            now: vec![],
            at: 0,
            channels,
            rate,
            starved: Arc::default(),
            broken,
        })
    }
    pub(super) fn pulse(&self) -> Pulse {
        Pulse {
            starved: self.starved.clone(),
            broken: self.broken.clone(),
            per_second: self.rate as f64 * self.channels as f64,
        }
    }
}
impl Iterator for Live {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        // Called from the sound card's thread: it may never wait for the network.
        if self.at >= self.now.len() {
            match self.rx.try_recv() {
                Ok(v) => {
                    self.now = v;
                    self.at = 0;
                }
                Err(mpsc::TryRecvError::Empty) => {
                    self.starved.fetch_add(1, Ordering::Relaxed);
                    return Some(0.);
                }
                Err(mpsc::TryRecvError::Disconnected) => return None,
            }
        }
        self.at += 1;
        Some(self.now[self.at - 1])
    }
}
impl rodio::Source for Live {
    fn current_frame_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> u16 {
        self.channels
    }
    fn sample_rate(&self) -> u32 {
        self.rate
    }
    fn total_duration(&self) -> Option<Duration> {
        None
    }
}
/// Real pieces, decoded as fast as they come, never played: seconds of sound from two places.
pub(super) fn measure(list: Arc<Playlist>) -> Result<String, String> {
    let whole = list.length();
    let mut out = vec![];
    for from in [0., whole * 0.8] {
        let l = Live::open(list.clone(), from)?;
        let n: usize = l.rx.iter().map(|v| v.len()).sum();
        let got = n as f32 / l.rate as f32 / l.channels as f32;
        if (got - (whole - from)).abs() > 0.3 {
            return Err(format!(
                "from {from:.1} s: {got:.2} s of {:.2} s",
                whole - from
            ));
        }
        out.push(format!("{got:.1}"));
    }
    Ok(format!("{whole:.1} s, decoded {} s", out.join(" and ")))
}
