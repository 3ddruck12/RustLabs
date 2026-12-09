use std::process::Command;

use obs_runtime::{ObsRuntime, RuntimeConfig, VideoEncoderChoice};

#[test]
fn records_three_seconds_of_the_display() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter("info,libobs=info")
        .try_init();
    let runtime = ObsRuntime::start(RuntimeConfig::default()).expect("obs runtime starts");
    let path = std::env::temp_dir().join("rustlabs-record-test.mp4");
    let _ = std::fs::remove_file(&path);
    let info = runtime
        .record_display(&path, 3, VideoEncoderChoice::X264)
        .expect("display recording finishes");
    assert_eq!(info.video_encoder_id, "obs_x264");
    let length = std::fs::metadata(&info.path).expect("file exists").len();
    assert!(length > 200_000, "recording is only {length} bytes");

    let probe = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "stream=codec_name,width,height",
            "-of",
            "default=nw=1",
            &info.path.to_string_lossy(),
        ])
        .output()
        .expect("ffprobe is installed");
    let stdout = String::from_utf8_lossy(&probe.stdout);
    assert!(
        probe.status.success(),
        "{stdout}{}",
        String::from_utf8_lossy(&probe.stderr)
    );
    assert!(stdout.contains("codec_name=h264"), "{stdout}");
    assert!(stdout.contains("width=1920"), "{stdout}");
    assert!(stdout.contains("height=1080"), "{stdout}");
}
