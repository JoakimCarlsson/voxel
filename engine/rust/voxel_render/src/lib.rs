//! The wgpu renderer.

pub mod atmosphere;
mod cell_index;
mod clouds;
mod destination;
mod device;
pub mod frame;
mod gpu_light;
mod grid_table;
mod imgui_pass;
mod lines;
mod math;
mod offscreen;
mod overlay;
mod surface;
mod targets;
mod ui_pass;
mod ui_texture;
mod uniforms;
mod weather;
mod world;

pub use destination::{Backdrop, Output, PresentRect};
pub use device::{Gpu, RenderError};
pub use imgui_pass::{
    ImguiCommand, ImguiDrawData, ImguiIndices, ImguiList, ImguiPass, ImguiTextureFormat,
    ImguiVertex,
};
pub use lines::{DEFAULT_WIDTH, DebugLines, DebugStyle, Depth};
pub use offscreen::{
    OFFSCREEN_FORMAT, OffscreenTarget, read_texture_rgba8, render_clear_rgba8, render_scene_rgba8,
};
pub use overlay::{clear_view, draw_overlays};
pub use surface::{Surface, SurfaceFrame};
pub use ui_pass::{UiCommand, UiDrawData, UiPass, UiVertex, mode as ui_mode};
pub use ui_texture::{TextureBlock, expand_alpha8};
pub use wgpu;
pub use world::{GpuCounter, GpuProfile, GpuZone, WorldRenderer};
