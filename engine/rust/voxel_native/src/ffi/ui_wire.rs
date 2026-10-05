//! The `repr(C)` structs of the interface and Dear ImGui draw data, and their
//! conversion to the `voxel_render` types. Every struct mirrors one in
//! `engine/renderer/ui_bridge.hpp` or `engine/ui/imgui/imgui_bridge.hpp`.
//!
//! The caller owns every array the pointers name and keeps them alive for the
//! duration of the call. Flags and sizes are `u32`, never `bool` or `usize`.

#![allow(
    unsafe_code,
    reason = "this module is where the caller's raw pointers become slices"
)]

use std::mem::size_of;

use voxel_render::{
    ImguiCommand, ImguiDrawData, ImguiIndices, ImguiList, ImguiTextureFormat, ImguiVertex,
    UiCommand, UiDrawData, UiVertex,
};

/// Mirrors `VoxelUiCommand`: a run of indices under one clip and texture.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct UiCommandC {
    /// Texture id, or zero for the font atlas.
    pub texture: u64,
    /// Clip rectangle as left, top, right, bottom in pixels.
    pub clip: [f32; 4],
    /// First index of the run.
    pub first_index: u32,
    /// Number of indices in the run.
    pub index_count: u32,
}

/// Mirrors `VoxelUiFrame`: the draw data of the control tree for one frame.
#[repr(C)]
pub struct UiFrameC {
    /// `ui::DrawVertex` array, 48 bytes each.
    pub vertices: *const UiVertex,
    /// 32-bit triangle list indices.
    pub indices: *const u32,
    /// The commands.
    pub commands: *const UiCommandC,
    /// Number of vertices.
    pub vertex_count: u32,
    /// Number of indices.
    pub index_count: u32,
    /// Number of commands.
    pub command_count: u32,
    /// Target width in pixels.
    pub width: u32,
    /// Target height in pixels.
    pub height: u32,
    /// Zero.
    pub reserved: u32,
}

/// Mirrors `VoxelImguiCommand`: one `ImDrawCmd` that draws triangles.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ImguiCommandC {
    /// Clip rectangle as left, top, right, bottom in display units.
    pub clip: [f32; 4],
    /// Texture id, the `ImTextureID` of the command.
    pub texture: u64,
    /// `ImDrawCmd::VtxOffset`.
    pub vertex_offset: u32,
    /// `ImDrawCmd::IdxOffset`.
    pub index_offset: u32,
    /// `ImDrawCmd::ElemCount`.
    pub element_count: u32,
    /// Zero.
    pub reserved: u32,
}

/// Mirrors `VoxelImguiList`: one `ImDrawList`.
#[repr(C)]
pub struct ImguiListC {
    /// `ImDrawVert` array, 20 bytes each.
    pub vertices: *const ImguiVertex,
    /// Index bytes, 2 or 4 per index.
    pub indices: *const u8,
    /// The commands.
    pub commands: *const ImguiCommandC,
    /// Number of vertices.
    pub vertex_count: u32,
    /// Number of indices.
    pub index_count: u32,
    /// Number of commands.
    pub command_count: u32,
    /// Bytes per index: 2 or 4.
    pub index_size: u32,
}

/// Mirrors `VoxelImguiFrame`: the draw data of one Dear ImGui frame.
#[repr(C)]
pub struct ImguiFrameC {
    /// `ImDrawData::DisplayPos`.
    pub display_pos: [f32; 2],
    /// `ImDrawData::DisplaySize`.
    pub display_size: [f32; 2],
    /// `ImDrawData::FramebufferScale`.
    pub framebuffer_scale: [f32; 2],
    /// The draw lists.
    pub lists: *const ImguiListC,
    /// Number of lists.
    pub list_count: u32,
    /// Target width in pixels.
    pub width: u32,
    /// Target height in pixels.
    pub height: u32,
    /// Zero.
    pub reserved: u32,
}

const _: () = assert!(size_of::<UiVertex>() == 48);
const _: () = assert!(size_of::<UiCommandC>() == 32);
const _: () = assert!(size_of::<UiFrameC>() == 48);
const _: () = assert!(size_of::<ImguiVertex>() == 20);
const _: () = assert!(size_of::<ImguiCommandC>() == 40);
const _: () = assert!(size_of::<ImguiListC>() == 40);
const _: () = assert!(size_of::<ImguiFrameC>() == 48);

/// Views `count` elements at `pointer` as a slice, which is empty for a null
/// pointer or a zero count.
///
/// # Safety
///
/// A nonnull `pointer` must point to `count` initialised, properly aligned
/// elements that stay valid and unmodified for `'a`.
unsafe fn view<'a, T>(pointer: *const T, count: u32) -> &'a [T] {
    if pointer.is_null() || count == 0 {
        return &[];
    }
    // SAFETY: the caller guarantees `count` valid elements at `pointer`.
    unsafe { std::slice::from_raw_parts(pointer, count as usize) }
}

/// Views `length` bytes at `pointer` as a slice, empty for a null pointer.
///
/// # Safety
///
/// A nonnull `pointer` must point to `length` readable bytes that stay valid
/// and unmodified for `'a`.
pub(super) unsafe fn bytes<'a>(pointer: *const u8, length: u64) -> &'a [u8] {
    let Ok(length) = u32::try_from(length) else {
        return &[];
    };
    // SAFETY: forwarded from the caller's guarantee.
    unsafe { view(pointer, length) }
}

/// Runs `draw` with the interface draw data `frame` describes.
///
/// # Safety
///
/// Every nonnull pointer of `frame` must satisfy the contract of its count and
/// stay valid for the call.
pub(super) unsafe fn with_ui_frame<R>(
    frame: &UiFrameC,
    draw: impl FnOnce((u32, u32), &UiDrawData<'_>) -> R,
) -> R {
    // SAFETY: the caller guarantees the arrays of `frame`.
    let (vertices, indices, wire) = unsafe {
        (
            view(frame.vertices, frame.vertex_count),
            view(frame.indices, frame.index_count),
            view(frame.commands, frame.command_count),
        )
    };
    let commands: Vec<UiCommand> = wire
        .iter()
        .map(|command| UiCommand {
            first_index: command.first_index,
            index_count: command.index_count,
            clip: command.clip,
            texture: command.texture,
        })
        .collect();
    draw(
        (frame.width, frame.height),
        &UiDrawData {
            vertices,
            indices,
            commands: &commands,
        },
    )
}

/// Runs `draw` with the Dear ImGui draw data `frame` describes, or returns
/// `None` when a list has an index size other than 2 or 4 or misaligned indices.
///
/// # Safety
///
/// Every nonnull pointer of `frame` and of its lists must satisfy the contract
/// of its count and stay valid for the call.
pub(super) unsafe fn with_imgui_frame<R>(
    frame: &ImguiFrameC,
    draw: impl FnOnce((u32, u32), &ImguiDrawData<'_>) -> R,
) -> Option<R> {
    // SAFETY: the caller guarantees the list array of `frame`.
    let wire = unsafe { view(frame.lists, frame.list_count) };
    let mut commands: Vec<Vec<ImguiCommand>> = Vec::with_capacity(wire.len());
    for list in wire {
        // SAFETY: the caller guarantees the command array of every list.
        let list_commands = unsafe { view(list.commands, list.command_count) };
        commands.push(
            list_commands
                .iter()
                .map(|command| ImguiCommand {
                    clip: command.clip,
                    texture: command.texture,
                    vertex_offset: command.vertex_offset,
                    index_offset: command.index_offset,
                    element_count: command.element_count,
                })
                .collect(),
        );
    }
    let mut lists: Vec<ImguiList<'_>> = Vec::with_capacity(wire.len());
    for (list, list_commands) in wire.iter().zip(&commands) {
        let width = list.index_size;
        if width != 2 && width != 4 {
            return None;
        }
        let length = u64::from(list.index_count) * u64::from(width);
        // SAFETY: the caller guarantees `index_count * index_size` bytes.
        let raw = unsafe { bytes(list.indices, length) };
        let indices = if width == 2 {
            ImguiIndices::Short(bytemuck::try_cast_slice(raw).ok()?)
        } else {
            ImguiIndices::Wide(bytemuck::try_cast_slice(raw).ok()?)
        };
        lists.push(ImguiList {
            // SAFETY: the caller guarantees the vertex array of every list.
            vertices: unsafe { view(list.vertices, list.vertex_count) },
            indices,
            commands: list_commands,
        });
    }
    Some(draw(
        (frame.width, frame.height),
        &ImguiDrawData {
            display_pos: frame.display_pos,
            display_size: frame.display_size,
            framebuffer_scale: frame.framebuffer_scale,
            lists: &lists,
        },
    ))
}

/// Reads a texture format code: 0 is RGBA32 and 1 is Alpha8, as
/// `ImTextureFormat` numbers them.
pub(super) fn imgui_texture_format(code: u32) -> Option<ImguiTextureFormat> {
    match code {
        0 => Some(ImguiTextureFormat::Rgba32),
        1 => Some(ImguiTextureFormat::Alpha8),
        _ => None,
    }
}
