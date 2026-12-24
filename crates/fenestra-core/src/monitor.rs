//! Handles monitors DUH

#[derive(Debug)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

#[derive(Debug)]
pub struct MonitorId(pub *mut core::ffi::c_void);

#[derive(Debug)]
pub struct Monitor {
    pub id: MonitorId,
    pub rect: Rect,
    pub work_area: Rect,
    pub dpi: u32,                // is that gud?
    pub primary_flag: [u16; 32], // dont know wtf this is
}
