//! X11 capture through RandR monitor enumeration and MIT-SHM pixel readback.
//!
//! The connection is per capturer on purpose: X11 connections are not
//! thread-safe without an external lock, and capture may run on a worker.

use std::sync::Arc;

use crate::backend::{AutoBackendPolicy, CaptureBackend, CaptureBackendKind, MonitorCapturer};
use crate::capture_session::CaptureTargetInfo;
use crate::error::{CaptureError, CaptureResult};
use crate::monitor::{MonitorDesktopGeometry, MonitorId};
use crate::region::{MonitorGeometry, MonitorLayout};
use crate::window::WindowId;

mod monitor;
mod screen;

pub(crate) struct X11Backend;

impl CaptureBackend for X11Backend {
    fn enumerate_monitors(&self) -> CaptureResult<Vec<MonitorId>> {
        monitor::enumerate()
    }

    fn primary_monitor(&self) -> CaptureResult<MonitorId> {
        monitor::enumerate()?
            .into_iter()
            .find(MonitorId::is_primary)
            .ok_or(CaptureError::NoPrimaryMonitor)
    }

    fn monitor_layout(&self) -> CaptureResult<MonitorLayout> {
        layout(None)
    }

    fn create_monitor_capturer(
        &self,
        monitor: &MonitorId,
    ) -> CaptureResult<Box<dyn MonitorCapturer>> {
        screen::MonitorCapturerX11::create(monitor)
    }

    fn create_window_capturer(&self, window: &WindowId) -> CaptureResult<Box<dyn MonitorCapturer>> {
        // Window capture needs XComposite redirection to read a window that is
        // partially obscured. Until that lands, callers fall back to the
        // region path over the monitor that contains the window.
        Err(CaptureError::BackendUnavailable(format!(
            "window capture is not available on X11 yet (window {window:?})"
        )))
    }
}

/// Bounding box of the given monitors, or all monitors when `selected` is `None`.
pub(crate) fn layout(selected: Option<&[MonitorId]>) -> CaptureResult<MonitorLayout> {
    let all = monitor::enumerate()?;
    let monitors: Vec<MonitorGeometry> = all
        .iter()
        .filter(|candidate| {
            selected.is_none_or(|ids| {
                ids.iter()
                    .any(|id| id.desktop_geometry() == candidate.desktop_geometry())
            })
        })
        .filter_map(|id| {
            id.desktop_geometry().map(|bounds| MonitorGeometry {
                monitor: id.clone(),
                x: bounds.x as i32,
                y: bounds.y as i32,
                width: bounds.pixel_width,
                height: bounds.pixel_height,
            })
        })
        .collect();
    if monitors.is_empty() {
        return Err(CaptureError::NoPrimaryMonitor);
    }
    let left = monitors.iter().map(|m| i64::from(m.x)).min().unwrap();
    let top = monitors.iter().map(|m| i64::from(m.y)).min().unwrap();
    let right = monitors
        .iter()
        .map(|m| i64::from(m.x) + i64::from(m.width))
        .max()
        .unwrap();
    let bottom = monitors
        .iter()
        .map(|m| i64::from(m.y) + i64::from(m.height))
        .max()
        .unwrap();
    Ok(MonitorLayout {
        monitors,
        virtual_left: left as i32,
        virtual_top: top as i32,
        virtual_width: u32::try_from(right - left).map_err(|_| CaptureError::BufferOverflow)?,
        virtual_height: u32::try_from(bottom - top).map_err(|_| CaptureError::BufferOverflow)?,
    })
}

/// Builds the X11 backend for the automatic policy. RandR and SHM are the only
/// capture path on Linux, so any other requested kind is refused explicitly.
pub(crate) fn build(
    kind: CaptureBackendKind,
    _policy: Option<AutoBackendPolicy>,
) -> CaptureResult<Arc<dyn CaptureBackend>> {
    if !matches!(kind, CaptureBackendKind::Auto | CaptureBackendKind::X11) {
        return Err(CaptureError::BackendUnavailable(format!(
            "requested backend {} is unavailable on X11",
            kind.as_str()
        )));
    }
    Ok(Arc::new(X11Backend))
}

pub(crate) const fn desktop_geometry(
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    pixel_width: u32,
    pixel_height: u32,
) -> MonitorDesktopGeometry {
    MonitorDesktopGeometry {
        x,
        y,
        width,
        height,
        pixel_width,
        pixel_height,
    }
}

pub(crate) const fn target_info(
    origin_x: i32,
    origin_y: i32,
    width: u32,
    height: u32,
) -> CaptureTargetInfo {
    CaptureTargetInfo {
        origin_x,
        origin_y,
        width,
        height,
    }
}
