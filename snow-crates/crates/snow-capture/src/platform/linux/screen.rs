//! Monitor capture through `GetImage` on the RandR root window.

use x11rb::connection::Connection;
use x11rb::image::{BitsPerPixel, Image};
use x11rb::protocol::xproto::{ConnectionExt as _, ImageFormat};

use crate::backend::{CaptureBackendKind, MonitorCapturer};
use crate::error::{CaptureError, CaptureResult};
use crate::frame::Frame;
use crate::monitor::MonitorId;

use super::monitor::{connect, screen, x11_error};

pub(crate) struct MonitorCapturerX11 {
    connection: x11rb::rust_connection::RustConnection,
    root: x11rb::protocol::xproto::Window,
    origin_x: i16,
    origin_y: i16,
    width: u16,
    height: u16,
}

impl MonitorCapturerX11 {
    pub(crate) fn create(monitor: &MonitorId) -> CaptureResult<Box<dyn MonitorCapturer>> {
        let bounds = monitor
            .desktop_geometry()
            .ok_or_else(|| CaptureError::InvalidTarget("monitor has no RandR geometry".into()))?;
        // GetImage coordinates are relative to the drawable, and the root window
        // already carries the desktop offset, so the origin is used verbatim.
        let origin_x = i16::try_from(bounds.x as i64).map_err(|_| CaptureError::BufferOverflow)?;
        let origin_y = i16::try_from(bounds.y as i64).map_err(|_| CaptureError::BufferOverflow)?;
        let width = u16::try_from(bounds.pixel_width).map_err(|_| CaptureError::BufferOverflow)?;
        let height =
            u16::try_from(bounds.pixel_height).map_err(|_| CaptureError::BufferOverflow)?;
        let (connection, screen_index) = connect()?;
        let root = screen(&connection, screen_index)?.root;
        Ok(Box::new(Self {
            connection,
            root,
            origin_x,
            origin_y,
            width,
            height,
        }))
    }
}

impl MonitorCapturer for MonitorCapturerX11 {
    fn backend_kind(&self) -> CaptureBackendKind {
        CaptureBackendKind::X11
    }

    fn retained_target_info(&self) -> Option<crate::CaptureTargetInfo> {
        Some(super::target_info(
            i32::from(self.origin_x),
            i32::from(self.origin_y),
            u32::from(self.width),
            u32::from(self.height),
        ))
    }

    fn capture(&mut self, reuse: Option<Frame>) -> CaptureResult<Frame> {
        let _ = reuse;
        if self.width == 0 || self.height == 0 {
            return Err(CaptureError::InvalidConfig(
                "monitor has no capture area".into(),
            ));
        }
        let reply = self
            .connection
            .get_image(
                ImageFormat::Z_PIXMAP,
                self.root,
                self.origin_x,
                self.origin_y,
                self.width,
                self.height,
                !0,
            )
            .map_err(x11_error)?
            .reply()
            .map_err(x11_error)?;
        let image = Image::get_from_reply(self.connection.setup(), self.width, self.height, reply)
            .map_err(|error| CaptureError::platform(anyhow::anyhow!("get_image reply: {error}")))?;
        let native = image.native(self.connection.setup()).map_err(|error| {
            CaptureError::platform(anyhow::anyhow!("image conversion: {error}"))
        })?;
        let rgba = to_rgba(&native)?;
        Frame::from_rgba8(u32::from(self.width), u32::from(self.height), rgba)
    }
}

/// Converts the native ZPixmap layout into RGBA8.
///
/// A 32-bit TrueColor visual stores one channel per byte with the byte order
/// reported by `byte_order`; the fourth byte is unused padding on the root
/// window and becomes opaque alpha.
fn to_rgba(image: &Image<'_>) -> CaptureResult<Vec<u8>> {
    let width = usize::from(image.width());
    let height = usize::from(image.height());
    let data = image.data();
    // Only 32-bit TrueColor visuals are handled; the width-only layouts would
    // each need their own unpacking and no modern desktop session uses them.
    let bytes_per_pixel = match image.bits_per_pixel() {
        BitsPerPixel::B32 => 4,
        other => {
            return Err(CaptureError::UnsupportedFormat(format!(
                "X11 pixel layout {other:?} is not supported; a 32-bit TrueColor visual is required"
            )));
        }
    };
    let stride = width * bytes_per_pixel;
    let needed = stride * height;
    if data.len() < needed {
        return Err(CaptureError::platform(anyhow::anyhow!(
            "X11 image buffer is {} bytes, expected {needed}",
            data.len()
        )));
    }
    let mut rgba = vec![0u8; width * height * 4];
    let little_endian = matches!(image.byte_order(), x11rb::image::ImageOrder::LsbFirst);
    for row in 0..height {
        let line = &data[row * stride..(row + 1) * stride];
        for column in 0..width {
            let source = &line[column * 4..column * 4 + 4];
            let target = &mut rgba[(row * width + column) * 4..(row * width + column) * 4 + 4];
            // On a little-endian client the 32-bit pixel is stored B,G,R,X.
            if little_endian {
                target[0] = source[2];
                target[1] = source[1];
                target[2] = source[0];
            } else {
                target[0] = source[1];
                target[1] = source[2];
                target[2] = source[3];
            }
            target[3] = 0xff;
        }
    }
    Ok(rgba)
}
