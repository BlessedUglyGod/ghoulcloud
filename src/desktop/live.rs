//! A SoundCloud track while it plays. Pieces come one after another into memory, are decoded about
//! ten seconds ahead and forgotten. Nothing is written to disk.
use super::api;
use ghoulcloud::hls::Playlist;
use std::{
    collections::VecDeque,
    io::Read,
    sync::{
        atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering},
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
/// So many are there before the first one sounds: a slow network is not heard right after a start.
const FIRST: usize = 40;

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
    /// Four frames in a row, the sound is between the second and the third, `part` of the way.
    near: [Frame; 4],
    part: f64,
    /// How many of them were there at the start, and how many came after the end.
    ahead: u8,
    ended: u8,
    /// The frame that goes out, and how many of its samples are left.
    frame: Frame,
    out: usize,
    gained: f64,
    told: Arc<Drift>,
    starved: Arc<AtomicU64>,
    broken: Arc<AtomicBool>,
}
const WIDEST: usize = 8;
type Frame = [f32; WIDEST];
/// Asked for: how much faster or slower, in millionths. Done: frames gained that way, as f64 bits.
#[derive(Default)]
struct Drift {
    want: AtomicI32,
    done: AtomicU64,
}
/// What the deck needs to know about a stream after the sink has swallowed it.
#[derive(Clone)]
pub(super) struct Pulse {
    starved: Arc<AtomicU64>,
    broken: Arc<AtomicBool>,
    per_second: f64,
    rate: f64,
    drift: Arc<Drift>,
}
impl Pulse {
    /// A little faster or slower, to meet the others without a gap. One per cent is not heard.
    pub(super) fn nudge(&self, millionths: i32) {
        self.drift.want.store(millionths, Ordering::Relaxed);
    }
    /// Seconds of the track that went by on top of the time that passed.
    pub(super) fn gained(&self) -> f64 {
        f64::from_bits(self.drift.done.load(Ordering::Relaxed)) / self.rate
    }
    /// Silence that was put in while the network was late. It is not part of the track.
    pub(super) fn waited(&self) -> Duration {
        Duration::from_secs_f64(self.starved.load(Ordering::Relaxed) as f64 / self.per_second)
    }
    pub(super) fn broken(&self) -> bool {
        self.broken.load(Ordering::Acquire)
    }
}
impl Live {
    /// Returns when the first second is decoded. Runs on a loader thread, never on the deck's own.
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
                let mut spoke = 0;
                let mut known = (0, 0);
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
                    known = (channels as u16, spec.rate);
                    // The deck let go of this stream: stop loading at once.
                    if tx.send(b.samples()[from..].to_vec()).is_err() {
                        return;
                    }
                    spoke += 1;
                    if spoke == FIRST {
                        let _ = told.send(Ok(known));
                    }
                }
                if spoke == 0 {
                    fail(BAD);
                } else if spoke < FIRST {
                    let _ = told.send(Ok(known));
                }
            })
            .map_err(|e| e.to_string())?;
        let (channels, rate) = format.recv().map_err(|_| BAD.to_string())??;
        if channels == 0 || channels as usize > WIDEST {
            return Err(BAD.into());
        }
        Ok(Self::of(rx, channels, rate, broken))
    }
    fn of(rx: mpsc::Receiver<Vec<f32>>, channels: u16, rate: u32, broken: Arc<AtomicBool>) -> Self {
        Self {
            rx,
            now: vec![],
            at: 0,
            channels,
            rate,
            near: [[0.; WIDEST]; 4],
            part: 0.,
            ahead: 0,
            ended: 0,
            frame: [0.; WIDEST],
            out: 0,
            gained: 0.,
            told: Arc::default(),
            starved: Arc::default(),
            broken,
        }
    }
    pub(super) fn pulse(&self) -> Pulse {
        Pulse {
            starved: self.starved.clone(),
            broken: self.broken.clone(),
            per_second: self.rate as f64 * self.channels as f64,
            rate: self.rate as f64,
            drift: self.told.clone(),
        }
    }
}
enum Next {
    Frame(Frame),
    Late,
    End,
}
impl Live {
    fn fetch(&mut self) -> Next {
        let n = self.channels as usize;
        while self.at + n > self.now.len() {
            match self.rx.try_recv() {
                Ok(v) => (self.now, self.at) = (v, 0),
                Err(mpsc::TryRecvError::Empty) => return Next::Late,
                Err(mpsc::TryRecvError::Disconnected) => return Next::End,
            }
        }
        let mut f = [0.; WIDEST];
        f[..n].copy_from_slice(&self.now[self.at..self.at + n]);
        self.at += n;
        Next::Frame(f)
    }
    /// One frame further in the track. False: it is not there yet, nothing has changed.
    fn step(&mut self) -> bool {
        let next = match self.fetch() {
            Next::Frame(f) => f,
            Next::Late => return false,
            Next::End => {
                self.ended += 1;
                [0.; WIDEST]
            }
        };
        self.near.rotate_left(1);
        self.near[3] = next;
        true
    }
    /// What sounds next. None: the track is over. False: silence, the network is late.
    fn sound(&mut self) -> Option<bool> {
        while self.ahead < 3 {
            if !self.step() {
                return Some(false);
            }
            self.ahead += 1;
        }
        while self.part >= 1. {
            if !self.step() {
                return Some(false);
            }
            self.part -= 1.;
        }
        if self.ended >= 3 {
            return None;
        }
        self.frame = self.near[1];
        if self.part > 0. {
            let t = self.part as f32;
            let [a, b, c, d] = self.near;
            for i in 0..self.channels as usize {
                // Catmull-Rom through four samples.
                let (a, b, c, d) = (a[i], b[i], c[i], d[i]);
                let cube = -0.5 * a + 1.5 * b - 1.5 * c + 0.5 * d;
                let square = a - 2.5 * b + 2. * c - 0.5 * d;
                self.frame[i] = ((cube * t + square) * t + 0.5 * (c - a)) * t + b;
            }
        }
        let want = self.told.want.load(Ordering::Relaxed) as f64 / 1e6;
        let next = if want == 0. && self.part > 0. {
            // Back to whole frames: from there on every sample is the original one.
            if self.part > 0.999 {
                2.
            } else {
                self.part + 1.001
            }
        } else {
            self.part + 1. + want
        };
        self.gained += next - self.part - 1.;
        self.part = next;
        let done = self.gained.to_bits();
        self.told.done.store(done, Ordering::Relaxed);
        Some(true)
    }
}
impl Iterator for Live {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        // Called from the sound card's thread: it may never wait for the network.
        let n = self.channels as usize;
        if self.out == 0 {
            if !self.sound()? {
                self.starved.fetch_add(n as u64, Ordering::Relaxed);
                self.frame = [0.; WIDEST];
            }
            self.out = n;
        }
        self.out -= 1;
        Some(self.frame[n - 1 - self.out])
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
/// The whole track in memory as one quiet channel, to find its beats. Nobody hears it or keeps it.
pub(super) fn whole(list: Arc<Playlist>) -> Result<(Vec<f32>, u32), String> {
    let seconds = list.length();
    let l = Live::open(list, 0.)?;
    let n = l.channels as usize;
    let by = (l.rate as f32 / 22_050.).round().max(1.) as usize;
    let (mut out, mut left) = (vec![], vec![]);
    for v in l.rx.iter() {
        left.extend(v);
        let full = left.len() / (n * by) * n * by;
        let part = left.drain(..full).collect::<Vec<f32>>();
        out.extend(
            part.chunks(n * by)
                .map(|c| c.iter().sum::<f32>() / c.len() as f32),
        );
    }
    let rate = l.rate / by as u32;
    if l.broken.load(Ordering::Acquire) || (out.len() as f32) < (seconds - 2.) * rate as f32 {
        return Err("Could not reach SoundCloud".into());
    }
    Ok((out, rate))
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

#[cfg(test)]
mod tests {
    use super::*;
    fn live(frames: usize) -> (Live, Vec<f32>) {
        let (tx, rx) = mpsc::sync_channel(9);
        let v: Vec<f32> = (0..frames * 2).map(|i| (i as f32 * 0.01).sin()).collect();
        for part in v.chunks(1000) {
            tx.send(part.to_vec()).unwrap();
        }
        (Live::of(rx, 2, 1000, Arc::default()), v)
    }
    #[test]
    fn untouched_sound_is_the_original() {
        let (l, v) = live(4000);
        assert_eq!(l.collect::<Vec<_>>(), v);
    }
    #[test]
    fn a_nudge_gains_what_it_says_and_goes_back_to_whole_frames() {
        let (mut l, _) = live(4000);
        let p = l.pulse();
        p.nudge(20_000);
        l.by_ref().take(2000).for_each(drop);
        assert!((p.gained() - 0.02).abs() < 0.001, "{}", p.gained());
        p.nudge(-20_000);
        l.by_ref().take(4000).for_each(drop);
        assert!((p.gained() + 0.02).abs() < 0.001, "{}", p.gained());
        p.nudge(0);
        l.by_ref().take(2100).for_each(drop);
        assert_eq!(l.part, 1., "whole again");
    }
    #[test]
    fn silence_does_not_move_the_track() {
        let (tx, rx) = mpsc::sync_channel(9);
        let mut l = Live::of(rx, 2, 1000, Arc::default());
        assert_eq!(l.by_ref().take(10).sum::<f32>(), 0.);
        assert_eq!(l.pulse().waited(), Duration::from_millis(5));
        tx.send((1..=8).map(|v| v as f32).collect()).unwrap();
        drop(tx);
        assert_eq!(
            l.collect::<Vec<_>>(),
            (1..=8).map(|v| v as f32).collect::<Vec<_>>()
        );
    }
}
