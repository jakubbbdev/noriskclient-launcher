use std::path::PathBuf;

use noriskclient_launcher_v3_lib::commands::clip_montage::{Montage, MontagePart};

fn montage(ranges: &[(Option<f64>, Option<f64>)]) -> Montage {
    Montage {
        parts: ranges
            .iter()
            .enumerate()
            .map(|(index, &(start_seconds, end_seconds))| MontagePart {
                path: PathBuf::from(format!("{index}.mp4")),
                start_seconds,
                end_seconds,
            })
            .collect(),
        ..Default::default()
    }
}

#[test]
fn a_montage_takes_two_to_fifty_clips() {
    let count = |parts: usize| montage(&vec![(None, None); parts]).check(&vec![Some(5.0); parts]).is_ok();
    assert_eq!([0, 1, 2, 50, 51].map(count), [false, false, true, true, false]);
}

#[test]
fn a_montage_that_would_run_for_hours_is_refused() {
    let parts = montage(&[(None, None), (Some(100.0), Some(200.0))]);
    assert!(parts.check(&[Some(1700.0), Some(300.0)]).is_ok());
    assert!(parts.check(&[Some(1701.0), Some(300.0)]).is_err());
}

#[test]
fn a_part_needs_a_real_range_of_half_a_second() {
    let refused = |start: f64, end: f64| {
        montage(&[(Some(start), Some(end)), (None, None)]).check(&[Some(10.0), None]).is_err()
    };
    assert!(!refused(2.0, 4.0));
    assert!(refused(4.0, 2.0));
    assert!(refused(9.8, 12.0));
    assert!(refused(-1.0, 4.0));
    assert!(refused(f64::NAN, 4.0));
    assert!(refused(0.0, f64::INFINITY));
}

#[test]
fn what_the_view_sends_becomes_a_request_within_its_limits() {
    let montage: Montage = serde_json::from_str(
        r#"{"parts":[{"path":"a.mp4","startSeconds":1.5},{"path":"b.mp4"}],"shape":"portrait","lines":99999,
            "transition":"crossfade","transitionSeconds":60,"maxBytes":10000000}"#,
    )
    .unwrap();
    let request = montage.request(vec!["/c/a.mp4".into(), "/c/b.mp4".into()], "/c/montage.mp4".into());
    assert_eq!(request.parts[0].source, PathBuf::from("/c/a.mp4"));
    assert_eq!(request.parts[0].start_seconds, Some(1.5));
    assert_eq!(request.lines, Some(2160));
    assert_eq!(request.transition_seconds, 1.5);
    assert_eq!(request.transition, norisk_ipc::JoinTransition::Crossfade);
    assert_eq!(request.shape, norisk_ipc::JoinShape::Portrait);
    assert_eq!(request.max_bytes, Some(10_000_000));
}
