// What each surface mirrors, traced at half resolution, and how much of it
// shows. A surface reflects by what it is made of and, more, the flatter it
// is looked along, the more so the glossier it is: wet ground at a distance
// is a mirror and dry stone a faint sheen. One ray leaves along the mirror
// direction, turned aside at random by the roughness, so a rough surface
// shows a blurred image. What it hits is lit by the light this frame traced
// for that place if the screen shows it, and by the sun and the ambient light
// if not; far hits fade into the sky, which a ray that hits nothing shows.
// A rough surface keeps most of its last frame, a mirror none. Needs
// frame.wgsl, trace.wgsl, noise.wgsl, lighting.wgsl, light_sample.wgsl,
// atmosphere.wgsl, sky.wgsl and fog.wgsl.

@group(1) @binding(0)
var gbuffer_position: texture_2d<f32>;
@group(1) @binding(1)
var gbuffer_surface: texture_2d<u32>;
@group(1) @binding(2)
var gbuffer_material: texture_2d<f32>;
@group(1) @binding(3)
var light_filtered: texture_2d<f32>;
@group(1) @binding(4)
var reflection_history_in: texture_2d<f32>;
@group(1) @binding(5)
var reflection_history_out: texture_storage_2d<rgba16float, write>;
@group(1) @binding(6)
var reflection_out: texture_storage_2d<rgba16float, write>;

const REFLECTION_DISTANCE: f32 = 32.0;
const OVERCAST_SKY_GAIN: f32 = 1.5;

// How far a ray is turned from the mirror direction by a fully rough surface.
const ROUGH_DEVIATION: f32 = 0.5;

// The brightest a mirrored surface counts as, in exposed units: a lamp or a
// lit window seen in a mirror is white, and the one pixel in many whose ray
// finds it does not sparkle.
const REFLECTION_CEILING: f32 = 1.5;

// The reflectivity under which no ray is traced.
const REFLECTIVITY_FLOOR: f32 = 0.03;

// The most of its last frame a surface keeps, and how fast that share rises
// with the roughness: a mirror, whose rays all go one way, keeps none, and a
// surface a little rough, whose rays scatter into grain, already most.
const ROUGH_HISTORY_SHARE: f32 = 0.92;
const ROUGH_HISTORY_RISE: f32 = 12.0;

// The share of the ambient light a hit the screen does not show is given.
const HIDDEN_AMBIENT_SHARE: f32 = 0.5;

// The roughness from which a surface is given no ray, and the span under it
// over which the traced image fades in. One ray a pixel scattered over the
// wide lobe of a rough surface, a painted pipe or a lamp post, is grain that
// no history holds once the surface moves across the screen, and nothing
// could be told apart in what it shows anyway: such a surface takes the sheen
// of the sky or the ambient light along its mirror direction, as far as the
// ambient light reaches it, which has no noise at all.
const SHEEN_ROUGHNESS: f32 = 0.4;
const SHEEN_FADE: f32 = 0.15;

// How much a surface of `roughness` and `metallic` mirrors when looked at
// along `incident`: what the material reflects head on, a polished metal
// nearly all and anything else nothing, raised toward a mirror the flatter
// the view, by the square of how glossy the surface is, so grass and dry
// stone mirror nothing at any angle and wet ground does.
fn reflectivity_of(roughness: f32, metallic: f32, normal: vec3<f32>, incident: vec3<f32>) -> f32 {
    let gloss = 1.0 - roughness;
    let head_on = metallic * gloss;
    let grazing = exp2(-8.656170 * abs(dot(incident, normal)));
    return head_on + grazing * (1.0 - head_on) * gloss * gloss - 0.01;
}

// The sky along `direction`, blended towards the ambient light as the cloud coverage rises.
fn reflected_environment(direction: vec3<f32>) -> vec3<f32> {
    var overcast = 0.0;
    if frame.clouds_enabled != 0u {
        overcast = saturate(frame.cloud_coverage * 1.15);
    }
    if overcast >= 1.0 {
        return frame.ambient * OVERCAST_SKY_GAIN;
    }
    return mix(sky(direction), frame.ambient * OVERCAST_SKY_GAIN, overcast);
}

// What a rough surface mirrors along `direction` without a ray: the sky a
// little above the horizon in that heading where the direction points up,
// fading over a wide band about the horizon into half the ambient light,
// which stands for the ground. A rough surface shows no horizon line.
fn blurred_environment(direction: vec3<f32>) -> vec3<f32> {
    let raised = normalize(vec3<f32>(direction.x, max(direction.y, 0.0) + 0.25, direction.z));
    let above = smoothstep(-0.6, 0.6, direction.y);
    return mix(frame.ambient * HIDDEN_AMBIENT_SHARE, reflected_environment(raised), above);
}

// The light at `position`, on a surface facing `normal`, that the screen does
// not show: the directional lights that a shadow ray finds and a share of the
// ambient light, as far as the sky light volume lets it reach.
fn hidden_light(position: vec3<f32>, normal: vec3<f32>) -> vec3<f32> {
    var light_sum = frame.ambient * (HIDDEN_AMBIENT_SHARE * sky_surface_light(position, normal));
    for(var index = 0u; index < frame.light_count; index++) {
        let light = lights[index];
        if light.kind != KIND_DIRECTIONAL || (light.flags & FLAG_LIGHTS_SCENE) == 0u {
            continue;
        }
        let s = light_toward(light, position, vec3<f32>(0.0));
        let lambert = dot(normal, s.direction);
        if lambert <= 0.0 {
            continue;
        }
        let origin = position + normal * (0.5 * frame.voxel_size);
        if (light.flags & FLAG_SHADOW) != 0u
            && world_trace_any(origin, origin, s.direction, s.t_max, NO_GRID) {
            continue;
        }
        light_sum += light.radiance * (lambert * s.attenuation * (1.0 / PI));
    }
    return light_sum;
}

// The light at `position`, on a surface facing `normal`: what this frame's
// denoised light holds where the screen shows that very place, its ambient
// share dimmed by the sky light volume, fading at the edges of the screen into
// `hidden_light`.
fn light_at_hit(position: vec3<f32>, normal: vec3<f32>) -> vec3<f32> {
    let clip = frame.view_projection * vec4<f32>(position, 1.0);
    if clip.w > 0.0 {
        let ndc = clip.xy / clip.w;
        let inside = saturate(1.0 - abs(ndc.x)) * saturate(1.0 - abs(ndc.y));
        if inside > 0.0 {
            let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
            let tap = min(
                    vec2<i32>(uv * vec2<f32>(frame.extent) * 0.5),
                    vec2<i32>(visibility_extent()) - 1,
                );
            let shown = textureLoad(gbuffer_position, representative_pixel(tap), 0);
            let distance = length(position - frame.camera_position);
            let match_share = inside * 4.0 * f32(
                    shown.w > 0.0
                    && abs(shown.w - distance) < 0.02 * distance + 2.0 * frame.voxel_size,
                );
            if match_share > 0.0 {
                let stored = textureLoad(light_filtered, tap, 0);
                let seen = stored.rgb
                    + frame.ambient * (stored.a * sky_surface_light(position, normal));
                if match_share >= 1.0 {
                    return seen;
                }
                return mix(hidden_light(position, normal), seen, match_share);
            }
        }
    }
    return hidden_light(position, normal);
}

// The radiance seen along the ray from `origin`: the lit surface it hits
// behind the fog between, fading into the sky as the hit nears the end of the
// ray's reach, or the sky.
fn reflected_radiance(origin: vec3<f32>, direction: vec3<f32>) -> vec3<f32> {
    let environment = reflected_environment(direction);
    var hit: Hit;
    if !world_trace_closest(origin, direction, REFLECTION_DISTANCE, &hit) {
        return environment;
    }
    let record = grids[hit.grid];
    let color = palette_color(record.palette_offset, hit.material);
    let normal = grid_to_world_normal(record, face_normal(hit.face));
    let position = origin + direction * hit.t;
    var shaded = color.rgb * (light_at_hit(position, normal) + CONSTANT_LIGHT + color.a);
    if frame.fog_enabled != 0u {
        shaded = mix(
                fog_radiance(),
                shaded,
                fog_transmittance(origin, direction, min(hit.t, frame.fog_distance)),
            );
    }
    shaded = min(shaded, vec3<f32>(REFLECTION_CEILING / max(frame.exposure, 1e-3)));
    var fade = hit.t / REFLECTION_DISTANCE;
    fade *= fade;
    fade *= fade;
    return mix(shaded, environment, fade);
}

// What the surface point at `position` mirrored a frame ago, from the pixel
// it was in then; the fourth component is its reflectivity then, or minus one
// when it was off the screen.
fn reflection_history(position: vec3<f32>, surface: u32) -> vec4<f32> {
    let previous = previous_position(position, surface);
    let clip = frame.prev_view_projection * vec4<f32>(previous, 1.0);
    if clip.w <= 0.0 {
        return vec4<f32>(0.0, 0.0, 0.0, -1.0);
    }
    let ndc = clip.xy / clip.w;
    if any(abs(ndc) >= vec2<f32>(1.0)) {
        return vec4<f32>(0.0, 0.0, 0.0, -1.0);
    }
    let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    let tap = min(
            vec2<i32>(uv * vec2<f32>(frame.extent) * 0.5),
            vec2<i32>(visibility_extent()) - 1,
        );
    return textureLoad(reflection_history_in, tap, 0);
}

// Traces what one half resolution pixel mirrors: the radiance in `rgb` and
// how much of it shows in `a`, zero where the surface does not reflect.
@compute @workgroup_size(8, 8, 1)
fn main(@builtin(global_invocation_id) thread_id: vec3<u32>) {
    let vpx = vec2<i32>(thread_id.xy);
    if any(thread_id.xy >= visibility_extent()) {
        return;
    }
    let px = min(representative_pixel(vpx), vec2<i32>(frame.extent) - 1);
    let position = textureLoad(gbuffer_position, px, 0);
    var mirrored = vec4<f32>(0.0);
    if position.w > 0.0 {
        let surface = textureLoad(gbuffer_surface, px, 0).x;
        let material = textureLoad(gbuffer_material, px, 0);
        let roughness = saturate(material.r);
        let normal = surface_normal(surface);
        let incident = select(
                normalize(position.xyz - frame.camera_position),
                frame.camera_forward,
                frame.orthographic != 0u,
            );
        let reflectivity = reflectivity_of(roughness, material.g, normal, incident);
        if reflectivity > REFLECTIVITY_FLOOR && !surface_is_glass(surface) {
            let mirror = reflect(incident, normal);
            let own_light = textureLoad(light_filtered, vpx, 0);
            let sheen = blurred_environment(mirror) * own_light.a;
            let traced = saturate((SHEEN_ROUGHNESS - roughness) / SHEEN_FADE);
            mirrored = vec4<f32>(sheen, saturate(reflectivity));
            if traced > 0.0 {
                let turn = vec3<f32>(rand2(thread_id.xy, 53u), rand2(thread_id.xy, 59u).x) * 2.0
                    - 1.0;
                var direction = normalize(mirror + turn * (ROUGH_DEVIATION * roughness));
                if dot(direction, normal) <= 0.0 {
                    direction = mirror;
                }
                let seen = reflected_radiance(position.xyz + normal * 0.03, direction);
                mirrored = vec4<f32>(mix(sheen, seen, traced), mirrored.a);
                let history = reflection_history(position.xyz, surface);
                if history.a >= 0.0 {
                    let share = min(roughness * ROUGH_HISTORY_RISE, ROUGH_HISTORY_SHARE)
                        * saturate(1.0 - abs(history.a - mirrored.a) * 10.0);
                    mirrored = mix(mirrored, history, share);
                }
            }
        }
    }
    textureStore(reflection_history_out, vpx, mirrored);
    textureStore(reflection_out, vpx, mirrored);
}
