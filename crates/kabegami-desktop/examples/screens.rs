//! Tries the platform layer by hand.
//!
//! ```text
//! cargo run -p kabegami-desktop --example screens                 # list screens and conditions
//! cargo run -p kabegami-desktop --example screens -- set <image>... # one image per screen
//! cargo run -p kabegami-desktop --example screens -- span <image>  # one image across all
//! cargo run -p kabegami-desktop --example screens -- transition <image>... # like set, smoothly
//! cargo run -p kabegami-desktop --example screens -- frame-time <from> <to>  # cost of a frame
//! cargo run -p kabegami-desktop --example screens -- stop-slideshow <image>
//! cargo run -p kabegami-desktop --example screens -- watch <secs>  # print system events
//! ```

use std::path::PathBuf;
use std::time::{Duration, Instant};

use kabegami_desktop::transition::Develop;

fn main() {
    // Tauri apps are per-monitor DPI aware; this example has to ask for it to see real pixels.
    #[cfg(windows)]
    unsafe {
        use windows::Win32::UI::HiDpi::{
            DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
        };
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }

    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "debug".into()),
        )
        .without_time()
        .init();

    let desktop = kabegami_desktop::platform();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let monitors = desktop.monitors().expect("cannot list the screens");
    match args.first().map(String::as_str) {
        None => {
            for m in &monitors {
                println!("{}x{} at ({}, {})  {}", m.width, m.height, m.x, m.y, m.id);
            }
            println!("slideshow on: {:?}", desktop.slideshow_on());
            println!("{:?}", desktop.conditions());
            #[cfg(target_os = "macos")]
            for (id, picture) in kabegami_desktop::macos::current() {
                println!("{id} shows {}", picture.display());
            }
        }
        Some("set") => {
            let images: Vec<PathBuf> = args[1..].iter().map(PathBuf::from).collect();
            assert!(!images.is_empty(), "give at least one image");
            let pictures: Vec<(String, PathBuf)> = monitors
                .iter()
                .zip(images.iter().cycle())
                .map(|(m, i)| (m.id.clone(), i.clone()))
                .collect();
            desktop
                .set_wallpapers(&pictures)
                .expect("cannot set the wallpapers");
            println!("done; slideshow on: {:?}", desktop.slideshow_on());
        }
        Some("transition") => {
            let images: Vec<PathBuf> = args[1..].iter().map(PathBuf::from).collect();
            assert!(!images.is_empty(), "give at least one image");
            let pictures: Vec<(String, PathBuf)> = monitors
                .iter()
                .zip(images.iter().cycle())
                .map(|(m, i)| (m.id.clone(), i.clone()))
                .collect();
            let started = Instant::now();
            desktop
                .set_wallpapers_with_transition(&pictures, Duration::from_millis(1600))
                .expect("cannot set the wallpapers");
            println!("done in {:.2} s", started.elapsed().as_secs_f32());
        }
        Some("frame-time") => {
            let started = Instant::now();
            let develop = Develop::open(args[1].as_ref(), args[2].as_ref(), 1920, 1080)
                .expect("cannot read the pictures");
            println!("prepared in {} ms", started.elapsed().as_millis());
            let mut frame = vec![0u8; 1920 * 1080 * 4];
            let started = Instant::now();
            for step in 0..60 {
                develop.frame(step as f32 / 59.0, &mut frame);
            }
            println!(
                "one 1920x1080 frame: {:.2} ms",
                started.elapsed().as_secs_f64() * 1000.0 / 60.0
            );
        }
        Some("stop-slideshow") => {
            desktop
                .stop_slideshow(&PathBuf::from(&args[1]))
                .expect("cannot stop the slideshow");
            println!("done; slideshow on: {:?}", desktop.slideshow_on());
        }
        Some("span") => {
            desktop
                .set_span(&PathBuf::from(&args[1]))
                .expect("cannot span the wallpaper");
            println!("done");
        }
        Some("watch") => {
            let secs: u64 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(30);
            let _watcher = desktop
                .watch(Box::new(|event| println!("event: {event:?}")))
                .expect("cannot watch system events");
            println!("watching for {secs} s: lock and unlock (Win+L), plug a screen, sleep...");
            std::thread::sleep(Duration::from_secs(secs));
        }
        Some(other) => eprintln!("unknown command {other}"),
    }
}
