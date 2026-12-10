//! Native X11 smoke test: enumerates monitors and captures one frame.
//!
//! Requires a working DISPLAY. It is ignored by default so headless CI stays
//! green; run manually with `cargo test -p snow-capture --test linux_x11_smoke_test
//! -- --ignored` from an X11 session.
#![cfg(target_os = "linux")]

#[test]
#[ignore = "requires a live X11 display"]
fn captures_the_primary_monitor() {
    let system = snow_capture::CaptureSystem::builder()
        .build()
        .expect("capture system builds");
    let monitors = system.enumerate_monitors().expect("monitors enumerate");
    assert!(!monitors.is_empty(), "at least one RandR monitor");
    assert!(
        monitors.iter().any(|m| m.is_primary()),
        "a primary monitor exists"
    );

    let primary = system.primary_monitor().expect("primary monitor");
    let bounds = primary.desktop_geometry().expect("RandR geometry");
    assert!(bounds.pixel_width > 0 && bounds.pixel_height > 0);

    let mut session = system
        .open_session(
            snow_capture::CaptureTarget::Monitor(primary.clone()),
            snow_capture::CaptureOptions::default(),
        )
        .expect("session opens");
    let frame = session.capture().expect("frame captures");
    assert_eq!(frame.width(), bounds.pixel_width);
    assert_eq!(frame.height(), bounds.pixel_height);
    assert!(
        frame.as_rgba_bytes().iter().any(|byte| *byte != 0),
        "captured pixels are not uniformly zero"
    );
}
