use std::collections::VecDeque;

use anyhow::Result;

use super::plan::{Piece, Plan, SOUND_RATE};
use super::source::Source;
use crate::audio::decoder::AudioDecoder;
use crate::audio::encoder::{AudioEncoder, DEFAULT_BITRATE, OUTPUT_CHANNELS, OUTPUT_SAMPLE_RATE};
use crate::av::TIME_BASE_DEN;
use crate::buffer::Packet;
use crate::writer::AudioTrack;

const CHANNELS: usize = OUTPUT_CHANNELS as usize;
const TOLERANCE: i64 = SOUND_RATE as i64 / 40;
const SOFT_CUT: u64 = 240;
const AAC_FRAME: usize = 1024;

pub struct Sound {
    decoder: Option<AudioDecoder>,
    start: i64,
    placed: bool,
    head: i64,
    waiting: VecDeque<f32>,
}

impl Sound {
    pub fn open(source: &mut Source, start: i64) -> Self {
        let opened = source.format.as_ref().map(|format| {
            AudioDecoder::open(format.sample_rate, format.channels, &format.extradata)
        });
        let decoder = match opened {
            Some(Ok(decoder)) => Some(decoder),
            Some(Err(e)) => {
                log::warn!("The sound of one clip cannot be read, so it stays silent: {e:#}");
                None
            }
            None => None,
        };
        if decoder.is_none() {
            source.mute();
        }
        Self { decoder, start, placed: false, head: 0, waiting: VecDeque::new() }
    }

    pub fn take(&mut self, source: &mut Source, frames: usize) -> Result<Vec<f32>> {
        let wanted = frames * CHANNELS;
        while self.waiting.len() < wanted {
            let Some(decoder) = self.decoder.as_mut() else {
                break;
            };
            match source.next_sound()? {
                Some(packet) => match decoder.push(&packet) {
                    Ok(samples) => self.place(packet.pts, &samples),
                    Err(e) => log::warn!("Skipping a broken piece of sound: {e:#}"),
                },
                None => {
                    let rest = decoder.finish().unwrap_or_default();
                    self.append(&rest);
                    self.decoder = None;
                }
            }
        }
        let have = wanted.min(self.waiting.len());
        let mut out: Vec<f32> = self.waiting.drain(..have).collect();
        out.resize(wanted, 0.0);
        Ok(out)
    }

    fn place(&mut self, pts: i64, samples: &[f32]) {
        let at = (pts - self.start) * SOUND_RATE as i64 / i64::from(TIME_BASE_DEN);
        let off = at - self.head;
        if self.placed && off.abs() <= TOLERANCE {
            return self.append(samples);
        }
        if off >= 0 {
            self.waiting.extend(std::iter::repeat_n(0.0, off as usize * CHANNELS));
            self.head += off;
            self.placed = true;
            return self.append(samples);
        }
        let late = (-off) as usize * CHANNELS;
        if late < samples.len() {
            self.placed = true;
            self.append(&samples[late..]);
        }
    }

    fn append(&mut self, samples: &[f32]) {
        self.head += (samples.len() / CHANNELS) as i64;
        self.waiting.extend(samples);
    }
}

pub struct Loudness {
    length: u64,
    fade_in: u64,
    fade_out: u64,
}

impl Loudness {
    pub fn new(plan: &Plan, index: usize) -> Self {
        let piece: Piece = plan.pieces[index];
        let at = |frame: u64| plan.samples_before(frame);
        let length = at(piece.end()) - at(piece.start);
        let soft = |fade: u64, outer: bool| if outer { 0 } else { fade.max(SOFT_CUT).min(length / 2) };
        Self {
            length,
            fade_in: soft(at(piece.start + piece.fade_in) - at(piece.start), index == 0),
            fade_out: soft(at(piece.end()) - at(piece.end() - piece.fade_out), index + 1 == plan.pieces.len()),
        }
    }

    pub fn at(&self, sample: u64) -> f32 {
        let share = |reached: u64, fade: u64| {
            if reached >= fade { 1.0 } else { (reached as f32 + 0.5) / fade as f32 }
        };
        let left = self.length.saturating_sub(sample + 1);
        share(sample, self.fade_in).min(share(left, self.fade_out))
    }
}

pub fn add(into: &mut [f32], samples: &[f32], loudness: &Loudness, first: u64) {
    for (index, (slots, pair)) in into.chunks_exact_mut(CHANNELS).zip(samples.chunks_exact(CHANNELS)).enumerate() {
        let gain = loudness.at(first + index as u64);
        for (slot, sample) in slots.iter_mut().zip(pair) {
            *slot += sample * gain;
        }
    }
}

pub struct Mixdown {
    encoder: AudioEncoder,
    heard: usize,
    written: i64,
    first_pts: Option<i64>,
}

impl Mixdown {
    pub fn open() -> Result<Self> {
        let format = crate::audio::AudioFormat {
            sample_rate: OUTPUT_SAMPLE_RATE as u32,
            channels: OUTPUT_CHANNELS as u16,
        };
        Ok(Self {
            encoder: AudioEncoder::open(format, DEFAULT_BITRATE)?,
            heard: 0,
            written: 0,
            first_pts: None,
        })
    }

    pub fn track(&self) -> AudioTrack {
        AudioTrack {
            sample_rate: OUTPUT_SAMPLE_RATE as u32,
            channels: OUTPUT_CHANNELS as u32,
            extradata: self.encoder.extradata(),
            packets: Vec::new(),
            label: crate::audio::MIX_LABEL.to_string(),
        }
    }

    pub fn push(&mut self, samples: &mut [f32]) -> Result<Vec<Packet>> {
        for sample in samples.iter_mut() {
            *sample = sample.clamp(-1.0, 1.0);
        }
        let at = (self.heard as i128 * 10_000_000 / SOUND_RATE as i128) as i64;
        self.heard += samples.len() / CHANNELS;
        let packets = self.encoder.push(samples, at)?;
        Ok(self.timed(packets))
    }

    pub fn finish(&mut self) -> Result<Vec<Packet>> {
        let open = self.heard % AAC_FRAME;
        let mut packets = if open > 0 {
            self.push(&mut vec![0.0; (AAC_FRAME - open) * CHANNELS])?
        } else {
            Vec::new()
        };
        let rest = self.encoder.finish()?;
        packets.extend(self.timed(rest));
        Ok(packets)
    }

    fn timed(&mut self, mut packets: Vec<Packet>) -> Vec<Packet> {
        for packet in &mut packets {
            let first = *self.first_pts.get_or_insert(packet.pts);
            let pts = first
                + self.written * AAC_FRAME as i64 * i64::from(TIME_BASE_DEN) / SOUND_RATE as i64;
            packet.pts = pts;
            packet.dts = pts;
            self.written += 1;
        }
        packets
    }
}
