use std::collections::VecDeque;

use anyhow::{bail, Context, Result};
use ffmpeg_next::ffi as ff;

use super::source::Source;
use crate::av::av_error;
use crate::backdrop::{layout_in, Backdrop};
use crate::codec::{planar_420, shown_at, Decoder, Frame};
use crate::scale::Scaler;

const BLACK: [u8; 3] = [16, 128, 128];
const BARELY: usize = 100;

enum Fit {
    Same,
    Fill(Box<[Scaler; 3]>),
    Backdrop(Box<Backdrop>),
}

impl Fit {
    fn new(source: (u32, u32), target: (u32, u32)) -> Result<Self> {
        if source == target {
            return Ok(Fit::Same);
        }
        let Some(plan) = layout_in(source.0, source.1, target.0, target.1) else {
            bail!("a {}x{} picture does not fit into {}x{}", source.0, source.1, target.0, target.1);
        };
        let missing = |inner: usize, whole: u32| (whole as usize - inner) * BARELY > whole as usize;
        if missing(plan.inner.width, target.0) || missing(plan.inner.height, target.1) {
            let backdrop = Backdrop::sized(source.0, source.1, target.0, target.1)?;
            return Ok(Fit::Backdrop(Box::new(backdrop)));
        }
        Ok(Fit::Fill(Box::new([0, 1, 2].map(|plane| {
            Scaler::new(plane_size(source.0, source.1, plane), plane_size(target.0, target.1, plane))
        }))))
    }
}

pub struct Picture {
    decoder: Decoder,
    size: (u32, u32),
    fit: Option<((u32, u32), Fit)>,
    ready: VecDeque<Frame>,
    drained: bool,
    shown: Option<Frame>,
}

impl Picture {
    pub fn open(source: &Source, size: (u32, u32)) -> Result<Self> {
        Ok(Self {
            decoder: Decoder::open(&source.track)?,
            size,
            fit: None,
            ready: VecDeque::new(),
            drained: false,
            shown: None,
        })
    }

    pub fn at(&mut self, source: &mut Source, pts: i64) -> Result<Frame> {
        let mut newest = None;
        while let Some(next) = self.upcoming(source)? {
            if next > pts && (newest.is_some() || self.shown.is_some()) {
                break;
            }
            newest = self.ready.pop_front();
        }
        if let Some(frame) = newest {
            self.shown = Some(self.fitted(frame)?);
        }
        self.shown.as_ref().context("this clip holds no pictures")?.shared()
    }

    fn upcoming(&mut self, source: &mut Source) -> Result<Option<i64>> {
        while self.ready.is_empty() && !self.drained {
            match source.next_picture()? {
                Some(packet) => self.ready.extend(self.decoder.push(&packet)?),
                None => {
                    self.drained = true;
                    self.ready.extend(self.decoder.finish()?);
                }
            }
        }
        Ok(self.ready.front().map(shown_at))
    }

    fn fitted(&mut self, frame: Frame) -> Result<Frame> {
        let full_range = planar_420(&frame, "joining clips")?;
        let size = unsafe { ((*frame.0).width.max(0) as u32, (*frame.0).height.max(0) as u32) };
        if self.fit.as_ref().is_none_or(|(known, _)| *known != size) {
            self.fit = Some((size, Fit::new(size, self.size)?));
        }
        let made = match self.fit.as_mut().map(|(_, fit)| fit) {
            Some(Fit::Fill(scalers)) => {
                let made = Frame::blank_like(&frame, self.size.0, self.size.1)?;
                for (plane, scaler) in scalers.iter_mut().enumerate() {
                    let (from, from_stride) = plane_of(&frame, plane)?;
                    let (into, into_stride) = plane_of_mut(&made, plane)?;
                    scaler.run(from, from_stride, into, into_stride);
                }
                made
            }
            Some(Fit::Backdrop(backdrop)) => backdrop.apply(&frame)?,
            _ => frame,
        };
        if full_range {
            narrow(&made)?;
        }
        unsafe {
            (*made.0).format = ff::AVPixelFormat::AV_PIX_FMT_YUV420P as i32;
            (*made.0).color_range = crate::av::COLOR_RANGE;
        }
        Ok(made)
    }
}

pub fn blend(before: &Frame, after: &Frame, weight: f64) -> Result<Frame> {
    let into = (weight.clamp(0.0, 1.0) * 256.0).round() as u32;
    let made = blank_beside(before)?;
    for plane in 0..3 {
        let (width, _) = size_of(before, plane);
        let (first, first_stride) = plane_of(before, plane)?;
        let (second, second_stride) = plane_of(after, plane)?;
        let (target, stride) = plane_of_mut(&made, plane)?;
        for ((row, a), b) in target
            .chunks_mut(stride)
            .zip(first.chunks(first_stride))
            .zip(second.chunks(second_stride))
        {
            for ((slot, a), b) in row[..width].iter_mut().zip(a).zip(b) {
                *slot = ((u32::from(*a) * (256 - into) + u32::from(*b) * into + 128) >> 8) as u8;
            }
        }
    }
    Ok(made)
}

pub fn dim(frame: &Frame, light: f64) -> Result<Frame> {
    let light = (light.clamp(0.0, 1.0) * 256.0).round() as i32;
    let made = blank_beside(frame)?;
    for (plane, black) in BLACK.into_iter().enumerate() {
        let table: [u8; 256] = std::array::from_fn(|value| {
            let black = i32::from(black);
            (black + (((value as i32 - black) * light) >> 8)).clamp(0, 255) as u8
        });
        let (width, _) = size_of(frame, plane);
        let (from, from_stride) = plane_of(frame, plane)?;
        let (target, stride) = plane_of_mut(&made, plane)?;
        for (row, line) in target.chunks_mut(stride).zip(from.chunks(from_stride)) {
            for (slot, value) in row[..width].iter_mut().zip(line) {
                *slot = table[usize::from(*value)];
            }
        }
    }
    Ok(made)
}

fn narrow(frame: &Frame) -> Result<()> {
    let rc = unsafe { ff::av_frame_make_writable(frame.0) };
    if rc < 0 {
        bail!("could not make a frame writable: {}", av_error(rc));
    }
    for (plane, steps) in [219u32, 224, 224].into_iter().enumerate() {
        let table: [u8; 256] =
            std::array::from_fn(|value| (16 + (value as u32 * steps + 127) / 255) as u8);
        let (data, _) = plane_of_mut(frame, plane)?;
        for value in data {
            *value = table[usize::from(*value)];
        }
    }
    Ok(())
}

fn blank_beside(frame: &Frame) -> Result<Frame> {
    let (width, height) = size_of(frame, 0);
    Frame::blank_like(frame, width as u32, height as u32)
}

fn plane_size(width: u32, height: u32, plane: usize) -> (usize, usize) {
    let half = if plane == 0 { 1 } else { 2 };
    ((width as usize).div_ceil(half), (height as usize).div_ceil(half))
}

fn size_of(frame: &Frame, plane: usize) -> (usize, usize) {
    let (width, height) = unsafe { ((*frame.0).width, (*frame.0).height) };
    plane_size(width.max(0) as u32, height.max(0) as u32, plane)
}

fn bytes_of(frame: &Frame, plane: usize) -> Result<(*mut u8, usize, usize)> {
    let (width, height) = size_of(frame, plane);
    let (data, stride) = unsafe { ((*frame.0).data[plane], (*frame.0).linesize[plane].max(0) as usize) };
    if data.is_null() || width == 0 || height == 0 || stride < width {
        bail!("a frame came without a usable plane");
    }
    Ok((data, stride, stride * (height - 1) + width))
}

fn plane_of(frame: &Frame, plane: usize) -> Result<(&[u8], usize)> {
    let (data, stride, length) = bytes_of(frame, plane)?;
    Ok((unsafe { std::slice::from_raw_parts(data, length) }, stride))
}

#[allow(clippy::mut_from_ref)]
fn plane_of_mut(frame: &Frame, plane: usize) -> Result<(&mut [u8], usize)> {
    let (data, stride, length) = bytes_of(frame, plane)?;
    Ok((unsafe { std::slice::from_raw_parts_mut(data, length) }, stride))
}
