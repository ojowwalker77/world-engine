//! The panel over the path-traced picture on macOS: a Core Animation layer laid on top of the
//! renderer's CAMetalLayer, showing the panel's pixels as an image. The compositor puts it over
//! each frame, so the renderer never draws it and the picture can rest while the words stay.

use std::ffi::c_void;
use std::ptr::NonNull;

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_core_foundation::CFData;
use objc2_core_graphics::{
    CGBitmapInfo, CGColorRenderingIntent, CGColorSpace, CGDataProvider, CGImage, CGImageAlphaInfo,
    kCGColorSpaceSRGB,
};
use objc2_quartz_core::{
    CAAutoresizingMask, CALayer, CATransaction, kCAFilterNearest, kCAGravityResize,
};

pub struct Overlay {
    layer: Retained<CALayer>,
}

impl Overlay {
    /// Lay a clear layer over the renderer's.
    ///
    /// # Safety
    /// `metal` must be a live CALayer (the renderer's CAMetalLayer), used on the main thread.
    pub unsafe fn new(metal: NonNull<c_void>) -> Overlay {
        // SAFETY: the caller hands a live CALayer.
        let parent: &CALayer = unsafe { metal.cast().as_ref() };
        let layer = CALayer::new();
        // SAFETY: Core Animation's own constant names.
        unsafe {
            layer.setMagnificationFilter(kCAFilterNearest);
            layer.setMinificationFilter(kCAFilterNearest);
            layer.setContentsGravity(kCAGravityResize);
        }
        layer.setOpaque(false);
        layer.setAutoresizingMask(
            CAAutoresizingMask::LayerWidthSizable | CAAutoresizingMask::LayerHeightSizable,
        );
        layer.setFrame(parent.bounds());
        layer.setZPosition(1.0);
        parent.addSublayer(&layer);
        Overlay { layer }
    }

    /// Show premultiplied RGBA pixels, `width` x `height`, stretched over the whole picture
    /// (one image pixel to one screen pixel when they are the window's size).
    pub fn show(&self, rgba: &[u8], width: u32, height: u32) {
        let (w, h) = (width as usize, height as usize);
        if w == 0 || h == 0 || rgba.len() < w * h * 4 {
            return;
        }
        let data = CFData::from_bytes(&rgba[..w * h * 4]);
        let Some(provider) = CGDataProvider::with_cf_data(Some(&data)) else {
            return;
        };
        // SAFETY: Core Graphics' own constant name.
        let space = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB }));
        // SAFETY: the sizes match the data handed over; no decode array.
        let image = unsafe {
            CGImage::new(
                w,
                h,
                8,
                32,
                w * 4,
                space.as_deref(),
                CGBitmapInfo(CGImageAlphaInfo::PremultipliedLast.0),
                Some(&provider),
                std::ptr::null(),
                false,
                CGColorRenderingIntent::RenderingIntentDefault,
            )
        };
        let Some(image) = image else { return };
        // No fade between one panel and the next.
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        if let Some(parent) = self.layer.superlayer() {
            self.layer.setFrame(parent.bounds());
        }
        let contents: &AnyObject = {
            let p: *const CGImage = &*image;
            // SAFETY: a CGImage is a Core Foundation object, which is an Objective-C object.
            unsafe { &*p.cast::<AnyObject>() }
        };
        // SAFETY: a layer's contents may be a CGImage.
        unsafe { self.layer.setContents(Some(contents)) };
        CATransaction::commit();
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        self.layer.removeFromSuperlayer();
    }
}
