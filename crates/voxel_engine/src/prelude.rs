//! What a game imports: `use voxel_engine::prelude::*;`.

pub use voxel_document::{
    AssetReference, Color, ComponentSchema, EntityReference, Guid, PropertyOverride,
    PropertySchema, PropertyType, PropertyValue,
};
pub use voxel_math::{Aabb, Basis, Mat4, Quat, Transform, Vec3};
pub use voxel_render::frame::LightKind;
pub use voxel_stage::{
    AnimationEvent, AnimationStatusEvent, AnimationStatusKind, BodyKind, Camera, ChangeKind,
    ContactEvent, ContactPhase, FoliageWorld, Light, SceneChange, VoxelBodyBlueprint,
    VoxelBodyConfig, VoxelDestructionEvent, WaterColumn, WaterField, WaterSample, WaterWorld,
};

pub use crate::property;
pub use crate::{
    App, AppContext, AssetLibrary, Behavior, BehaviorContext, BehaviorId, ComponentRegistry,
    EngineError, EngineResult, EntityHandle, FileDrop, FixedFrameInfo, FrameInfo, Handle, InputMap,
    InputState, Runtime, Scene, SpawnRequest, SpawnResult, SpawnState, SpawnToken,
};
