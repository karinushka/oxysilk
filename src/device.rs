use crate::traits::{InputSource, OutputSink};
use evdev::uinput::VirtualDevice;
use evdev::{AttributeSet, Device, KeyCode};
use std::error::Error;
use std::fs;
use std::io;

use nix::poll::{PollFd, PollFlags, PollTimeout, poll};
use std::os::unix::io::{AsRawFd, BorrowedFd};

pub struct EvdevInputSource(pub Device);

impl InputSource for EvdevInputSource {
    fn fetch_events(&mut self) -> io::Result<Vec<evdev::InputEvent>> {
        let fd = self.0.as_raw_fd();
        // Safety: The file descriptor is owned by self.0 and remains valid for the duration of the call.
        let borrowed_fd = unsafe { BorrowedFd::borrow_raw(fd) };
        let mut fds = [PollFd::new(borrowed_fd, PollFlags::POLLIN)];

        // Wait for 1 second for events
        match poll(&mut fds, PollTimeout::try_from(1000).unwrap()) {
            Ok(0) => Ok(Vec::new()), // Timeout
            Ok(_) => Ok(self.0.fetch_events()?.collect()),
            Err(nix::errno::Errno::EINTR) => Ok(Vec::new()), // Interrupted
            Err(e) => Err(io::Error::from_raw_os_error(e as i32)),
        }
    }
}

pub struct UinputOutputSink(pub VirtualDevice);

impl OutputSink for UinputOutputSink {
    fn emit(&mut self, events: &[evdev::InputEvent]) -> io::Result<()> {
        self.0.emit(events)
    }
}

pub fn find_orbweaver() -> Result<Device, Box<dyn Error>> {
    // Try /dev/input/by-id first as it's more specific
    let by_id_path = "/dev/input/by-id";
    if let Ok(entries) = fs::read_dir(by_id_path) {
        for entry in entries {
            let entry = entry?;
            let path = entry.path();
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");

            if name.contains("Razer_Orbweaver") && name.ends_with("Chroma-event-kbd") {
                return Ok(Device::open(&path)?);
            }
        }
    }

    // Fallback to searching all event devices in /dev/input
    let entries =
        fs::read_dir("/dev/input").map_err(|e| format!("Failed to read /dev/input: {}", e))?;

    for entry in entries {
        let entry = entry?;
        let path = entry.path();

        // Only look at event* files
        if path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|s| s.starts_with("event"))
            && let Ok(device) = Device::open(&path)
            && let Some(name) = device.name()
            // This is less precise but might work for older models or different drivers
            && name.contains("Razer Orbweaver")
        {
            return Ok(device);
        }
    }

    Err(
        "Razer Orbweaver device not found. Check permissions or if the device is plugged in."
            .into(),
    )
}

pub fn setup_uinput() -> Result<VirtualDevice, Box<dyn Error>> {
    let mut keys = AttributeSet::<KeyCode>::new();

    // Register a broad range of keys.
    // KeyCode(0) to KeyCode(0x2ff) covers most standard keys.
    for i in 0..0x2ff {
        keys.insert(KeyCode(i));
    }

    let device = VirtualDevice::builder()?
        .name("Orbweaver Virtual Remapper")
        .with_keys(&keys)?
        .build()
        .map_err(|e| {
            format!(
                "Failed to create uinput device: {}. Do you have permissions for /dev/uinput?",
                e
            )
        })?;

    Ok(device)
}
