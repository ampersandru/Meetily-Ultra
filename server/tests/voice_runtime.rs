//! Explicit model-dependent qualification. Synthetic tone establishes the worker
//! contract and actual CPU inference, never real-speaker recognition accuracy.
#[test]
#[ignore = "Requires MEETILY_SERVER_BIN, MEETILY_VOICE_MODELS and the ONNX CPU library"]
fn generated_audio_runs_real_cpu_wespeaker_with_desktop_profile_dimensions() {
    use std::{
        io::Write,
        process::{Command, Stdio},
    };
    let executable = std::env::var("MEETILY_SERVER_BIN").expect("MEETILY_SERVER_BIN");
    let models = std::env::var("MEETILY_VOICE_MODELS").expect("MEETILY_VOICE_MODELS");
    // Production uses FFmpeg stdout, whose RIFF/data lengths are 0xffffffff.
    // A manually constructed seekable WAV would miss the reported failure.
    let ffmpeg=std::env::var_os("MEETILY_FFMPEG_BIN").unwrap_or_else(||"ffmpeg".into());
    let generated=Command::new(ffmpeg).args(["-nostdin","-v","error","-f","lavfi","-i","sine=frequency=220:duration=3","-ac","1","-ar","16000","-f","wav","pipe:1"]).output().unwrap();
    assert!(generated.status.success());let wav=generated.stdout;
    let mut command = Command::new(executable);
    command
        .args(["--meetily-voice-embed", &models])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    let mut child = command.spawn().unwrap();
    child.stdin.take().unwrap().write_all(&wav).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let result: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(result["executionProvider"], "CPUExecutionProvider");
    assert_eq!(result["gpu"], false);
    assert_eq!(result["model"], "wespeaker-resnet34-LM/lda-128");
    let vector = result["embedding"].as_array().unwrap();
    assert_eq!(vector.len(), 128);
    let norm = vector
        .iter()
        .map(|v| v.as_f64().filter(|n| n.is_finite()).unwrap().powi(2))
        .sum::<f64>();
    assert!((norm - 1.).abs() < 1e-4);
}
