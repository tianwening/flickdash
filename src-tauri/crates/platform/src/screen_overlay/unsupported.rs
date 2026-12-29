use std::sync::mpsc::Sender;

use super::{OverlayEvent, Scene};
use crate::screen_capture::ScreenError;

pub struct Overlay;

pub fn prepare_helper() -> Result<(), ScreenError> {
    Err(ScreenError::Unsupported)
}

pub fn run_helper_loop() {}

pub fn finish_helper() {}

pub fn allow_helper_foreground(_process_id: u32) {}

impl Overlay {
    pub fn show(_sender: Sender<OverlayEvent>) -> Result<Self, ScreenError> {
        Err(ScreenError::Unsupported)
    }

    pub fn update(&self, _scene: Scene) {}

    pub fn hide(&self) {}

    pub fn clear(&self) {}

    pub fn poll(&self) {}
}
