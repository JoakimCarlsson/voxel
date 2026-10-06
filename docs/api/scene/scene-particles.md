# Scene particles

The scene layer's glue between authored documents and the [ParticleWorld](particles.md), matching [scene animation](scene-animation.md). The functions live in `voxel_stage::particles`; `Scene` wraps the reload.

```rust
pub fn effect_handle(
    particles: &mut ParticleWorld,
    assets: &mut AssetLibrary,
    reference: &AssetReference,
) -> Result<EffectHandle, String>;

pub fn reload_effect(
    particles: &mut ParticleWorld,
    assets: &mut AssetLibrary,
    asset: Guid,
    effect: &ParticleEffect,
);

impl Scene {
    pub fn reload_particle_effect(&mut self, assets: &mut AssetLibrary, asset: Guid, effect: &ParticleEffect);
    pub fn alive_particles(&self, effect: Guid) -> u32;
}
```

`effect_handle` returns the world's effect for an asset reference, loading it through the asset library the first time and binding it to the asset `Guid`, so an effect shared by many emitters is loaded once. When the library's copy has changed since, because the file was reloaded or the editor added an unsaved edit, the bound effect is replaced first, so realising a document again always picks up the current effect. It resolves the effect's sub emitter the same way, one level deep, and an effect naming itself gets none. An invalid reference returns the default (invalid) handle; a missing file is an `Err`, which fails realisation the way a missing voxel model does.

`reload_effect` replaces the effect bound to `asset`, if one is loaded, and resolves its sub emitter again. The editor calls it on every edit in the Particle Effect panel, so the viewport shows a change before it is saved. `Scene::alive_particles` sums the live particles of the emitters playing an effect asset.

`voxel validate`, `voxel scene validate` and the editor's document diagnostics warn about a `voxel.particle_emitter` with no effect, a speed scale of zero and an amount ratio of zero, alongside the shared document checks.
