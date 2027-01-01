//! A Steam Controller that is not there: made up inside the runner's own SDL, so that everything from SDL on sees one.
//! For tests only.

use std::ffi::{CStr, c_char, c_void};

/// `SDL_VirtualJoystickDesc` of SDL 3.
#[repr(C)]
struct About {
    version: u32,
    kind: u16,
    padding: u16,
    vendor: u16,
    product: u16,
    axes: u16,
    buttons: u16,
    balls: u16,
    hats: u16,
    touchpads: u16,
    sensors: u16,
    padding2: [u16; 2],
    button_mask: u32,
    axis_mask: u32,
    name: *const c_char,
    lists: [*const c_void; 3],
    calls: [*const c_void; 8],
}

const _: () = assert!(size_of::<About>() == 136);

pub struct Pad {
    #[cfg_attr(not(test), expect(dead_code))]
    pub id: u32,
    joystick: usize,
    set_button: extern "C" fn(*mut c_void, i32, bool) -> bool,
    set_axis: extern "C" fn(*mut c_void, i32, i16) -> bool,
}

impl Pad {
    /// None without an SDL in the process, or when it refuses.
    pub fn attach() -> Option<Pad> {
        unsafe {
            let name: Vec<u16> = "SDL3.dll\0".encode_utf16().collect();
            let sdl = GetModuleHandleW(name.as_ptr());
            if sdl.is_null() {
                return None;
            }
            let find = |name: &CStr| Some(GetProcAddress(sdl, name.as_ptr())).filter(|found| !found.is_null());
            let attach: extern "C" fn(*const About) -> u32 = std::mem::transmute(find(c"SDL_AttachVirtualJoystick")?);
            let open: extern "C" fn(u32) -> *mut c_void = std::mem::transmute(find(c"SDL_OpenJoystick")?);
            // A gamepad by its type; Valve's Steam Controller of 2026 by its numbers.
            let about = About { version: size_of::<About>() as u32, kind: 1, padding: 0, vendor: 0x28DE, product: 0x1302, axes: 6, buttons: 15, balls: 0, hats: 0, touchpads: 0, sensors: 0, padding2: [0; 2], button_mask: 0x7FFF, axis_mask: 0x3F, name: c"Steam Controller".as_ptr(), lists: [std::ptr::null(); 3], calls: [std::ptr::null(); 8] };
            let id = attach(&about);
            let joystick = if id == 0 { std::ptr::null_mut() } else { open(id) };
            if joystick.is_null() {
                return None;
            }
            let pad = Pad { id, joystick: joystick as usize, set_button: std::mem::transmute::<*mut c_void, extern "C" fn(*mut c_void, i32, bool) -> bool>(find(c"SDL_SetJoystickVirtualButton")?), set_axis: std::mem::transmute::<*mut c_void, extern "C" fn(*mut c_void, i32, i16) -> bool>(find(c"SDL_SetJoystickVirtualAxis")?) };
            // Triggers at rest stand at the lowest.
            pad.axis(4, i16::MIN);
            pad.axis(5, i16::MIN);
            Some(pad)
        }
    }

    pub fn button(&self, number: i32, down: bool) {
        (self.set_button)(self.joystick as *mut c_void, number, down);
    }

    pub fn axis(&self, number: i32, value: i16) {
        (self.set_axis)(self.joystick as *mut c_void, number, value);
    }
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleW(name: *const u16) -> *mut c_void;
    fn GetProcAddress(module: *mut c_void, name: *const c_char) -> *mut c_void;
}
