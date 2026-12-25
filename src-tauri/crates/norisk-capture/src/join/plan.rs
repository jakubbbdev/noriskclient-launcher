use norisk_ipc::{JoinShape, JoinTransition};

const MOST_FPS: u32 = 60;
const LONGEST_TRANSITION: f64 = 1.5;
const MOST_LINES: u32 = 2160;
const SMALLEST_SIDE: i64 = 16;

pub const SOUND_RATE: u64 = crate::audio::encoder::OUTPUT_SAMPLE_RATE as u64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Piece {
    pub start: u64,
    pub frames: u64,
    pub fade_in: u64,
    pub fade_out: u64,
}

impl Piece {
    pub fn end(&self) -> u64 {
        self.start + self.frames
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub fps: u32,
    pub crossfade: bool,
    pub pieces: Vec<Piece>,
}

impl Plan {
    pub fn new(lengths: &[f64], fps: u32, transition: JoinTransition, seconds: f64) -> Self {
        let rate = f64::from(fps.max(1));
        let seconds = if seconds.is_finite() { seconds.clamp(0.0, LONGEST_TRANSITION) } else { 0.0 };
        let wanted = match transition {
            JoinTransition::Cut => 0,
            JoinTransition::Crossfade => (seconds * rate).round() as u64,
            JoinTransition::Dip => (seconds * rate / 2.0).round() as u64,
        };
        let crossfade = transition == JoinTransition::Crossfade;

        let mut pieces: Vec<Piece> = Vec::with_capacity(lengths.len());
        for &length in lengths {
            let frames = ((length * rate).round() as u64).max(1);
            let mut piece = Piece { start: 0, frames, fade_in: 0, fade_out: 0 };
            if let Some(before) = pieces.last_mut() {
                let fade = wanted.min(before.frames / 2).min(frames / 2);
                before.fade_out = fade;
                piece.fade_in = fade;
                piece.start = before.end() - if crossfade { fade } else { 0 };
            }
            pieces.push(piece);
        }
        Self { fps: fps.max(1), crossfade, pieces }
    }

    pub fn frames(&self) -> u64 {
        self.pieces.last().map_or(0, Piece::end)
    }

    pub fn seconds(&self) -> f64 {
        self.frames() as f64 / f64::from(self.fps)
    }

    pub fn samples_before(&self, frame: u64) -> u64 {
        frame * SOUND_RATE / u64::from(self.fps)
    }

    pub fn ticks_at(&self, frame: u64) -> i64 {
        (frame * crate::av::TIME_BASE_DEN as u64 / u64::from(self.fps)) as i64
    }
}

pub fn common_fps(rates: impl Iterator<Item = u32>) -> u32 {
    rates.max().unwrap_or(MOST_FPS).clamp(1, MOST_FPS)
}

pub fn output_size(shape: JoinShape, lines: Option<u32>, first: (u32, u32)) -> (u32, u32) {
    let first = (i64::from(first.0.max(2)), i64::from(first.1.max(2)));
    let ratio = shape.ratio().unwrap_or(first);
    let (across, down) = ratio;
    let short = match lines {
        Some(lines) => i64::from(lines.min(MOST_LINES)),
        None if shape == JoinShape::Source => return ((first.0 & !1) as u32, (first.1 & !1) as u32),
        None => first.0.min(first.1),
    }
    .max(SMALLEST_SIDE);
    let (width, height) = if across >= down {
        (short * across / down, short)
    } else {
        (short, short * down / across)
    };
    ((width & !1) as u32, (height & !1) as u32)
}
