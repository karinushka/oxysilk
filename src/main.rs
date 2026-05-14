mod config;
mod device;
mod engine;
mod traits;

use crate::config::Action;
use crate::device::{EvdevInputSource, UinputOutputSink};
use crate::engine::RemapperEngine;
use evdev::KeyCode;
use notify::{RecursiveMode, Watcher};
use std::collections::HashMap;
use std::error::Error;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};

use clap::Parser;

#[derive(Parser, Debug)]
#[command(author, version, about = "Razer Orbweaver Remapper Service", long_about = None)]
struct Cli {
    /// Path to the configuration file
    #[arg(short, long, default_value = "oxysilk.toml")]
    config: String,

    /// Optional path to the physical device (e.g. /dev/input/event15)
    #[arg(value_name = "DEVICE")]
    device: Option<String>,

    /// List all valid key names for the configuration file and exit
    #[arg(long)]
    list_keys: bool,
}

fn main() -> Result<(), Box<dyn Error>> {
    let cli = Cli::parse();

    if cli.list_keys {
        println!("Supported Key Names (for oxysilk.toml):");
        println!("------------------------------------");
        // Iterate through common KeyCode range
        for i in 0..=0x2ff {
            let kc = KeyCode(i);
            let s = format!("{:?}", kc);
            // evdev's Debug impl for KeyCode returns the name (e.g. "KEY_A")
            // if it's known, or "KeyCode(xxx)" if unknown.
            if !s.starts_with("KeyCode(") {
                println!("{}", s);
            }
        }
        return Ok(());
    }

    println!("Starting oxysilk...");

    // Load configuration
    let config_path = cli.config;
    let absolute_config_path = Path::new(&config_path).canonicalize()?;
    let config = config::Config::load(&absolute_config_path);
    let mappings = config.resolve_mappings();
    println!("Loaded {} layers from {}.", mappings.len(), config_path);
    let shared_mappings: Arc<RwLock<HashMap<u8, HashMap<KeyCode, Action>>>> =
        Arc::new(RwLock::new(mappings));

    // Setup hot-reloading
    let shared_mappings_for_watcher = Arc::clone(&shared_mappings);
    let config_path_for_watcher = absolute_config_path.clone();
    let mut watcher =
        notify::recommended_watcher(move |res: notify::Result<notify::Event>| match res {
            Ok(event) => {
                if event.paths.iter().any(|p| p == &config_path_for_watcher) {
                    // Some editors use atomic saves (Rename or Create)
                    if event.kind.is_modify() || event.kind.is_create() {
                        println!(
                            "Configuration change detected in {}. Reloading...",
                            config_path_for_watcher.display()
                        );
                        let new_config = config::Config::load(&config_path_for_watcher);
                        let new_mappings = new_config.resolve_mappings();
                        let layer_count = new_mappings.len();
                        if let Ok(mut mappings) = shared_mappings_for_watcher.write() {
                            *mappings = new_mappings;
                            println!("Configuration reloaded. {} layers active.", layer_count);
                        }
                    }
                }
            }
            Err(e) => println!("Watcher error: {:?}", e),
        })?;

    let config_parent = absolute_config_path
        .parent()
        .ok_or("Failed to get config directory")?;
    watcher.watch(config_parent, RecursiveMode::NonRecursive)?;


    // Setup signal handling
    let running = Arc::new(AtomicBool::new(true));
    let r = Arc::clone(&running);
    ctrlc::set_handler(move || {
        println!("\nReceived shutdown signal...");
        r.store(false, Ordering::SeqCst);
    })?;

    // Discover or open physical device
    let mut physical_device = if let Some(path) = cli.device {
        println!("Using physical device from path: {}", path);
        evdev::Device::open(path)?
    } else {
        device::find_orbweaver()?
    };

    println!(
        "Found physical device: {}",
        physical_device.name().unwrap_or("Unknown")
    );

    // Grab the physical device for exclusive access
    physical_device.grab().map_err(|e| {
        format!(
            "Failed to grab physical device: {}. Is another process using it?",
            e
        )
    })?;
    println!("Physical device grabbed.");
    println!("Using configuration from: {}", config_path);

    // Setup virtual device for remapping
    let virtual_device = device::setup_uinput()?;
    println!("Virtual device 'Orbweaver Virtual Remapper' created.");

    let input = EvdevInputSource(physical_device);
    let output = UinputOutputSink(virtual_device);
    let mut engine = RemapperEngine::new(input, output, shared_mappings);

    println!("Initialization complete. Ready to remap.");

    while running.load(Ordering::SeqCst) {
        if let Err(e) = engine.step() {
            if e.kind() == std::io::ErrorKind::Interrupted {
                continue;
            }
            return Err(format!("Error during remapping: {}", e).into());
        }
    }

    println!("Cleaning up and exiting...");
    engine.cleanup()?;

    Ok(())
}
