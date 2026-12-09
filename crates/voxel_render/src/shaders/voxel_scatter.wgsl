// Copies stretches of voxel words into the voxel buffer.
//
// A hole blown out of a building changes the voxels of tens of thousands of
// rows, a few dozen voxels in each, with the voxels between them unchanged.
// A copy for every row costs more than the voxels it carries, and one copy
// over all of them sends megabytes that did not change. The upload therefore
// sends the changed voxels of every row packed end to end, with a list that
// says where each stretch of them goes, and this pass puts them there: a
// thread copies one stretch, a word of four voxels at a time. No two
// stretches name the same word of the voxel buffer.

struct Stretch {
    // The first word of the stretch in the voxel buffer.
    target_word: u32,
    // The first word of the stretch among the words sent.
    source_word: u32,
    // The words in the stretch.
    count: u32,
    pad: u32,
}

@group(0) @binding(0) var<storage, read_write> voxels: array<u32>;
@group(0) @binding(1) var<storage, read> sent: array<u32>;
@group(0) @binding(2) var<storage, read> stretches: array<Stretch>;

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    if id.x >= arrayLength(&stretches) {
        return;
    }
    let stretch = stretches[id.x];
    let count = stretch.count;
    for (var word = 0u; word < count; word++) {
        voxels[stretch.target_word + word] = sent[stretch.source_word + word];
    }
}
