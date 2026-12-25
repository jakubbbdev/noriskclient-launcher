use std::collections::VecDeque;
use std::path::Path;

use anyhow::{bail, Result};
use ffmpeg_next::ffi as ff;

use crate::av::{av_error, TIME_BASE_DEN};
use crate::buffer::Packet;
use crate::trim::{audio_format, open_input, picture_stream, video_track, AudioFormat, InputGuard, PacketGuard};
use crate::writer::TrackInfo;

const OURS: ff::AVRational = ff::AVRational { num: 1, den: TIME_BASE_DEN };
const RUN_UP: i64 = TIME_BASE_DEN as i64 / 10;

pub struct Source {
    input: InputGuard,
    packet: PacketGuard,
    picture: i32,
    sound: Option<i32>,
    drained: bool,
    pictures: VecDeque<Packet>,
    sounds: VecDeque<Packet>,
    pub track: TrackInfo,
    pub format: Option<AudioFormat>,
    pub first_pts: i64,
    pub seconds: f64,
}

impl Source {
    pub fn open(path: &Path) -> Result<Self> {
        let input = open_input(path)?;
        unsafe {
            let context = input.0;
            let picture = picture_stream(context, path)?;
            let track = video_track(context, picture)?;
            let sound = (0..(*context).nb_streams as i32).find(|&index| {
                let stream = *(*context).streams.add(index as usize);
                (*(*stream).codecpar).codec_type == ff::AVMediaType::AVMEDIA_TYPE_AUDIO
            });
            let format = match sound {
                Some(index) => Some(audio_format(context, index)?),
                None => None,
            };

            let stream = *(*context).streams.add(picture as usize);
            let ticks = |value: i64| ff::av_rescale_q(value, (*stream).time_base, OURS);
            let first_pts = match (*stream).start_time {
                ff::AV_NOPTS_VALUE => 0,
                start => ticks(start),
            };
            let seconds = if (*stream).duration > 0 {
                ticks((*stream).duration) as f64 / f64::from(TIME_BASE_DEN)
            } else {
                (*context).duration as f64 / f64::from(ff::AV_TIME_BASE)
            };
            if !seconds.is_finite() || seconds <= 0.0 {
                bail!("{} has no readable length", path.display());
            }

            let packet = ff::av_packet_alloc();
            if packet.is_null() {
                bail!("av_packet_alloc failed");
            }
            Ok(Self {
                input,
                packet: PacketGuard(packet),
                picture,
                sound,
                drained: false,
                pictures: VecDeque::new(),
                sounds: VecDeque::new(),
                track,
                format,
                first_pts,
                seconds,
            })
        }
    }

    pub fn seek(&mut self, pts: i64) -> Result<()> {
        let target = pts - RUN_UP;
        if target <= self.first_pts {
            return Ok(());
        }
        unsafe {
            let base = self.base(self.picture);
            let rc = ff::av_seek_frame(
                self.input.0,
                self.picture,
                ff::av_rescale_q(target, OURS, base),
                ff::AVSEEK_FLAG_BACKWARD,
            );
            if rc < 0 {
                bail!("could not jump to the start of the part: {}", av_error(rc));
            }
        }
        Ok(())
    }

    pub fn mute(&mut self) {
        self.sound = None;
        self.sounds = VecDeque::new();
    }

    pub fn next_picture(&mut self) -> Result<Option<Packet>> {
        while self.pictures.is_empty() && self.read()? {}
        Ok(self.pictures.pop_front())
    }

    pub fn next_sound(&mut self) -> Result<Option<Packet>> {
        while self.sound.is_some() && self.sounds.is_empty() && self.read()? {}
        Ok(self.sounds.pop_front())
    }

    unsafe fn base(&self, index: i32) -> ff::AVRational {
        (**(*self.input.0).streams.add(index as usize)).time_base
    }

    fn read(&mut self) -> Result<bool> {
        if self.drained {
            return Ok(false);
        }
        unsafe {
            let packet = self.packet.0;
            let rc = ff::av_read_frame(self.input.0, packet);
            if rc == ff::AVERROR_EOF {
                self.drained = true;
                return Ok(false);
            }
            if rc < 0 {
                bail!("reading a clip failed: {}", av_error(rc));
            }

            let index = (*packet).stream_index;
            if (index == self.picture || Some(index) == self.sound) && !(*packet).data.is_null() {
                let base = self.base(index);
                let dts = (*packet).dts;
                let pts = if (*packet).pts == ff::AV_NOPTS_VALUE { dts } else { (*packet).pts };
                let bytes = std::slice::from_raw_parts((*packet).data, (*packet).size.max(0) as usize);
                let read = Packet {
                    data: bytes.into(),
                    pts: ff::av_rescale_q(pts, base, OURS),
                    dts: ff::av_rescale_q(dts, base, OURS),
                    keyframe: (*packet).flags & ff::AV_PKT_FLAG_KEY != 0,
                };
                if index == self.picture {
                    self.pictures.push_back(read);
                } else {
                    self.sounds.push_back(read);
                }
            }
            ff::av_packet_unref(packet);
        }
        Ok(true)
    }
}
