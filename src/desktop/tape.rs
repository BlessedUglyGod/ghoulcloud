//! One decoder for every supported format, with working seek and a known length.
//! The previous decoder could not seek FLAC and did not know the length of some MP3 files.
use rodio::{source::SeekError, Source};
use std::{fs::File, path::Path, time::Duration};
use symphonia::core::{
    audio::SampleBuffer,
    codecs::{Decoder, DecoderOptions, CODEC_TYPE_NULL},
    errors::Error,
    formats::{FormatOptions, FormatReader, SeekMode, SeekTo},
    io::MediaSourceStream,
    meta::MetadataOptions,
    probe::Hint,
    units::{Time, TimeBase},
};

pub(super) struct Tape {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn Decoder>,
    track: u32,
    base: Option<TimeBase>,
    length: Option<Duration>,
    channels: u16,
    rate: u32,
    buffer: Option<SampleBuffer<f32>>,
    at: usize,
}
impl Tape {
    pub(super) fn open(path: &Path) -> Result<Self, String> {
        let file = File::open(path).map_err(|e| e.to_string())?;
        let mut hint = Hint::new();
        if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
            hint.with_extension(ext);
        }
        let options = FormatOptions {
            enable_gapless: true,
            ..Default::default()
        };
        let format = symphonia::default::get_probe()
            .format(
                &hint,
                MediaSourceStream::new(Box::new(file), Default::default()),
                &options,
                &MetadataOptions::default(),
            )
            .map_err(|_| "Unrecognized audio file".to_string())?
            .format;
        let track = format
            .tracks()
            .iter()
            .find(|t| {
                t.codec_params.codec != CODEC_TYPE_NULL && t.codec_params.sample_rate.is_some()
            })
            .ok_or_else(|| "No sound in this file".to_string())?;
        let params = track.codec_params.clone();
        let track = track.id;
        let decoder = symphonia::default::get_codecs()
            .make(&params, &DecoderOptions::default())
            .map_err(|_| "Unsupported audio codec".to_string())?;
        let length = params.time_base.zip(params.n_frames).map(|(b, n)| {
            let t = b.calc_time(n);
            Duration::from_secs(t.seconds) + Duration::from_secs_f64(t.frac)
        });
        let mut tape = Self {
            format,
            decoder,
            track,
            base: params.time_base,
            length,
            channels: 0,
            rate: 0,
            buffer: None,
            at: 0,
        };
        // The first packet proves that the file really decodes, and tells the true layout.
        if !tape.refill() {
            return Err("No playable sound in this file".into());
        }
        Ok(tape)
    }
    pub(super) fn length(&self) -> Option<Duration> {
        self.length
    }
    /// Decode until there are samples. Damaged packets are skipped, the end of the file is false.
    fn refill(&mut self) -> bool {
        let mut damaged = 0;
        loop {
            let packet = match self.format.next_packet() {
                Ok(p) => p,
                Err(_) => return false,
            };
            if packet.track_id() != self.track {
                continue;
            }
            match self.decoder.decode(&packet) {
                Ok(audio) => {
                    if audio.frames() == 0 {
                        continue;
                    }
                    let spec = *audio.spec();
                    let mut buffer = SampleBuffer::<f32>::new(audio.capacity() as u64, spec);
                    buffer.copy_interleaved_ref(audio);
                    self.channels = spec.channels.count() as u16;
                    self.rate = spec.rate;
                    self.buffer = Some(buffer);
                    self.at = 0;
                    return true;
                }
                Err(Error::DecodeError(_)) if damaged < 200 => damaged += 1,
                Err(_) => return false,
            }
        }
    }
    fn seek(&mut self, to: Duration) -> Result<(), Error> {
        let to = self
            .length
            .map_or(to, |n| to.min(n.saturating_sub(Duration::from_millis(50))));
        let got = self.format.seek(
            SeekMode::Accurate,
            SeekTo::Time {
                time: Time::new(to.as_secs(), to.subsec_nanos() as f64 / 1e9),
                track_id: Some(self.track),
            },
        )?;
        self.decoder.reset();
        self.buffer = None;
        self.at = 0;
        // A packet starts a little before the requested moment. Drop the difference.
        if self.refill() {
            if let Some(base) = self.base {
                let early = base.calc_time(got.required_ts.saturating_sub(got.actual_ts));
                let frames = (early.seconds as f64 + early.frac) * self.rate as f64;
                let mut skip = frames as usize * self.channels as usize;
                while skip > 0 {
                    let len = self.buffer.as_ref().map_or(0, |b| b.len());
                    if skip < len {
                        self.at = skip;
                        break;
                    }
                    skip -= len;
                    if !self.refill() {
                        break;
                    }
                }
            }
        }
        Ok(())
    }
}
impl Iterator for Tape {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        loop {
            let b = self.buffer.as_ref()?;
            if let Some(&s) = b.samples().get(self.at) {
                self.at += 1;
                return Some(s);
            }
            if !self.refill() {
                self.buffer = None;
                return None;
            }
        }
    }
}
impl Source for Tape {
    fn current_frame_len(&self) -> Option<usize> {
        // Never zero while there is more to decode: zero would mean the end of the source.
        self.buffer
            .as_ref()
            .map(|b| b.len().saturating_sub(self.at).max(1))
    }
    fn channels(&self) -> u16 {
        self.channels
    }
    fn sample_rate(&self) -> u32 {
        self.rate
    }
    fn total_duration(&self) -> Option<Duration> {
        self.length
    }
    fn try_seek(&mut self, to: Duration) -> Result<(), SeekError> {
        self.seek(to).map_err(|e| SeekError::Other(Box::new(e)))
    }
}
