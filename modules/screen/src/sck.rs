//! ScreenCaptureKit (macOS 14+): `SCShareableContent` for the displays, `SCScreenshotManager` for
//! one full-resolution picture of each, without the pointer. Apple's supported capture API; the
//! CoreGraphics call it replaces is deprecated.
//!
//! Both calls answer through completion handlers on a background queue, so this waits on a
//! channel (with a timeout) and needs no run loop.

// ScreenCaptureKit (Objective-C) FFI. Every `unsafe` block carries a `SAFETY:` comment.
#![allow(unsafe_code)]

use anyhow::{Context, Result, anyhow};
use block2::RcBlock;
use objc2::{AnyThread, rc::Retained};
use objc2_core_foundation::CFRetained;
use objc2_core_graphics::{CGDataProvider, CGDisplayPixelsHigh, CGDisplayPixelsWide, CGImage};
use objc2_foundation::{NSArray, NSError, NSOperatingSystemVersion, NSProcessInfo};
use objc2_screen_capture_kit::{
    SCContentFilter, SCDisplay, SCScreenshotManager, SCShareableContent, SCStreamConfiguration,
};
use std::{ptr::NonNull, sync::mpsc, time::Duration};

const TIMEOUT: Duration = Duration::from_secs(10);

/// Carries an Objective-C or CoreFoundation object from the completion queue to the waiting
/// thread. The object is only used again after the handler returned.
struct Sendable<T>(T);

// SAFETY: see above; the values are reference-counted and used by one thread at a time.
unsafe impl<T> Send for Sendable<T> {}

/// Whether `SCScreenshotManager` exists here (macOS 14 or newer).
pub(crate) fn available() -> bool {
    let fourteen = NSOperatingSystemVersion {
        majorVersion: 14,
        minorVersion: 0,
        patchVersion: 0,
    };

    NSProcessInfo::processInfo().isOperatingSystemAtLeastVersion(fourteen)
}

fn describe(error: *mut NSError) -> String {
    if error.is_null() {
        "no details".to_owned()
    } else {
        // SAFETY: a non-null NSError handed to the completion handler.
        unsafe { (*error).localizedDescription().to_string() }
    }
}

fn shareable_content() -> Result<Retained<SCShareableContent>> {
    let (tx, rx) = mpsc::channel();
    let block: RcBlock<dyn Fn(*mut SCShareableContent, *mut NSError)> = RcBlock::new(
        move |content: *mut SCShareableContent, error: *mut NSError| {
            // SAFETY: retained here, so it outlives the handler.
            let result = unsafe { Retained::retain(content) }.ok_or_else(|| describe(error));
            let _ = tx.send(Sendable(result));
        },
    );

    // SAFETY: the block lives until the handler has run (it is reference counted).
    unsafe { SCShareableContent::getShareableContentWithCompletionHandler(&block) };

    let Sendable(result) = rx
        .recv_timeout(TIMEOUT)
        .map_err(|_| anyhow!("ScreenCaptureKit did not list the displays in time"))?;

    result.map_err(|error| anyhow!("ScreenCaptureKit could not list the displays: {error}"))
}

/// One display at full resolution, as RGBA, with its bounds in points (top-left origin, the
/// global desktop layout).
fn capture_display(display: &SCDisplay) -> Result<(image::RgbaImage, (f64, f64, f64, f64))> {
    // SAFETY: plain property reads and object creation on a valid SCDisplay.
    let (filter, config, frame) = unsafe {
        let filter = SCContentFilter::initWithDisplay_excludingWindows(
            SCContentFilter::alloc(),
            display,
            &NSArray::new(),
        );
        let config = SCStreamConfiguration::new();
        let id = display.displayID();

        config.setWidth(CGDisplayPixelsWide(id));
        config.setHeight(CGDisplayPixelsHigh(id));
        config.setShowsCursor(false);

        (filter, config, display.frame())
    };

    let (tx, rx) = mpsc::channel();
    let block: RcBlock<dyn Fn(*mut CGImage, *mut NSError)> =
        RcBlock::new(move |image: *mut CGImage, error: *mut NSError| {
            let result = NonNull::new(image)
                // SAFETY: retained here, so it outlives the handler.
                .map(|image| unsafe { CFRetained::retain(image) })
                .ok_or_else(|| describe(error));
            let _ = tx.send(Sendable(result));
        });

    // SAFETY: filter, configuration and block stay alive until the handler has run.
    unsafe {
        SCScreenshotManager::captureImageWithFilter_configuration_completionHandler(
            &filter,
            &config,
            Some(&block),
        );
    }

    let Sendable(result) = rx
        .recv_timeout(TIMEOUT)
        .map_err(|_| anyhow!("ScreenCaptureKit did not take the screenshot in time"))?;
    let image = result.map_err(|error| anyhow!("ScreenCaptureKit failed: {error}"))?;

    let (width, height) = (CGImage::width(Some(&image)), CGImage::height(Some(&image)));
    let stride = CGImage::bytes_per_row(Some(&image));

    if CGImage::bits_per_pixel(Some(&image)) != 32 {
        anyhow::bail!("unexpected screenshot pixel format");
    }

    let provider = CGImage::data_provider(Some(&image)).context("the screenshot has no pixels")?;
    let data = CGDataProvider::data(Some(&provider)).context("the screenshot has no pixels")?;
    let bytes = data.to_vec();
    let mut rgba = Vec::with_capacity(width * height * 4);

    // SDR screenshots are BGRA.
    for row in 0..height {
        let line = bytes
            .get(row * stride..row * stride + width * 4)
            .context("the screenshot is shorter than its size")?;

        for pixel in line.chunks_exact(4) {
            rgba.extend_from_slice(&[pixel[2], pixel[1], pixel[0], 255]);
        }
    }

    let picture = image::RgbaImage::from_raw(width as u32, height as u32, rgba)
        .context("the screenshot has the wrong size")?;

    Ok((
        picture,
        (
            frame.origin.x,
            frame.origin.y,
            frame.size.width,
            frame.size.height,
        ),
    ))
}

/// Every display, each with its bounds.
pub(crate) fn capture() -> Result<Vec<crate::macos::DisplayShot>> {
    let content = shareable_content()?;
    // SAFETY: a property read on a valid SCShareableContent.
    let displays = unsafe { content.displays() };

    displays
        .iter()
        .map(|display| capture_display(&display))
        .collect()
}
