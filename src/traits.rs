use evdev::InputEvent;
use std::io;

#[cfg_attr(test, mockall::automock)]
pub trait InputSource {
    fn fetch_events(&mut self) -> io::Result<Vec<InputEvent>>;
}

#[cfg_attr(test, mockall::automock)]
pub trait OutputSink {
    fn emit(&mut self, events: &[InputEvent]) -> io::Result<()>;
}
