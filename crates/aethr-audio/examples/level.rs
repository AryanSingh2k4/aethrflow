//! Diagnostic: list capture devices, record 1.5 s from the default one, and
//! print the peak/RMS so a silent microphone is obvious.
//!
//! `cargo run -p aethr-audio --example level`

fn main() {
    match aethr_audio::list_devices() {
        Ok(devices) if devices.is_empty() => println!("no input devices"),
        Ok(devices) => {
            for d in devices {
                println!(
                    "{} | {} | default={} | {} Hz / {} ch",
                    d.id, d.name, d.is_default, d.sample_rate, d.channels
                );
            }
        }
        Err(e) => println!("device enumeration failed: {e}"),
    }

    let wanted = std::env::args().nth(1);
    let mut capture = match &wanted {
        Some(id) => aethr_audio::Capture::with_device(id),
        None => aethr_audio::Capture::new(),
    }
    .map_err(|e| {
        println!("capture open failed: {e}");
        e
    });
    let mut capture = match capture {
        Ok(c) => c,
        Err(_) => return,
    };

    if let Err(e) = capture.start() {
        println!("capture start failed: {e}");
        return;
    }
    std::thread::sleep(std::time::Duration::from_millis(1500));

    match capture.stop() {
        Ok(rec) => {
            let peak = rec.samples.iter().fold(0f32, |m, x| m.max(x.abs()));
            let rms = (rec.samples.iter().map(|x| x * x).sum::<f32>()
                / rec.samples.len().max(1) as f32)
                .sqrt();
            println!(
                "recorded {} samples at {} Hz ({} ms), peak {:.4}, rms {:.4}",
                rec.samples.len(),
                rec.device_rate,
                rec.duration_ms,
                peak,
                rms
            );
            if peak <= 0.0001 {
                println!("SILENT — the device opened but delivered no audio");
            }
        }
        Err(e) => println!("capture stop failed: {e}"),
    }
}
