//! Monitor enumeration through RandR CRTC/output geometry.

use x11rb::connection::Connection;
use x11rb::protocol::randr::{self, ConnectionExt as _};
use x11rb::protocol::xproto::Screen;

use crate::error::{CaptureError, CaptureResult};
use crate::monitor::MonitorId;

use super::desktop_geometry;

/// Connects to the display named by `DISPLAY`. A missing display is a normal
/// headless situation, so it maps to a platform error rather than a panic.
pub(super) fn connect() -> CaptureResult<(x11rb::rust_connection::RustConnection, usize)> {
    let (connection, screen) = x11rb::connect(None).map_err(|error| {
        CaptureError::platform(anyhow::anyhow!(
            "cannot connect to the X11 display: {error}"
        ))
    })?;
    Ok((connection, screen))
}

pub(super) fn screen(connection: &impl Connection, index: usize) -> CaptureResult<&Screen> {
    connection
        .setup()
        .roots
        .get(index)
        .ok_or_else(|| CaptureError::platform(anyhow::anyhow!("X11 screen {index} is missing")))
}

/// Enumerates active CRTCs and reports each as a monitor in desktop pixels.
pub(crate) fn enumerate() -> CaptureResult<Vec<MonitorId>> {
    let (connection, screen_index) = connect()?;
    let root = screen(&connection, screen_index)?.root;
    let resources = connection
        .randr_get_screen_resources_current(root)
        .map_err(x11_error)?
        .reply()
        .map_err(x11_error)?;
    let primary = connection
        .randr_get_output_primary(root)
        .ok()
        .and_then(|cookie| cookie.reply().ok())
        .map(|reply| reply.output);

    let mut monitors = Vec::new();
    for crtc in resources.crtcs {
        let info = connection
            .randr_get_crtc_info(crtc, x11rb::CURRENT_TIME)
            .map_err(x11_error)?
            .reply()
            .map_err(x11_error)?;
        // Disabled CRTCs have no size; RandR reports them with every output off.
        if info.width == 0 || info.height == 0 {
            continue;
        }
        let output = info
            .outputs
            .first()
            .copied()
            .or_else(|| (info.outputs.is_empty()).then_some(0))
            .unwrap_or(0);
        let name = output_name(&connection, output, crtc);
        let x = f64::from(info.x);
        let y = f64::from(info.y);
        let width = f64::from(info.width);
        let height = f64::from(info.height);
        monitors.push(
            MonitorId::from_parts(
                u64::from(crtc),
                u64::from(output),
                crtc as isize,
                format!("{name}:{crtc}"),
                primary == Some(output),
            )
            .with_desktop_geometry(desktop_geometry(
                x,
                y,
                width,
                height,
                u32::from(info.width),
                u32::from(info.height),
            )),
        );
    }
    if monitors.is_empty() {
        return Err(CaptureError::NoPrimaryMonitor);
    }
    Ok(monitors)
}

fn output_name(connection: &impl Connection, output: randr::Output, crtc: u32) -> String {
    if output == 0 {
        return format!("crtc-{crtc}");
    }
    connection
        .randr_get_output_info(output, x11rb::CURRENT_TIME)
        .ok()
        .and_then(|cookie| cookie.reply().ok())
        .map(|info| String::from_utf8_lossy(&info.name).into_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| format!("crtc-{crtc}"))
}

pub(super) fn x11_error(error: impl std::fmt::Display) -> CaptureError {
    CaptureError::platform(anyhow::anyhow!("X11 request failed: {error}"))
}
