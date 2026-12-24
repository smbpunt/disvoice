use std::sync::mpsc::Sender;

use super::{Access, CameraEvent, CameraInfo};

pub struct Camera;

pub fn list() -> Result<Vec<CameraInfo>, String> {
    Ok(Vec::new())
}
pub fn access() -> Access {
    Access::Unknown
}
pub fn ask(done: impl Fn(bool) + Send + 'static) {
    done(false);
}
pub fn state(_: &str) -> String {
    String::new()
}
pub fn open_settings() {}
impl Camera {
    pub fn open(_: &str, _: (u32, u32), _: f64, _: Sender<CameraEvent>) -> Result<(Self, String), String> {
        Err("no camera here".into())
    }
}
