mod picture;
pub mod plan;
mod sound;
mod source;

use std::collections::VecDeque;
use std::path::Path;

use anyhow::{anyhow, bail, Context, Result};
use norisk_ipc::{ticks_at, JoinClipsRequest, JoinPart, JoinedClip};

use crate::av::TIME_BASE_DEN;
use crate::render::{fitted, wanted_kbps, Encoder, EncoderFault, EncoderName, TooLarge};
use crate::writer::{room_for, staged, Mp4, TrackInfo};
use picture::{blend, dim, Picture};
use plan::{common_fps, output_size, Plan};
use sound::{add, Loudness, Mixdown, Sound};
use source::Source;

struct Work<'a> {
    request: &'a JoinClipsRequest,
    starts: Vec<f64>,
    plan: Plan,
    size: (u32, u32),
    audible: bool,
}

pub fn join(
    request: &JoinClipsRequest,
    progress: impl Fn(u32, u32) -> Result<()>,
) -> Result<JoinedClip> {
    let work = prepare(request, &progress)?;
    let size_bytes = fitted(|share, encoders, used| write(&work, &progress, share, encoders, used))?;
    Ok(JoinedClip {
        path: request.destination.clone(),
        sources: request.parts.iter().map(|part| part.source.clone()).collect(),
        width: work.size.0,
        height: work.size.1,
        fps: work.plan.fps,
        duration_seconds: work.plan.seconds(),
        size_bytes,
    })
}

fn prepare<'a>(
    request: &'a JoinClipsRequest,
    progress: &impl Fn(u32, u32) -> Result<()>,
) -> Result<Work<'a>> {
    let count = request.parts.len();
    if !(norisk_ipc::JOIN_FEWEST_PARTS..=norisk_ipc::JOIN_MOST_PARTS).contains(&count) {
        bail!("{count} clips cannot be joined");
    }

    let mut starts = Vec::with_capacity(count);
    let mut lengths = Vec::with_capacity(count);
    let mut rates = Vec::with_capacity(count);
    let mut first = None;
    let mut audible = false;
    for part in &request.parts {
        progress(0, 0)?;
        let source = open(part)?;
        let (start, end) = crate::trim::usable_range(
            part.start_seconds.unwrap_or(0.0),
            part.end_seconds.unwrap_or(source.seconds),
            source.seconds,
        )
        .with_context(|| format!("could not use {}", part.source.display()))?;
        starts.push(start);
        lengths.push(end - start);
        rates.push(source.track.fps);
        first.get_or_insert((source.track.width, source.track.height));
        audible |= source.format.is_some();
    }

    let plan = Plan::new(
        &lengths,
        common_fps(rates.into_iter()),
        request.transition,
        request.transition_seconds,
    );
    if plan.seconds() > norisk_ipc::JOIN_LONGEST_SECONDS {
        bail!("{:.0} seconds are too long for one video", plan.seconds());
    }
    let size = output_size(request.shape, request.lines, first.unwrap_or_default());
    Ok(Work { request, starts, plan, size, audible })
}

fn open(part: &JoinPart) -> Result<Source> {
    Source::open(&part.source).with_context(|| format!("could not open {}", part.source.display()))
}

struct Playing {
    index: usize,
    source: Source,
    picture: Picture,
    sound: Sound,
    loudness: Loudness,
    start: i64,
}

impl Playing {
    fn open(work: &Work, index: usize) -> Result<Self> {
        let mut source = open(&work.request.parts[index])?;
        let start = ticks_at(source.first_pts, work.starts[index], i64::from(TIME_BASE_DEN));
        source.seek(start)?;
        if !work.audible {
            source.mute();
        }
        Ok(Self {
            index,
            picture: Picture::open(&source, work.size)?,
            sound: Sound::open(&mut source, start),
            loudness: Loudness::new(&work.plan, index),
            source,
            start,
        })
    }
}

fn write(
    work: &Work,
    progress: &impl Fn(u32, u32) -> Result<()>,
    share: f64,
    encoders: &[EncoderName],
    used: &mut Option<EncoderName>,
) -> Result<u64> {
    let request = work.request;
    let seconds = work.plan.seconds();
    let kbps = wanted_kbps(request.max_bytes, request.bitrate_kbps, seconds, share);
    let (encoder, name) =
        Encoder::open(work.size.0, work.size.1, work.plan.fps, i64::from(kbps) * 1000, encoders)?;
    *used = Some(name);
    room_for(&request.destination, (seconds * f64::from(kbps) * 125.0) as u64)?;

    staged(&request.destination, |part| {
        mix(work, progress, encoder, kbps, part)
    })
}

fn mix(
    work: &Work,
    progress: &impl Fn(u32, u32) -> Result<()>,
    mut encoder: Encoder,
    kbps: u32,
    part: &Path,
) -> Result<u64> {
    let plan = &work.plan;
    let track = TrackInfo {
        width: work.size.0,
        height: work.size.1,
        fps: plan.fps,
        time_base_den: i64::from(TIME_BASE_DEN),
        codec: norisk_ipc::ClipCodec::H264,
        extradata: encoder.extradata(),
    };
    if track.extradata.is_empty() {
        return Err(anyhow!("the encoder gave no codec header").context(EncoderFault));
    }
    let mut mixdown = if work.audible { Some(Mixdown::open()?) } else { None };
    let heard = mixdown.as_ref().map(Mixdown::track);
    let heard: Vec<_> = heard.iter().collect();
    let mut file = Mp4::create(part, &work.request.destination, &track, &heard, false)?;

    let total = plan.frames();
    let half_frame = plan.ticks_at(1) / 2;
    let mut playing: VecDeque<Playing> = VecDeque::with_capacity(2);
    let mut upcoming = 0;
    let mut written = 0u64;

    for frame in 0..total {
        playing.retain(|part| plan.pieces[part.index].end() > frame);
        while plan.pieces.get(upcoming).is_some_and(|piece| piece.start <= frame) {
            playing.push_back(Playing::open(work, upcoming)?);
            upcoming += 1;
        }

        let from = plan.samples_before(frame);
        let count = (plan.samples_before(frame + 1) - from) as usize;
        let mut samples = vec![0f32; count * 2];
        let mut shown = None;
        for part in &mut playing {
            let piece = plan.pieces[part.index];
            let local = frame - piece.start;
            let named = || format!("could not read {}", work.request.parts[part.index].source.display());

            let pts = part.start + plan.ticks_at(local) + half_frame;
            let picture = part.picture.at(&mut part.source, pts).with_context(named)?;
            let light = |reached: u64, fade: u64| {
                if reached >= fade { 1.0 } else { (reached + 1) as f64 / (fade + 1) as f64 }
            };
            let coming = light(local, piece.fade_in);
            shown = Some(match shown {
                Some(before) => blend(&before, &picture, coming)?,
                None if plan.crossfade => picture,
                None => match coming.min(light(piece.end() - 1 - frame, piece.fade_out)) {
                    light if light < 1.0 => dim(&picture, light)?,
                    _ => picture,
                },
            });

            if mixdown.is_some() {
                let heard = part.sound.take(&mut part.source, count).with_context(named)?;
                add(&mut samples, &heard, &part.loudness, from - plan.samples_before(piece.start));
            }
        }

        let shown = shown.context("a moment of the video has no picture")?;
        unsafe { (*shown.0).pts = plan.ticks_at(frame) };
        for packet in encoder.push(shown, (0, 0, 0, 0)).context(EncoderFault)? {
            written += packet.len() as u64;
            file.write(Mp4::PICTURE, &packet, 0)?;
        }
        if let Some(mixdown) = mixdown.as_mut() {
            for packet in mixdown.push(&mut samples)? {
                written += packet.len() as u64;
                file.write(Mp4::FIRST_SOUND, &packet, 0)?;
            }
        }
        if let Some(limit) = work.request.max_bytes.filter(|limit| written > *limit) {
            let expected = (written as f64 / (frame + 1) as f64 * total as f64) as u64;
            return Err(TooLarge::new(expected, limit, kbps).into());
        }
        progress((frame + 1).min(total - 1) as u32, total as u32)?;
    }
    drop(playing);

    for packet in encoder.finish().context(EncoderFault)? {
        file.write(Mp4::PICTURE, &packet, 0)?;
    }
    if let Some(mixdown) = mixdown.as_mut() {
        for packet in mixdown.finish()? {
            file.write(Mp4::FIRST_SOUND, &packet, 0)?;
        }
    }
    let size = file.finish()?;
    if let Some(limit) = work.request.max_bytes.filter(|limit| size > *limit) {
        return Err(TooLarge::new(size, limit, kbps).into());
    }
    progress(total as u32, total as u32)?;
    Ok(size)
}
