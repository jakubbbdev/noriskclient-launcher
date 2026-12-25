#![cfg(any(windows, target_os = "linux"))]

use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use norisk_capture::edits::{cancel, join_clips, Emit};
use norisk_capture::join::plan::{common_fps, output_size, Plan};
use norisk_ipc::{
    CaptureToLauncher, ErrorCode, JoinClipsRequest, JoinPart, JoinShape, JoinTransition, JoinedClip,
};

const PATIENCE: Duration = Duration::from_secs(120);

#[test]
fn hard_cuts_put_the_parts_end_to_end() {
    let plan = Plan::new(&[2.0, 3.0, 1.5], 60, JoinTransition::Cut, 1.0);
    let starts: Vec<u64> = plan.pieces.iter().map(|piece| piece.start).collect();
    assert_eq!(starts, [0, 120, 300]);
    assert_eq!(plan.frames(), 390);
    assert!(plan.pieces.iter().all(|piece| piece.fade_in == 0 && piece.fade_out == 0));
}

#[test]
fn a_crossfade_overlaps_its_neighbours_and_shortens_the_video() {
    let plan = Plan::new(&[4.0, 4.0, 4.0], 30, JoinTransition::Crossfade, 0.5);
    assert_eq!(plan.frames(), 360 - 2 * 15);
    for pair in plan.pieces.windows(2) {
        assert_eq!(pair[0].end() - pair[1].start, 15);
        assert_eq!((pair[0].fade_out, pair[1].fade_in), (15, 15));
    }
}

#[test]
fn a_dip_to_black_keeps_the_whole_length() {
    let plan = Plan::new(&[4.0, 4.0], 60, JoinTransition::Dip, 1.0);
    assert_eq!(plan.frames(), 480);
    assert_eq!((plan.pieces[0].fade_out, plan.pieces[1].fade_in), (30, 30));
}

#[test]
fn never_more_than_two_parts_play_at_once() {
    let plan = Plan::new(&[0.5, 0.5, 0.5, 9.0, 0.5], 60, JoinTransition::Crossfade, 1.5);
    for frame in 0..plan.frames() {
        let playing = plan.pieces.iter().filter(|piece| (piece.start..piece.end()).contains(&frame)).count();
        assert!((1..=2).contains(&playing), "{playing} parts at frame {frame}");
    }
}

#[test]
fn a_senseless_transition_length_is_ignored() {
    assert_eq!(Plan::new(&[2.0, 2.0], 60, JoinTransition::Crossfade, f64::NAN).frames(), 240);
    assert_eq!(Plan::new(&[9.0, 9.0], 60, JoinTransition::Crossfade, 99.0).frames(), 1080 - 90);
}

#[test]
fn sound_and_picture_stay_together_over_fifty_parts() {
    for fps in [24, 25, 30, 50, 59, 60] {
        let plan = Plan::new(&[1.0 / 3.0 + 1.0; 50], fps, JoinTransition::Cut, 0.0);
        let frames = plan.frames();
        let picture = frames as f64 / f64::from(fps);
        let sound = plan.samples_before(frames) as f64 / 48_000.0;
        assert!((picture - sound).abs() < 0.000_05, "{fps} fps: {picture} and {sound}");
        assert!((picture - plan.ticks_at(frames) as f64 / 90_000.0).abs() < 0.000_05);
    }
}

#[test]
fn the_fastest_part_sets_the_frame_rate_up_to_sixty() {
    assert_eq!(common_fps([24, 50, 30].into_iter()), 50);
    assert_eq!(common_fps([30, 144].into_iter()), 60);
}

#[test]
fn the_size_follows_the_first_clip_or_the_chosen_format() {
    assert_eq!(output_size(JoinShape::Source, None, (2559, 1439)), (2558, 1438));
    assert_eq!(output_size(JoinShape::Source, Some(720), (1920, 1080)), (1280, 720));
    assert_eq!(output_size(JoinShape::Landscape, Some(1080), (1080, 1920)), (1920, 1080));
    assert_eq!(output_size(JoinShape::Portrait, Some(1080), (1920, 1080)), (1080, 1920));
    assert_eq!(output_size(JoinShape::Square, None, (2560, 1440)), (1440, 1440));
    let (width, height) = output_size(JoinShape::Landscape, Some(u32::MAX), (0, 0));
    assert!(width <= 3840 && height <= 2160);
}

fn listening() -> (Emit, Receiver<CaptureToLauncher>) {
    let (send, receive) = channel();
    let send = Mutex::new(send);
    let emit: Emit = Arc::new(move |event| {
        let _ = send.lock().unwrap().send(event);
    });
    (emit, receive)
}

fn result_of(events: &Receiver<CaptureToLauncher>) -> CaptureToLauncher {
    loop {
        match events.recv_timeout(PATIENCE).expect("the montage never answered") {
            CaptureToLauncher::ExportProgress(_) => {}
            event => return event,
        }
    }
}

fn joined(request: JoinClipsRequest) -> JoinedClip {
    let (emit, events) = listening();
    join_clips(emit, request);
    match result_of(&events) {
        CaptureToLauncher::ClipsJoined(joined) => joined,
        other => panic!("no montage came back: {other:?}"),
    }
}

fn part(start: f64, end: f64) -> JoinPart {
    JoinPart {
        source: std::env::var("NRC_TEST_CLIP").unwrap().into(),
        start_seconds: Some(start),
        end_seconds: Some(end),
    }
}

fn request(name: &str, parts: Vec<JoinPart>) -> JoinClipsRequest {
    let destination = std::env::temp_dir().join(name);
    let _ = std::fs::remove_file(&destination);
    JoinClipsRequest { parts, destination, lines: Some(360), ..Default::default() }
}

fn unfinished(destination: &std::path::Path) -> PathBuf {
    norisk_capture::writer::part_path(destination)
}

#[test]
fn one_part_or_a_missing_one_answers_with_an_error_that_names_the_result() {
    let missing = JoinPart { source: "/nowhere/at/all.mp4".into(), start_seconds: None, end_seconds: None };
    for parts in [vec![missing.clone()], vec![missing.clone(), missing]] {
        let (emit, events) = listening();
        let request = request("nrc-join-missing.mp4", parts);
        let destination = request.destination.clone();
        join_clips(emit, request);
        let CaptureToLauncher::Error(error) = result_of(&events) else {
            panic!("nothing was joined into something");
        };
        assert_eq!(error.code, ErrorCode::ClipWrite);
        assert_eq!(error.source.as_ref(), Some(&destination));
        assert_eq!(error.destination.as_ref(), Some(&destination));
        assert!(!destination.exists() && !unfinished(&destination).exists());
    }
}

#[test]
#[ignore = "needs a real clip in NRC_TEST_CLIP"]
fn parts_become_one_video_of_the_planned_length() {
    let made = joined(JoinClipsRequest {
        transition: JoinTransition::Crossfade,
        transition_seconds: 0.5,
        shape: JoinShape::Portrait,
        ..request("nrc-join-three.mp4", vec![part(0.0, 2.0), part(5.0, 8.0), part(3.3, 5.3)])
    });
    assert_eq!((made.width, made.height), (360, 640));
    assert!((made.duration_seconds - 6.0).abs() < 0.001, "{}", made.duration_seconds);
    assert_eq!(made.sources.len(), 3);

    let clip = norisk_capture::trim::read(&made.path).unwrap();
    assert!((clip.duration_seconds() - 6.0).abs() < 0.001, "{}", clip.duration_seconds());
    assert_eq!(clip.video.len(), 6 * made.fps as usize);
    assert_eq!(clip.audio.len(), 1);
    assert_eq!(std::fs::metadata(&made.path).unwrap().len(), made.size_bytes);
}

#[test]
#[ignore = "needs a real clip in NRC_TEST_CLIP"]
fn a_cancelled_montage_says_so_and_leaves_nothing_behind() {
    let (emit, events) = listening();
    let request = request("nrc-join-cancelled.mp4", vec![part(0.0, 14.0), part(0.0, 14.0)]);
    let destination = request.destination.clone();
    join_clips(emit, request);
    loop {
        match events.recv_timeout(PATIENCE).unwrap() {
            CaptureToLauncher::ExportProgress(progress) if progress.done > 0 => break,
            CaptureToLauncher::ExportProgress(_) => {}
            other => panic!("over before it could be cancelled: {other:?}"),
        }
    }
    cancel(&destination);
    let CaptureToLauncher::ExportCancelled(cancelled) = result_of(&events) else {
        panic!("the montage was not cancelled");
    };
    assert_eq!(cancelled.destination, destination);
    assert!(!destination.exists() && !unfinished(&destination).exists());
}

#[test]
#[ignore = "needs a real clip in NRC_TEST_CLIP"]
fn a_montage_keeps_its_size_limit_or_says_that_it_cannot() {
    let made = joined(JoinClipsRequest {
        max_bytes: Some(2_000_000),
        ..request("nrc-join-limit.mp4", vec![part(0.0, 6.0), part(6.0, 12.0)])
    });
    assert!(made.size_bytes <= 2_000_000, "{}", made.size_bytes);

    let (emit, events) = listening();
    let request = JoinClipsRequest {
        max_bytes: Some(200_000),
        ..request("nrc-join-impossible.mp4", vec![part(0.0, 12.0), part(0.0, 12.0)])
    };
    let destination = request.destination.clone();
    join_clips(emit, request);
    let CaptureToLauncher::Error(error) = result_of(&events) else {
        panic!("200 kB held twenty-four seconds");
    };
    assert_eq!(error.code, ErrorCode::ClipTooLarge);
    assert!(!destination.exists() && !unfinished(&destination).exists());
}

#[test]
#[ignore = "joins the clips in NRC_JOIN_CLIPS into NRC_JOIN_OUT for a closer look"]
fn joins_what_the_environment_names() {
    let clips = std::env::var("NRC_JOIN_CLIPS").unwrap();
    let option = |name: &str| std::env::var(name).unwrap_or_default();
    let made = joined(JoinClipsRequest {
        parts: clips
            .split(',')
            .map(|clip| {
                let mut pieces = clip.split('@');
                let source = pieces.next().unwrap().into();
                let mut seconds = || pieces.next().and_then(|at| at.parse().ok());
                JoinPart { source, start_seconds: seconds(), end_seconds: seconds() }
            })
            .collect(),
        destination: std::env::var("NRC_JOIN_OUT").unwrap().into(),
        shape: match option("NRC_JOIN_SHAPE").as_str() {
            "portrait" => JoinShape::Portrait,
            "landscape" => JoinShape::Landscape,
            "square" => JoinShape::Square,
            _ => JoinShape::Source,
        },
        lines: option("NRC_JOIN_LINES").parse().ok(),
        transition: match option("NRC_JOIN_TRANSITION").as_str() {
            "crossfade" => JoinTransition::Crossfade,
            "dip" => JoinTransition::Dip,
            _ => JoinTransition::Cut,
        },
        transition_seconds: 1.0,
        ..Default::default()
    });
    println!("{made:?}");
}
