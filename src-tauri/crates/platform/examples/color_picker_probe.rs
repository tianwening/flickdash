//! Manual probe for the color picker capture path.
//!
//! Run with `cargo run -p flickdash-platform --example color_picker_probe`
//! from a terminal with screen recording permission. It samples for a few
//! seconds and prints the color under the pointer, so the capture can be
//! checked without the application window.

use std::time::{Duration, Instant};

use flickdash_platform::screen_capture::{ensure_supported, Session};

fn main() {
    if let Err(error) = ensure_supported() {
        println!("probe: not available: {error:?}");
        return;
    }
    let session = match Session::start(7) {
        Ok(session) => session,
        Err(error) => {
            println!("probe: start failed: {error:?}");
            return;
        }
    };
    println!("probe: session started");
    let start = Instant::now();
    let mut samples = 0;
    while start.elapsed() < Duration::from_secs(5) {
        let pointer = session.pointer();
        if let Some(sample) = session.latest_sample(7) {
            samples += 1;
            if samples <= 3 || samples % 30 == 0 {
                let offset = (sample.hotspot_y * sample.width + sample.hotspot_x) * 4;
                let pixel = &sample.rgba[offset..offset + 4];
                let pointer = pointer.map(|point| (point.x, point.y));
                println!(
                    "probe: pointer={pointer:?} sample={}x{} hotspot=({},{}) rgb=({},{},{}) t={:?}",
                    sample.width,
                    sample.height,
                    sample.hotspot_x,
                    sample.hotspot_y,
                    pixel[0],
                    pixel[1],
                    pixel[2],
                    start.elapsed()
                );
            }
        }
        std::thread::sleep(Duration::from_millis(33));
    }
    println!("probe: {samples} samples");
    session.stop();
    println!("probe: stopped");
}
