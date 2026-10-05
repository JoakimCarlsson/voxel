//! Where a rendered frame goes: which target, which rectangle of it, what lies
//! under that rectangle and which debug lines are drawn over it.
//!
//! A frame is rendered at the size of its [`RenderFrame::extent`], which need
//! not be the size of the target. The tone map fills the rectangle of the
//! output by sampling the image bilinearly, so an editor can render a viewport
//! panel at the panel's own size straight into the window's image, and a game
//! can render at a lower resolution than its window.
//!
//! [`RenderFrame::extent`]: crate::frame::RenderFrame::extent

use crate::lines::DebugLines;

/// A rectangle of a target in pixels, with its corner at the top left.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PresentRect {
    /// Pixels from the left edge.
    pub x: u32,
    /// Pixels from the top edge.
    pub y: u32,
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
}

impl PresentRect {
    /// The rectangle of `width` by `height` pixels at the top left corner.
    pub const fn at_origin(width: u32, height: u32) -> Self {
        Self::new(0, 0, width, height)
    }

    /// The rectangle with its corner at `x`, `y`.
    pub const fn new(x: u32, y: u32, width: u32, height: u32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    /// The largest rectangle of a target of `size` with the aspect ratio of
    /// `extent`, centred, as the C++ renderer presents a render resolution
    /// that differs from the window's.
    pub fn fitted(size: (u32, u32), extent: (u32, u32)) -> Self {
        let (width, height) = (extent.0.max(1) as f32, extent.1.max(1) as f32);
        let scale = voxel_math::cpp_min(size.0 as f32 / width, size.1 as f32 / height);
        let fitted_width = ((width * scale).round() as u32).min(size.0);
        let fitted_height = ((height * scale).round() as u32).min(size.1);
        Self::new(
            (size.0 - fitted_width) / 2,
            (size.1 - fitted_height) / 2,
            fitted_width,
            fitted_height,
        )
    }

    /// The rectangle cut to fit a target of `size`.
    #[must_use]
    pub fn clamped(self, size: (u32, u32)) -> Self {
        let x = self.x.min(size.0.saturating_sub(1));
        let y = self.y.min(size.1.saturating_sub(1));
        Self {
            x,
            y,
            width: self.width.min(size.0 - x).max(1),
            height: self.height.min(size.1 - y).max(1),
        }
    }
}

/// What the target holds under the rendered rectangle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Backdrop {
    /// The target is cleared to this colour first.
    Clear(wgpu::Color),
    /// The target keeps what it holds.
    Keep,
}

/// A target to render a frame into.
#[derive(Clone, Copy)]
pub struct Output<'a> {
    /// The image to draw into.
    pub(crate) target: &'a wgpu::TextureView,
    /// Its size in pixels.
    pub(crate) size: (u32, u32),
    /// The rectangle the frame fills; the whole target when none.
    pub(crate) rect: Option<PresentRect>,
    /// What is under the rectangle.
    pub(crate) backdrop: Backdrop,
    /// The lines drawn over the frame.
    pub(crate) debug: Option<&'a DebugLines>,
    /// The frame number to record GPU zones and ray counters for, when the
    /// frame is profiled.
    pub(crate) profile: Option<u64>,
}

impl<'a> Output<'a> {
    /// An output that fills all of `target`, which is `size` pixels, after
    /// clearing it to black.
    pub fn new(target: &'a wgpu::TextureView, size: (u32, u32)) -> Self {
        Self {
            target,
            size,
            rect: None,
            backdrop: Backdrop::Clear(wgpu::Color::BLACK),
            debug: None,
            profile: None,
        }
    }

    /// The output filling `rect` of the target instead of all of it.
    #[must_use]
    pub fn placed(mut self, rect: PresentRect) -> Self {
        self.rect = Some(rect);
        self
    }

    /// The output that keeps what the target holds.
    #[must_use]
    pub fn over(mut self) -> Self {
        self.backdrop = Backdrop::Keep;
        self
    }

    /// The output that clears the target to `color` first.
    #[must_use]
    pub fn cleared_to(mut self, color: wgpu::Color) -> Self {
        self.backdrop = Backdrop::Clear(color);
        self
    }

    /// The output that draws `lines` over the frame.
    #[must_use]
    pub fn with_debug(mut self, lines: &'a DebugLines) -> Self {
        self.debug = Some(lines);
        self
    }

    /// The output that records the GPU zones and ray counters of the frame
    /// under the profile frame number `frame`.
    #[must_use]
    pub fn profiled(mut self, frame: u64) -> Self {
        self.profile = Some(frame);
        self
    }

    /// The rectangle the frame fills, cut to the target.
    pub(crate) fn rect(&self) -> PresentRect {
        self.rect
            .unwrap_or(PresentRect::at_origin(self.size.0, self.size.1))
            .clamped(self.size)
    }
}
