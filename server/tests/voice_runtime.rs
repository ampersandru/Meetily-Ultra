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
    let samples = (0..48000)
        .map(|i| ((i as f64 * 220. * std::f64::consts::TAU / 16000.).sin() * 8000.) as i16)
        .collect::<Vec<_>>();
    let size = (samples.len() * 2) as u32;
    let mut wav = vec![];
    wav.extend(b"RIFF");
    wav.extend((size + 36).to_le_bytes());
    wav.extend(b"WAVEfmt ");
    wav.extend(16u32.to_le_bytes());
    wav.extend(1u16.to_le_bytes());
    wav.extend(1u16.to_le_bytes());
    wav.extend(16000u32.to_le_bytes());
    wav.extend(32000u32.to_le_bytes());
    wav.extend(2u16.to_le_bytes());
    wav.extend(16u16.to_le_bytes());
    wav.extend(b"data");
    wav.extend(size.to_le_bytes());
    for s in samples {
        wav.extend(s.to_le_bytes());
    }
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
