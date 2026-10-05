// The entry point of the primary pass for a box drawn as its front faces. The
// depth it writes is never nearer than the box's own, which under reversed Z
// is never greater, so the depth test may reject the fragment before it
// traces. Needs primary.wgsl.

@fragment
@early_depth_test(less_equal)
fn fs_front(@builtin(position) frag_coord: vec4<f32>, @location(0) @interpolate(flat) grid_index: u32) -> PixelOut {
    return shade_primary(frag_coord, grid_index);
}
