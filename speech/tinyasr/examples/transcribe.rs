//! Synthetic/consented fixture qualification; never commit model/audio files.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 3 {
        return Err("usage: transcribe MODEL_DIRECTORY MONO_16KHZ_WAV".into());
    }
    let root = std::path::PathBuf::from(&args[1]);
    if !meetily_tinyasr::ready(&root) {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?
            .block_on(meetily_tinyasr::download(root.clone()))?;
    }
    let samples = meetily_tinyasr::pcm_wav(&std::fs::read(&args[2])?)?;
    let engine = meetily_tinyasr::Engine::load(&root)?;
    let words = engine.transcribe(&samples, "en")?;
    println!(
        "{}",
        words
            .iter()
            .map(|w| w.text.as_str())
            .collect::<Vec<_>>()
            .join(" ")
    );
    Ok(())
}
