# Scene particles

```cpp
#include <voxel/scene_particles.hpp>
```

The scene layer's glue between authored documents and the
[ParticleWorld](particles.md), matching [scene animation](scene-animation.md).

```cpp
ParticleEffectHandle particle_effect_handle(ParticleWorld& particles,
                                            AssetLibrary& assets,
                                            const AssetReference& reference);
void reload_particle_effect(ParticleWorld& particles, AssetLibrary& assets,
                            Guid asset, const ParticleEffectAsset& effect);
std::vector<DocumentDiagnostic>
validate_particles_document(const EntityDocument& document,
                            const ComponentRegistry& registry);
```

`particle_effect_handle` returns the world's effect for an asset reference,
loading it through the asset library the first time and binding it to the asset
`Guid`, so an effect shared by many emitters is loaded once. When the library's copy
has changed since, because the file was reloaded or the editor added an unsaved
edit, the bound effect is replaced first, so realising a document again always
picks up the current effect. It resolves the
effect's sub emitter the same way, one level deep, and an effect naming itself
gets none. An invalid reference returns an invalid handle; a missing file
throws, which fails realisation the way a missing voxel model does.

`reload_particle_effect` replaces the effect bound to `asset`, if one is loaded,
and resolves its sub emitter again. The editor calls it on every edit in the
Particle Effect panel, so the viewport shows a change before it is saved.

`validate_particles_document` warns about a `voxel.particle_emitter` with no
effect, a speed scale of zero and an amount ratio of zero. It is run by
`voxel validate` and `voxel scene validate`, alongside the shared
`validate_document`.
