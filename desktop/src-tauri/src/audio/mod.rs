//! Sound output (M8 C8.1b; design note 1 §6): the host's output device, the only code that links an audio output
//! library. The executor starts with no device; [`crate::host`] gives it [`DeviceOut`], which opens nothing until the
//! first playback with sound to hear. On systems without a device build the executor keeps its silent output.

#[cfg(any(windows, target_os = "macos"))]
mod device;

#[cfg(any(windows, target_os = "macos"))]
pub use device::DeviceOut;

/// The output the host gives the executor (`None`: it keeps its silent one).
#[must_use]
pub fn output() -> Option<Box<dyn tt_audio::output::AudioOut>> {
    #[cfg(any(windows, target_os = "macos"))]
    {
        Some(Box::new(DeviceOut::default()))
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        None
    }
}
