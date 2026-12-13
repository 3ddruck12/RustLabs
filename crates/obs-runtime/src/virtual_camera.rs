//! Linux virtual camera output backed by v4l2loopback.
//!
//! libobs does not ship an output plugin for v4l2loopback in the bundled
//! runtime, so RustLabs registers a raw-video callback and writes YUYV frames
//! to a loopback device. The device must already exist, for example:
//!
//! ```text
//! sudo modprobe v4l2loopback exclusive_caps=1 card_label="RustLabs Camera"
//! ```
//!
//! On other platforms the module exposes empty/erroring stubs so the desktop
//! crate keeps compiling unchanged.

#[cfg_attr(feature = "specta", derive(specta::Type))]
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VirtualCameraDevice {
    pub path: String,
    pub name: String,
}

#[cfg(not(target_os = "linux"))]
pub fn list_devices() -> Vec<VirtualCameraDevice> {
    Vec::new()
}

#[cfg(not(target_os = "linux"))]
pub fn start(_device: &str) -> Result<(), String> {
    Err("The virtual camera is only available on Linux.".to_string())
}

#[cfg(not(target_os = "linux"))]
pub fn stop() {}

#[cfg(not(target_os = "linux"))]
pub fn is_active() -> bool {
    false
}

#[cfg(target_os = "linux")]
mod linux {
    use std::ffi::CString;
    use std::os::raw::{c_int, c_ulong, c_void};
    use std::sync::{Mutex, OnceLock};

    use super::VirtualCameraDevice;

    const WIDTH: u32 = 1280;
    const HEIGHT: u32 = 720;
    const BPP: u32 = 2;
    const YUYV: u32 = u32::from_le_bytes(*b"YUYV");

    // _IOWR('V', 5, struct v4l2_format) with a 208-byte format structure.
    const VIDIOC_S_FMT: c_ulong = 0xc0d0_5605;
    // _IOW('V', 18, int)
    const VIDIOC_STREAMON: c_ulong = 0x4004_5612;
    const V4L2_BUF_TYPE_VIDEO_OUTPUT: u32 = 2;
    const V4L2_FIELD_NONE: u32 = 1;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct PixFormat {
        width: u32,
        height: u32,
        pixelformat: u32,
        field: u32,
        bytesperline: u32,
        sizeimage: u32,
        colorspace: u32,
        priv_flags: u32,
        flags: u32,
        ycbcr_enc: u32,
        quantization: u32,
        xfer_func: u32,
    }

    #[repr(C)]
    union FormatUnion {
        pix: PixFormat,
        raw: [u8; 200],
        _align: *mut c_void,
    }

    #[repr(C)]
    struct Format {
        kind: u32,
        fmt: FormatUnion,
    }

    struct VirtualCamera {
        fd: c_int,
    }

    impl VirtualCamera {
        fn open(path: &str) -> Result<Self, String> {
            let path = CString::new(path)
                .map_err(|_| "The virtual camera path contains a null byte.".to_string())?;
            // SAFETY: the path is a valid C string and the flags are constants.
            let fd = unsafe { libc::open(path.as_ptr(), libc::O_RDWR | libc::O_CLOEXEC) };
            if fd < 0 {
                return Err(format!(
                    "Could not open the virtual camera device: {}",
                    std::io::Error::last_os_error()
                ));
            }

            let mut format = Format {
                kind: V4L2_BUF_TYPE_VIDEO_OUTPUT,
                fmt: FormatUnion {
                    pix: PixFormat {
                        width: WIDTH,
                        height: HEIGHT,
                        pixelformat: YUYV,
                        field: V4L2_FIELD_NONE,
                        bytesperline: WIDTH * BPP,
                        sizeimage: WIDTH * HEIGHT * BPP,
                        colorspace: 8,
                        priv_flags: 0,
                        flags: 0,
                        ycbcr_enc: 0,
                        quantization: 0,
                        xfer_func: 0,
                    },
                },
            };
            // SAFETY: `format` is a valid v4l2_format buffer for this ioctl.
            let result = unsafe { libc::ioctl(fd, VIDIOC_S_FMT, &mut format) };
            if result < 0 {
                let error = std::io::Error::last_os_error();
                // SAFETY: the descriptor was opened above.
                unsafe { libc::close(fd) };
                return Err(format!("Could not configure the virtual camera: {error}"));
            }

            let kind = V4L2_BUF_TYPE_VIDEO_OUTPUT;
            // SAFETY: v4l2loopback accepts STREAMON after S_FMT; some older
            // kernels do not require it, so a failure here is not fatal.
            unsafe {
                libc::ioctl(fd, VIDIOC_STREAMON, &kind);
            }

            Ok(Self { fd })
        }

        fn write(&self, frame: &[u8], linesize: usize) -> std::io::Result<()> {
            let row = (WIDTH * BPP) as usize;
            if linesize == row {
                write_all(self.fd, frame)?;
                return Ok(());
            }
            let mut packed = Vec::with_capacity(row * HEIGHT as usize);
            for line in frame.chunks(linesize).take(HEIGHT as usize) {
                let take = line.len().min(row);
                packed.extend_from_slice(&line[..take]);
                packed.resize(packed.len() + row - take, 0);
            }
            write_all(self.fd, &packed)
        }
    }

    impl Drop for VirtualCamera {
        fn drop(&mut self) {
            // SAFETY: the descriptor is owned by this value.
            unsafe { libc::close(self.fd) };
        }
    }

    fn write_all(fd: c_int, mut data: &[u8]) -> std::io::Result<()> {
        while !data.is_empty() {
            // SAFETY: `data` is a valid slice for the duration of the call.
            let written = unsafe { libc::write(fd, data.as_ptr() as *const c_void, data.len()) };
            if written < 0 {
                let error = std::io::Error::last_os_error();
                if error.kind() == std::io::ErrorKind::Interrupted {
                    continue;
                }
                return Err(error);
            }
            if written == 0 {
                return Err(std::io::Error::from(std::io::ErrorKind::WriteZero));
            }
            data = &data[written as usize..];
        }
        Ok(())
    }

    fn slot() -> &'static Mutex<Option<VirtualCamera>> {
        static SLOT: OnceLock<Mutex<Option<VirtualCamera>>> = OnceLock::new();
        SLOT.get_or_init(|| Mutex::new(None))
    }

    unsafe extern "C" fn raw_video_callback(_param: *mut c_void, frame: *mut libobs::video_data) {
        if frame.is_null() {
            return;
        }
        // SAFETY: libobs owns `frame` for the duration of the callback.
        let frame = unsafe { &*frame };
        let data = frame.data[0];
        if data.is_null() {
            return;
        }
        let linesize = frame.linesize[0] as usize;
        if linesize == 0 {
            return;
        }
        let len = linesize.saturating_mul(HEIGHT as usize);
        // SAFETY: the callback guarantees `data` points at `linesize * height` bytes.
        let bytes = unsafe { std::slice::from_raw_parts(data, len) };
        let Ok(mut guard) = slot().try_lock() else {
            return;
        };
        if let Some(camera) = guard.as_mut() {
            let _ = camera.write(bytes, linesize);
        }
    }

    pub fn list_devices() -> Vec<VirtualCameraDevice> {
        let mut devices = Vec::new();
        for index in 0..64 {
            let path = format!("/dev/video{index}");
            let name_path = format!("/sys/class/video4linux/video{index}/name");
            let Ok(name) = std::fs::read_to_string(name_path) else {
                continue;
            };
            let name = name.trim().to_string();
            let lower = name.to_ascii_lowercase();
            if !lower.contains("loopback") && !lower.contains("dummy video") {
                continue;
            }
            devices.push(VirtualCameraDevice { path, name });
        }
        devices
    }

    pub fn start(device: &str) -> Result<(), String> {
        let mut guard = slot()
            .lock()
            .map_err(|_| "The virtual camera state is unavailable.".to_string())?;
        if guard.is_some() {
            return Err("The virtual camera is already running.".to_string());
        }
        let camera = VirtualCamera::open(device)?;
        *guard = Some(camera);

        let conversion = libobs::video_scale_info {
            format: libobs::video_format_VIDEO_FORMAT_YUY2,
            width: WIDTH,
            height: HEIGHT,
            range: libobs::video_range_type_VIDEO_RANGE_DEFAULT,
            colorspace: libobs::video_colorspace_VIDEO_CS_DEFAULT,
        };
        // SAFETY: the conversion is copied by libobs and the callback is a
        // process-lifetime function.
        unsafe {
            libobs::obs_add_raw_video_callback(
                &conversion,
                Some(raw_video_callback),
                std::ptr::null_mut(),
            );
        }
        Ok(())
    }

    pub fn stop() {
        // SAFETY: removes the exact callback registered in `start`.
        unsafe {
            libobs::obs_remove_raw_video_callback(Some(raw_video_callback), std::ptr::null_mut());
        }
        if let Ok(mut guard) = slot().lock() {
            drop(guard.take());
        }
    }

    pub fn is_active() -> bool {
        slot().lock().map(|guard| guard.is_some()).unwrap_or(false)
    }
}

#[cfg(target_os = "linux")]
pub use linux::{is_active, list_devices, start, stop};
