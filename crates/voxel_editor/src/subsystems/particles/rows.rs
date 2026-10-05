//! The row builders of the Particle Effect panel: one function per kind of
//! parameter, each binding a [`Prop`] of the effect to a toolkit widget and a
//! reset menu, sending [`Msg`] to the panel.

use std::rc::Rc;

use voxel_document::{Color, Parameter, ParticleEffect};
use voxel_gui::{
    FocusId, Gesture, Interactive, NumberFormat, PropertyRow, Rgba, Styled, ValueRange, button,
    checkbox, color_edit, combo, context_menu, drag_value, h_flex, menu_item, property_row,
    vector_drag,
};
use voxel_math::Vec3;

use super::panel::{Msg, send};
use super::panel_state::with_panel;
use super::table::{LabelledEnum, ParameterId, edit_parameter_range, parameter_mut, select_enum};
use crate::app::message::Message;

/// A field of the effect: how to read it and how to write it.
pub struct Prop<T> {
    /// Reads the field.
    pub get: fn(&ParticleEffect) -> T,
    /// Writes the field.
    pub set: fn(&mut ParticleEffect, T),
}

impl<T> Clone for Prop<T> {
    /// Copies the accessors.
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Prop<T> {}

/// A [`Prop`] of the field at a path of the effect.
macro_rules! prop {
    ($($path:tt)+) => {
        $crate::subsystems::particles::rows::Prop {
            get: |effect| effect.$($path)+,
            set: |effect, value| effect.$($path)+ = value,
        }
    };
}

pub(crate) use prop;

/// The message that applies a change to the effect.
pub fn edit(change: impl Fn(&mut ParticleEffect) + 'static) -> Message {
    send(Msg::Edit(Rc::new(change)))
}

/// The message that sets a property.
fn set<T: Copy + 'static>(prop: Prop<T>, value: T) -> Message {
    edit(move |effect| (prop.set)(effect, value))
}

/// `value`, with a context menu that resets a property to its default.
fn resettable<T: Copy + 'static>(
    prop: Prop<T>,
    name: &str,
    value: impl voxel_gui::IntoElement<Message>,
) -> voxel_gui::ContextMenu<Message> {
    let default = (prop.get)(&ParticleEffect::default());
    let state = with_panel(|panel| panel.handles.menus.get(FocusId::named(name).indexed(1)));
    context_menu(
        state,
        value,
        vec![menu_item("Reset to default", set(prop, default))],
        send(Msg::Noop),
    )
}

/// The focus id of a widget named by its row.
fn id_of(name: &str) -> FocusId {
    FocusId::named(name)
}

/// The state of a drag value named by its row.
fn drag_for(id: FocusId) -> voxel_gui::DragHandle {
    with_panel(|panel| panel.handles.drags.get(id))
}

/// A float row dragged within a range.
pub fn float_row(
    label: &str,
    prop: Prop<f32>,
    value: f32,
    speed: f64,
    range: (f64, f64),
    format: &str,
) -> PropertyRow<Message> {
    let id = id_of(label);
    let control = drag_value::<Message>(id, drag_for(id), f64::from(value))
        .speed(speed)
        .range(ValueRange::optional(range.0, range.1))
        .format(NumberFormat::parse(format))
        .on_gesture(move |gesture| match gesture {
            Gesture::Changed(next) => set(prop, next as f32),
            _ => send(Msg::Noop),
        });
    property_row(label, resettable(prop, label, control))
}

/// A float row with the common drag speed and a printf format.
pub fn simple_float(
    label: &str,
    prop: Prop<f32>,
    value: f32,
    speed: f64,
    range: (f64, f64),
) -> PropertyRow<Message> {
    float_row(label, prop, value, speed, range, "%.3f")
}

/// A whole number row dragged within a range.
pub fn amount_row(
    label: &str,
    prop: Prop<u32>,
    value: u32,
    range: (u32, u32),
) -> PropertyRow<Message> {
    let id = id_of(label);
    let control = drag_value::<Message>(id, drag_for(id), f64::from(value))
        .speed(1.0)
        .integer()
        .range(ValueRange::between(f64::from(range.0), f64::from(range.1)))
        .on_gesture(move |gesture| match gesture {
            Gesture::Changed(next) => set(prop, next as u32),
            _ => send(Msg::Noop),
        });
    property_row(label, resettable(prop, label, control))
}

/// A checkbox row.
pub fn bool_row(label: &str, prop: Prop<bool>, value: bool) -> PropertyRow<Message> {
    let control = checkbox::<Message>("", value).on_toggle(move |next| set(prop, next));
    property_row(label, resettable(prop, label, control))
}

/// A row of three drag values.
pub fn vector_row(label: &str, prop: Prop<Vec3>, value: Vec3, speed: f64) -> PropertyRow<Message> {
    let id = id_of(label);
    let states = [0, 1, 2].map(|axis| drag_for(id.indexed(axis)));
    let control = vector_drag::<Message>(
        id,
        states,
        [f64::from(value.x), f64::from(value.y), f64::from(value.z)],
    )
    .speed(speed)
    .on_gesture(move |axis, gesture| match gesture {
        Gesture::Changed(next) => {
            let mut changed = value;
            match axis {
                0 => changed.x = next as f32,
                1 => changed.y = next as f32,
                _ => changed.z = next as f32,
            }
            set(prop, changed)
        }
        _ => send(Msg::Noop),
    });
    property_row(label, resettable(prop, label, control))
}

/// A colour row.
pub fn color_row(label: &str, prop: Prop<Color>, value: Color) -> PropertyRow<Message> {
    let id = id_of(label);
    let state = with_panel(|panel| panel.handles.colors.get(id));
    let control = color_edit::<Message>(id, state, Rgba::new(value.r, value.g, value.b, 1.0))
        .on_gesture(move |gesture| match gesture {
            Gesture::Changed(next) => set(prop, Color::new(next.r, next.g, next.b)),
            _ => send(Msg::Noop),
        });
    property_row(label, resettable(prop, label, control))
}

/// A combo box row for an enumeration.
pub fn enum_row<T: LabelledEnum + PartialEq + 'static>(
    label: &str,
    prop: Prop<T>,
    value: T,
) -> PropertyRow<Message> {
    let id = id_of(label);
    let state = with_panel(|panel| panel.handles.combos.get(id));
    let control = combo::<Message, _>(
        id,
        state,
        T::labels().iter().copied(),
        Some(value.position()),
    )
    .on_select(move |position| {
        edit(move |effect| {
            let mut current = (prop.get)(effect);
            if select_enum(&mut current, position) {
                (prop.set)(effect, current);
            }
        })
    });
    property_row(label, resettable(prop, label, control))
}

/// The row of a randomised parameter: its minimum and maximum, and the button
/// that expands its lifetime curve.
pub fn parameter_row(
    label: &str,
    id: ParameterId,
    parameter: &Parameter,
    speed: f64,
    curve_open: bool,
) -> PropertyRow<Message> {
    let base = id_of(label);
    let bound = |which: usize, value: f32| {
        let focus = base.indexed(which as u64 + 10);
        drag_value::<Message>(focus, drag_for(focus), f64::from(value))
            .speed(speed)
            .on_gesture(move |gesture| match gesture {
                Gesture::Changed(next) => edit(move |effect| {
                    let current = parameter_mut(effect, id);
                    let mut values = [current.minimum, current.maximum];
                    values[which] = next as f32;
                    edit_parameter_range(current, values);
                }),
                _ => send(Msg::Noop),
            })
    };
    let curved = !parameter.curve.points.is_empty();
    let toggle = button::<Message>("~")
        .when(curved || curve_open, |toggle| toggle.primary())
        .tooltip("Curve over the particle's lifetime")
        .on_click(send(Msg::ToggleCurve(id)));
    let pair = h_flex::<Message>()
        .gap(4.0)
        .child(bound(0, parameter.minimum))
        .child(bound(1, parameter.maximum))
        .child(toggle);
    let default = ParticleEffect::default().parameters[id.index()].clone();
    let state = with_panel(|panel| panel.handles.menus.get(base.indexed(1)));
    let menu = context_menu(
        state,
        pair,
        vec![menu_item(
            "Reset to default",
            edit(move |effect| *parameter_mut(effect, id) = default.clone()),
        )],
        send(Msg::Noop),
    );
    property_row(label, menu)
        .tooltip("Minimum and maximum; each particle picks one value between them")
}
