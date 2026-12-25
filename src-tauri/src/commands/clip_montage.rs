use std::path::{Path, PathBuf};

use norisk_ipc::{
    JoinClipsRequest, JoinPart, JoinShape, JoinTransition, LauncherToCapture, JOIN_FEWEST_PARTS,
    JOIN_LONGEST_SECONDS, JOIN_MOST_PARTS,
};

use crate::error::{AppError, CommandError, Result};
use crate::state::State;
use crate::utils::clip_library;

const SHORTEST_PART: f64 = 0.5;
const TRANSITION_SECONDS: (f64, f64) = (0.25, 1.5);
const LINES: (u32, u32) = (240, 2160);

#[derive(serde::Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct MontagePart {
    pub path: PathBuf,
    #[serde(default)]
    pub start_seconds: Option<f64>,
    #[serde(default)]
    pub end_seconds: Option<f64>,
}

#[derive(serde::Deserialize, Debug, Clone, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Montage {
    pub parts: Vec<MontagePart>,
    pub shape: JoinShape,
    pub lines: Option<u32>,
    pub transition: JoinTransition,
    pub transition_seconds: f64,
    pub bitrate_kbps: Option<u32>,
    pub max_bytes: Option<u64>,
}

impl Montage {
    pub fn check(&self, lengths: &[Option<f64>]) -> Result<()> {
        let refuse = |why: String| Err(AppError::Other(why));
        let count = self.parts.len();
        if !(JOIN_FEWEST_PARTS..=JOIN_MOST_PARTS).contains(&count) {
            return refuse(format!(
                "a montage takes {JOIN_FEWEST_PARTS} to {JOIN_MOST_PARTS} clips, not {count}"
            ));
        }

        let mut total = 0.0;
        for (part, length) in self.parts.iter().zip(lengths) {
            let start = part.start_seconds.unwrap_or(0.0);
            let end = part.end_seconds.or(*length);
            if !start.is_finite() || start < 0.0 || end.is_some_and(|end| !end.is_finite()) {
                return refuse("the start and end of a clip have to be real numbers".into());
            }
            let Some(end) = end else {
                continue;
            };
            let end = length.map_or(end, |length| end.min(length));
            if end - start < SHORTEST_PART {
                return refuse(format!("every part has to be at least {SHORTEST_PART} seconds long"));
            }
            total += end - start;
        }
        if total > JOIN_LONGEST_SECONDS {
            return refuse(format!("a montage can last {} minutes at most", JOIN_LONGEST_SECONDS / 60.0));
        }
        Ok(())
    }

    pub fn request(self, sources: Vec<PathBuf>, destination: PathBuf) -> JoinClipsRequest {
        let (shortest, longest) = TRANSITION_SECONDS;
        let transition_seconds = if self.transition_seconds.is_finite() {
            self.transition_seconds.clamp(shortest, longest)
        } else {
            shortest
        };
        JoinClipsRequest {
            parts: self
                .parts
                .into_iter()
                .zip(sources)
                .map(|(part, source)| JoinPart {
                    source,
                    start_seconds: part.start_seconds,
                    end_seconds: part.end_seconds,
                })
                .collect(),
            destination,
            shape: self.shape,
            lines: self.lines.map(|lines| lines.clamp(LINES.0, LINES.1)),
            transition: self.transition,
            transition_seconds,
            bitrate_kbps: self.bitrate_kbps,
            max_bytes: self.max_bytes,
        }
    }
}

#[tauri::command]
pub async fn clip_join(montage: Montage) -> std::result::Result<PathBuf, CommandError> {
    let dir = super::clip_commands::clip_dir().await?;
    let sources = montage
        .parts
        .iter()
        .map(|part| clip_library::resolve_clip(&dir, &part.path))
        .collect::<Result<Vec<PathBuf>>>()?;

    let known = sources.clone();
    let lengths: Vec<Option<f64>> = tokio::task::spawn_blocking(move || {
        known
            .iter()
            .map(|source| clip_library::read_details(source).map(|details| f64::from(details.duration_seconds)))
            .map(|seconds| seconds.filter(|seconds| seconds.is_finite() && *seconds > 0.0))
            .collect()
    })
    .await
    .map_err(|e| AppError::Other(format!("reading the clips' details failed: {e}")))?;
    montage.check(&lengths)?;

    let state = State::get().await?;
    let destination = clip_library::joined_destination(&dir, &sources)?;
    let request = montage.request(sources, destination.clone());
    super::clip_commands::dispatch(&state, &destination, LauncherToCapture::JoinClips(request)).await?;
    Ok(destination)
}

pub fn refuse_while_joining(path: &Path) -> std::result::Result<(), CommandError> {
    if clip_library::being_joined(path) {
        return Err(AppError::Other(
            "This clip is part of a montage that is still being made.".into(),
        )
        .into());
    }
    Ok(())
}
