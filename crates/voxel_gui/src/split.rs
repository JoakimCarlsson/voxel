//! Panes divided by sashes the pointer drags, with sizes that persist.
//!
//! A [`Split`] lays its panes out along an axis. Each pane's size is either a
//! fixed number of pixels or a weight of what the fixed panes leave, held in a
//! [`SplitHandle`] shared with the caller, so a dragged sash changes the sizes
//! for every later frame and the caller can save and restore them. A window
//! that grows gives the weighted panes the extra room and leaves the fixed ones
//! alone. Every pane has a minimum size that neither dragging nor a small
//! window goes below.

use std::cell::RefCell;
use std::rc::Rc;

use crate::behavior::{Behavior, Handler};
use crate::element::{Element, IntoElement, LayoutContext, PaintContext};
use crate::geometry::{Axis, Point, Rect, Size};
use crate::input::{CursorShape, DragEvent, DragPhase};
use crate::style::{Length, Style, Styled};

/// How big a pane is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PaneSize {
    /// A fixed number of logical pixels.
    Px(f32),
    /// A share of the room the fixed panes leave.
    Weight(f32),
}

/// The sizes of the panes of one split.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SplitState {
    /// One size per pane, in order.
    pub sizes: Vec<PaneSize>,
}

/// The sizes of one split, shared between the caller and the split.
pub type SplitHandle = Rc<RefCell<SplitState>>;

/// A fresh handle holding the sizes.
pub fn split_state(sizes: Vec<PaneSize>) -> SplitHandle {
    Rc::new(RefCell::new(SplitState { sizes }))
}

/// Resolves pane sizes to pixels inside `room`, each at least its minimum.
///
/// Fixed panes get their pixels; weighted panes share what is left by weight,
/// a pane that would fall under its minimum taking the minimum and the rest
/// sharing again; when even the fixed panes do not fit, the ones above their
/// minimum give up room in proportion.
pub fn resolve_sizes(sizes: &[PaneSize], minimums: &[f32], room: f32) -> Vec<f32> {
    let count = sizes.len();
    let minimum = |index: usize| minimums.get(index).copied().unwrap_or(0.0);
    let mut result = vec![0.0; count];
    let mut fixed = 0.0;
    for (index, size) in sizes.iter().enumerate() {
        if let PaneSize::Px(pixels) = size {
            result[index] = pixels.max(minimum(index));
            fixed += result[index];
        }
    }
    let mut pinned = vec![false; count];
    let mut left = room - fixed;
    loop {
        let weight: f32 = sizes
            .iter()
            .enumerate()
            .filter_map(|(index, size)| match size {
                PaneSize::Weight(weight) if !pinned[index] => Some(weight.max(0.0)),
                _ => None,
            })
            .sum();
        let mut again = false;
        for (index, size) in sizes.iter().enumerate() {
            let PaneSize::Weight(share) = size else {
                continue;
            };
            if pinned[index] {
                continue;
            }
            let wanted = if weight > 0.0 {
                left * share.max(0.0) / weight
            } else {
                0.0
            };
            if wanted < minimum(index) {
                pinned[index] = true;
                result[index] = minimum(index);
                left -= result[index];
                again = true;
                break;
            }
            result[index] = wanted;
        }
        if !again {
            break;
        }
    }
    let total: f32 = result.iter().sum();
    if total > room + 0.01 {
        let slack: f32 = result
            .iter()
            .enumerate()
            .map(|(index, size)| (size - minimum(index)).max(0.0))
            .sum();
        if slack > 0.0 {
            let cut = ((total - room) / slack).min(1.0);
            for (index, size) in result.iter_mut().enumerate() {
                *size -= (*size - minimum(index)).max(0.0) * cut;
            }
        }
    }
    result
}

/// One pane of a split.
struct Pane<M> {
    /// The smallest the pane goes.
    minimum: f32,
    /// What it holds.
    child: Box<dyn Element<M>>,
}

/// A callback told the sizes once a sash drag ends.
type Resized<M> = Rc<dyn Fn(&[PaneSize]) -> M>;

/// Panes along an axis with draggable sashes between them.
pub struct Split<M> {
    /// The axis the panes are laid out along.
    axis: Axis,
    /// The sizes, shared with the caller.
    state: SplitHandle,
    /// The panes in order.
    panes: Vec<Pane<M>>,
    /// What a finished drag sends.
    on_resize: Option<Resized<M>>,
    /// How the split is sized in its parent.
    style: Style,
}

/// An empty split along `axis` with sizes in `state`.
pub fn split<M>(axis: Axis, state: SplitHandle) -> Split<M> {
    Split {
        axis,
        state,
        panes: Vec::new(),
        on_resize: None,
        style: Style {
            width: Length::Full,
            height: Length::Full,
            ..Style::default()
        },
    }
}

impl<M> Split<M> {
    /// Appends a pane no smaller than `minimum` pixels.
    pub fn pane(mut self, minimum: f32, child: impl IntoElement<M>) -> Self {
        self.panes.push(Pane {
            minimum,
            child: child.into_element(),
        });
        self
    }

    /// Sends what `build` makes of the sizes when a sash drag ends, for the
    /// caller to save.
    pub fn on_resize(mut self, build: impl Fn(&[PaneSize]) -> M + 'static) -> Self {
        self.on_resize = Some(Rc::new(build));
        self
    }

    /// Makes the state match the number of panes.
    fn fit_state(&self) {
        let mut state = self.state.borrow_mut();
        state.sizes.resize(self.panes.len(), PaneSize::Weight(1.0));
    }
}

impl<M> Styled for Split<M> {
    /// How the split is sized in its parent.
    fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}

/// Applies a sash drag to the sizes: moves the boundary after pane `index` to
/// `boundary` pixels from the start of the split, within the minimums.
pub fn drag_sash(
    sizes: &mut [PaneSize],
    resolved: &[f32],
    minimums: &[f32],
    index: usize,
    boundary: f32,
) {
    if index + 1 >= sizes.len() {
        return;
    }
    let before: f32 = resolved[..index].iter().sum();
    let pair = resolved[index] + resolved[index + 1];
    let low = minimums.get(index).copied().unwrap_or(0.0);
    let high = pair - minimums.get(index + 1).copied().unwrap_or(0.0);
    let first = (boundary - before).clamp(low, high.max(low));
    let second = pair - first;
    let weight_total: f32 = sizes
        .iter()
        .map(|size| {
            if let PaneSize::Weight(weight) = size {
                *weight
            } else {
                0.0
            }
        })
        .sum();
    let weight_pixels: f32 = sizes
        .iter()
        .zip(resolved)
        .map(|(size, pixels)| {
            if let PaneSize::Weight(_) = size {
                *pixels
            } else {
                0.0
            }
        })
        .sum();
    let per_pixel = if weight_pixels > 0.0 {
        weight_total / weight_pixels
    } else {
        1.0
    };
    let set = |size: &mut PaneSize, pixels: f32| match size {
        PaneSize::Px(value) => *value = pixels,
        PaneSize::Weight(weight) => *weight = pixels * per_pixel,
    };
    match (sizes[index], sizes[index + 1]) {
        (PaneSize::Px(_), PaneSize::Weight(_)) => set(&mut sizes[index], first),
        (PaneSize::Weight(_), PaneSize::Px(_)) => set(&mut sizes[index + 1], second),
        _ => {
            set(&mut sizes[index], first);
            set(&mut sizes[index + 1], second);
        }
    }
}

impl<M: 'static> Element<M> for Split<M> {
    /// The split's own style.
    fn layout_style(&self) -> Style {
        self.style
    }

    /// The room offered, or a fixed length: a split is as large as its region.
    fn measure(&mut self, available: Size, _cx: &mut LayoutContext<'_>) -> Size {
        let width = match self.style.width {
            Length::Px(pixels) => pixels,
            _ => available.width,
        };
        let height = match self.style.height {
            Length::Px(pixels) => pixels,
            _ => available.height,
        };
        Size::new(width, height)
    }

    /// Places the panes with a sash between each pair and paints them.
    fn paint(&mut self, bounds: Rect, cx: &mut PaintContext<'_, M>) {
        self.fit_state();
        let axis = self.axis;
        let count = self.panes.len();
        let line = cx.theme.metrics.border;
        let hit = cx.theme.metrics.sash_hit;
        let room = (bounds.size.along(axis) - line * count.saturating_sub(1) as f32).max(0.0);
        let minimums: Vec<f32> = self.panes.iter().map(|pane| pane.minimum).collect();
        let resolved = resolve_sizes(&self.state.borrow().sizes, &minimums, room);
        let mut offset = 0.0;
        let mut slots = Vec::with_capacity(count);
        for pixels in &resolved {
            let origin = match axis {
                Axis::Horizontal => Point::new(bounds.left() + offset, bounds.top()),
                Axis::Vertical => Point::new(bounds.left(), bounds.top() + offset),
            };
            slots.push(Rect::new(
                origin,
                Size::from_axis(axis, *pixels, bounds.size.across(axis)),
            ));
            offset += pixels + line;
        }
        for (pane, slot) in self.panes.iter_mut().zip(&slots) {
            cx.with_clip(*slot, |cx| pane.child.paint(*slot, cx));
        }
        for index in 0..count.saturating_sub(1) {
            let slot = slots[index];
            let gap = match axis {
                Axis::Horizontal => {
                    Rect::from_xywh(slot.right(), bounds.top(), line, bounds.height())
                }
                Axis::Vertical => {
                    Rect::from_xywh(bounds.left(), slot.bottom(), bounds.width(), line)
                }
            };
            let grab = match axis {
                Axis::Horizontal => Rect::from_xywh(
                    gap.left() - (hit - line) * 0.5,
                    gap.top(),
                    hit,
                    gap.height(),
                ),
                Axis::Vertical => {
                    Rect::from_xywh(gap.left(), gap.top() - (hit - line) * 0.5, gap.width(), hit)
                }
            };
            let state = self.state.clone();
            let resolved_now = resolved.clone();
            let minimums_now = minimums.clone();
            let resize = self.on_resize.clone();
            let handler = move |event: DragEvent| {
                if event.phase == DragPhase::Cancel {
                    return None;
                }
                let travelled = event.position.along(axis) - event.start.along(axis);
                let boundary = resolved_now[..=index].iter().sum::<f32>() + travelled;
                drag_sash(
                    &mut state.borrow_mut().sizes,
                    &resolved_now,
                    &minimums_now,
                    index,
                    boundary,
                );
                if event.phase == DragPhase::End {
                    let sizes = state.borrow().sizes.clone();
                    return resize.as_ref().map(|build| build(&sizes));
                }
                None
            };
            let behavior = Behavior {
                drag: Some(Rc::new(handler)),
                drag_threshold: Some(0.0),
                cursor: Some(match axis {
                    Axis::Horizontal => CursorShape::ResizeHorizontal,
                    Axis::Vertical => CursorShape::ResizeVertical,
                }),
                opaque: true,
                ..Behavior::default()
            };
            let interaction = cx.region(grab, behavior);
            let color = if interaction.hovered || interaction.pressed {
                cx.theme.accent
            } else {
                cx.theme.palette.border
            };
            cx.fill_rect(gap, color);
        }
    }
}

/// A line between two regions the pointer drags to resize one of them.
pub struct Sash<M> {
    /// The axis the sash moves along: horizontal for a vertical line.
    axis: Axis,
    /// What a step of the drag sends.
    on_drag: Option<Handler<DragEvent, M>>,
    /// The width of the grab area; the theme's when unset.
    hit: Option<f32>,
}

/// A sash moving along `axis`, sending what `build` makes of each step of a drag.
pub fn sash<M>(axis: Axis, build: impl Fn(DragEvent) -> M + 'static) -> Sash<M> {
    Sash {
        axis,
        on_drag: Some(Rc::new(move |event| Some(build(event)))),
        hit: None,
    }
}

impl<M> Sash<M> {
    /// Sets the width of the grab area in logical pixels.
    pub fn hit(mut self, width: f32) -> Self {
        self.hit = Some(width);
        self
    }
}

impl<M> Element<M> for Sash<M> {
    /// A hairline along the cross axis.
    fn layout_style(&self) -> Style {
        match self.axis {
            Axis::Horizontal => Style {
                height: Length::Full,
                ..Style::default()
            },
            Axis::Vertical => Style {
                width: Length::Full,
                ..Style::default()
            },
        }
    }

    /// The border width along the axis and the room offered across it.
    fn measure(&mut self, available: Size, cx: &mut LayoutContext<'_>) -> Size {
        let across = if available.across(self.axis).is_finite() {
            available.across(self.axis)
        } else {
            0.0
        };
        Size::from_axis(self.axis, cx.theme.metrics.border, across)
    }

    /// Paints the line and registers a wider grab area around it.
    fn paint(&mut self, bounds: Rect, cx: &mut PaintContext<'_, M>) {
        let hit = self.hit.unwrap_or(cx.theme.metrics.sash_hit);
        let spare = (hit - bounds.size.along(self.axis)).max(0.0) * 0.5;
        let grab = match self.axis {
            Axis::Horizontal => Rect::from_xywh(
                bounds.left() - spare,
                bounds.top(),
                bounds.width() + spare * 2.0,
                bounds.height(),
            ),
            Axis::Vertical => Rect::from_xywh(
                bounds.left(),
                bounds.top() - spare,
                bounds.width(),
                bounds.height() + spare * 2.0,
            ),
        };
        let behavior = Behavior {
            drag: self.on_drag.clone(),
            drag_threshold: Some(0.0),
            cursor: Some(match self.axis {
                Axis::Horizontal => CursorShape::ResizeHorizontal,
                Axis::Vertical => CursorShape::ResizeVertical,
            }),
            opaque: true,
            ..Behavior::default()
        };
        let interaction = cx.region(grab, behavior);
        let color = if interaction.hovered || interaction.pressed {
            cx.theme.accent
        } else {
            cx.theme.palette.border
        };
        cx.fill_rect(bounds, color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fixed panes keep their pixels and weighted panes share the rest.
    #[test]
    fn resolve_fixed_and_weighted() {
        let sizes = [
            PaneSize::Px(200.0),
            PaneSize::Weight(1.0),
            PaneSize::Weight(3.0),
        ];
        let result = resolve_sizes(&sizes, &[0.0, 0.0, 0.0], 1000.0);
        assert_eq!(result, vec![200.0, 200.0, 600.0]);
        let wider = resolve_sizes(&sizes, &[0.0; 3], 1400.0);
        assert_eq!(wider[0], 200.0);
        assert_eq!(wider[1] + wider[2], 1200.0);
    }

    /// A weighted pane under its minimum takes the minimum and the rest share again.
    #[test]
    fn resolve_respects_minimums() {
        let sizes = [PaneSize::Weight(1.0), PaneSize::Weight(9.0)];
        let result = resolve_sizes(&sizes, &[300.0, 0.0], 1000.0);
        assert_eq!(result, vec![300.0, 700.0]);
    }

    /// When nothing fits the panes shrink towards their minimums.
    #[test]
    fn resolve_shrinks_fixed_panes() {
        let sizes = [
            PaneSize::Px(400.0),
            PaneSize::Px(400.0),
            PaneSize::Weight(1.0),
        ];
        let result = resolve_sizes(&sizes, &[100.0, 100.0, 50.0], 500.0);
        let total: f32 = result.iter().sum();
        assert!((total - 500.0).abs() < 0.1, "{result:?}");
        assert!(
            result
                .iter()
                .zip([100.0, 100.0, 50.0])
                .all(|(size, min)| *size >= min - 0.01)
        );
    }

    /// Dragging a boundary between fixed and weighted panes changes the fixed one.
    #[test]
    fn drag_changes_the_fixed_pane() {
        let mut sizes = vec![PaneSize::Px(200.0), PaneSize::Weight(1.0)];
        let resolved = resolve_sizes(&sizes, &[50.0, 50.0], 1000.0);
        drag_sash(&mut sizes, &resolved, &[50.0, 50.0], 0, 300.0);
        assert_eq!(sizes[0], PaneSize::Px(300.0));
        drag_sash(&mut sizes, &resolved, &[50.0, 50.0], 0, 5000.0);
        assert_eq!(sizes[0], PaneSize::Px(950.0));
        drag_sash(&mut sizes, &resolved, &[50.0, 50.0], 0, -5000.0);
        assert_eq!(sizes[0], PaneSize::Px(50.0));
    }

    /// Dragging between weighted panes keeps their total.
    #[test]
    fn drag_between_weights_keeps_total() {
        let mut sizes = vec![
            PaneSize::Weight(1.0),
            PaneSize::Weight(1.0),
            PaneSize::Px(100.0),
        ];
        let resolved = resolve_sizes(&sizes, &[10.0; 3], 900.0);
        assert_eq!(resolved, vec![400.0, 400.0, 100.0]);
        drag_sash(&mut sizes, &resolved, &[10.0; 3], 0, 600.0);
        let after = resolve_sizes(&sizes, &[10.0; 3], 900.0);
        assert!(
            (after[0] - 600.0).abs() < 0.01 && (after[1] - 200.0).abs() < 0.01,
            "{after:?}"
        );
        assert_eq!(after[2], 100.0);
    }
}
