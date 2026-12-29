use super::{ScreenError, ScreenPoint, ScreenSample};

pub struct Session;

pub fn ensure_supported() -> Result<(), ScreenError> {
    Err(ScreenError::Unsupported)
}

impl Session {
    pub fn start(_radius: u32) -> Result<Self, ScreenError> {
        Err(ScreenError::Unsupported)
    }

    pub fn pointer(&self) -> Option<ScreenPoint> {
        None
    }

    pub fn latest_sample(&self, _radius: u32) -> Option<ScreenSample> {
        None
    }

    pub fn move_pointer(&self, _dx: i32, _dy: i32) -> Option<ScreenPoint> {
        None
    }

    pub fn freeze(&self) -> Result<(), ScreenError> {
        Err(ScreenError::Unsupported)
    }

    pub fn resume(&self) {}

    pub fn is_frozen(&self) -> bool {
        false
    }

    pub fn stop(&self) {}
}
