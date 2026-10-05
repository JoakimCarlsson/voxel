//! The realization calls: Rust walks an authored document and decides the order
//! in which the host creates entities and components, and asks the host to
//! perform each step that touches a document, an adapter or the scene.
//!
//! Every pointer argument is to memory the caller owns, read or written during
//! the call and never kept; text the host leaves is valid until its next
//! callback.

#![allow(
    unsafe_code,
    reason = "this module is where the caller's raw pointers become slices and references"
)]

use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::slice;

use voxel_math::Transform;
use voxel_scene::{
    Abort, Class, ComponentInfo, EntityConfig, EntityInfo, Guid, Handle, InstanceInfo,
    RealizeConfig, RealizeHost, realize_document, realize_scene,
};

use super::audio_types::HandleC;

/// Mirrors `VoxelGuid`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct GuidC {
    /// The high word.
    pub high: u64,
    /// The low word.
    pub low: u64,
}

impl From<GuidC> for Guid {
    /// Reads an identifier from its C layout.
    fn from(value: GuidC) -> Self {
        Self {
            high: value.high,
            low: value.low,
        }
    }
}

impl From<Guid> for GuidC {
    /// Writes an identifier to its C layout.
    fn from(value: Guid) -> Self {
        Self {
            high: value.high,
            low: value.low,
        }
    }
}

/// Mirrors `VoxelRealizeIo`: what Rust and the host pass each other for one op.
#[repr(C)]
pub struct IoC {
    /// A document in.
    document: u32,
    /// One when `instance` names an enclosing instance.
    has_instance: u32,
    /// An instance in or out.
    instance: u32,
    /// A position, an index or a count in.
    index: u32,
    /// An identifier in or out.
    id: GuidC,
    /// A parent identifier out.
    parent: GuidC,
    /// An entity in.
    entity: HandleC,
    /// A handle out.
    handle: HandleC,
    /// A transform in or out.
    transform: Transform,
    /// A flag in or out.
    flag: u32,
    /// A count out: groups of an entity.
    groups: u32,
    /// A count out: components of an entity.
    components: u32,
    /// A component class out.
    class: u32,
    /// One when a component is a camera.
    camera: u32,
    /// One when a camera asks to be current.
    current: u32,
    /// Text in or out.
    text: *const u8,
    /// The length of the text.
    text_length: usize,
    /// An array in or out.
    items: *const c_void,
    /// Elements at `items`.
    item_count: usize,
}

const _: () = {
    assert!(size_of::<IoC>() == 168);
    assert!(std::mem::offset_of!(IoC, transform) == 64);
    assert!(std::mem::offset_of!(IoC, text) == 136);
};

/// The steps Rust asks the host to perform.
#[repr(u32)]
#[derive(Clone, Copy)]
enum Op {
    /// The entity nodes of a document.
    EntityNodes = 0,
    /// An effective entity record.
    Entity = 1,
    /// A group of the kept record.
    Group = 2,
    /// A component of the kept record.
    Component = 3,
    /// Whether a document has an instance.
    HasInstance = 4,
    /// How many instances a document has.
    InstanceCount = 5,
    /// An instance of a document.
    Instance = 6,
    /// Load the prefab of an instance.
    Prefab = 7,
    /// Create an entity.
    CreateEntity = 8,
    /// Add an entity to a group.
    AddGroup = 9,
    /// Create a component.
    CreateComponent = 10,
    /// Find the camera of an entity.
    FindCamera = 11,
    /// Whether the current camera is live.
    HasCurrentCamera = 12,
    /// Make a camera current.
    SetCurrentCamera = 13,
    /// Whether an entity is live.
    HasEntity = 14,
    /// Destroy an entity.
    DestroyEntity = 15,
    /// Record a realized entity.
    PushEntity = 16,
    /// Record a behaviour component.
    PushBehavior = 17,
    /// Record a camera.
    PushCamera = 18,
    /// Record a diagnostic.
    PushDiagnostic = 19,
    /// Record the root.
    SetRoot = 20,
    /// Apply the scene settings.
    ApplySettings = 21,
    /// Read the starting camera.
    StartingCamera = 22,
}

/// The call that performs one op; returns nonzero when it failed.
type PerformC = unsafe extern "C" fn(user: *mut c_void, op: u32, io: *mut IoC) -> i32;

/// The host as C++ lays it out; mirrors `VoxelRealizeHost`.
#[repr(C)]
pub struct HostC {
    /// Passed back to every call.
    user: *mut c_void,
    /// Performs one op.
    perform: PerformC,
}

/// Mirrors `VoxelRealizeConfig`.
#[repr(C)]
pub struct ConfigC {
    /// The name of the root.
    name: *const u8,
    /// The length of the name.
    name_length: usize,
    /// The transform of the root.
    transform: Transform,
    /// The parent of the top-level records.
    parent: HandleC,
    /// Nonzero when a root is created.
    create_root: u32,
    /// Nonzero when a camera that asks becomes current.
    activate_camera: u32,
}

const _: () = assert!(size_of::<ConfigC>() == 80);

/// The status of a call that finished.
const STATUS_OK: i32 = 0;

/// The status of a call that stopped on a failure the host keeps.
const STATUS_HOST: i32 = 1;

/// The status of a call that stopped on prefab instances nested too deeply.
const STATUS_TOO_DEEP: i32 = 2;

/// The status of a call that panicked.
const STATUS_PANIC: i32 = 0xFF00;

/// The host behind its callback.
struct Callback<'a> {
    /// The callback table.
    host: &'a HostC,
}

/// The empty handle.
const NONE: HandleC = HandleC {
    index: 0,
    generation: 0,
};

impl Callback<'_> {
    /// An empty io.
    const fn io() -> IoC {
        IoC {
            document: 0,
            has_instance: 0,
            instance: 0,
            index: 0,
            id: GuidC { high: 0, low: 0 },
            parent: GuidC { high: 0, low: 0 },
            entity: NONE,
            handle: NONE,
            transform: Transform::IDENTITY,
            flag: 0,
            groups: 0,
            components: 0,
            class: 0,
            camera: 0,
            current: 0,
            text: std::ptr::null(),
            text_length: 0,
            items: std::ptr::null(),
            item_count: 0,
        }
    }

    /// Performs an op.
    fn perform(&mut self, op: Op, io: &mut IoC) -> Result<(), Abort> {
        // SAFETY: the caller of the entry point guarantees the callback may be
        // called with its `user` pointer and a valid io for the call.
        let failed = unsafe { (self.host.perform)(self.host.user, op as u32, io) };
        if failed == 0 {
            Ok(())
        } else {
            Err(Abort::Host)
        }
    }

    /// Performs an op and returns its io. A failure unwinds the call, so that the
    /// caller rethrows the exception the host kept.
    fn run(&mut self, op: Op, prepare: impl FnOnce(&mut IoC)) -> IoC {
        let mut io = Self::io();
        prepare(&mut io);
        if self.perform(op, &mut io).is_err() {
            std::panic::resume_unwind(Box::new(()));
        }
        io
    }

    /// The text the host left.
    fn text(io: &IoC) -> String {
        if io.text.is_null() {
            return String::new();
        }
        // SAFETY: the host leaves `text_length` bytes at `text`, valid until its
        // next callback.
        String::from_utf8_lossy(unsafe { slice::from_raw_parts(io.text, io.text_length) })
            .into_owned()
    }

    /// Fills the io with text for the host to read.
    fn with_text(io: &mut IoC, text: &str) {
        io.text = text.as_ptr();
        io.text_length = text.len();
    }

    /// Runs an op that records an entity or behaviour under a path.
    fn push_path(&mut self, op: Op, path: &[Guid], prepare: impl FnOnce(&mut IoC)) {
        let wire: Vec<GuidC> = path.iter().map(|id| (*id).into()).collect();
        let mut io = Self::io();
        io.items = wire.as_ptr().cast();
        io.item_count = wire.len();
        prepare(&mut io);
        let _ = self.perform(op, &mut io);
    }
}

impl RealizeHost for Callback<'_> {
    /// The entity nodes of a document.
    fn entity_nodes(&mut self, document: u32) -> Vec<Guid> {
        let io = self.run(Op::EntityNodes, |io| io.document = document);
        if io.items.is_null() || io.item_count == 0 {
            return Vec::new();
        }
        // SAFETY: the host leaves `item_count` identifiers at `items`, valid
        // until its next callback.
        unsafe { slice::from_raw_parts(io.items.cast::<GuidC>(), io.item_count) }
            .iter()
            .map(|id| (*id).into())
            .collect()
    }

    /// An effective entity record.
    fn entity(&mut self, document: u32, instance: Option<u32>, id: Guid) -> EntityInfo {
        let io = self.run(Op::Entity, |io| {
            io.document = document;
            io.has_instance = u32::from(instance.is_some());
            io.instance = instance.unwrap_or(0);
            io.id = id.into();
        });
        let name = Self::text(&io);
        let groups = (0..io.groups)
            .map(|index| Self::text(&self.run(Op::Group, |io| io.index = index)))
            .collect();
        let components = (0..io.components)
            .map(|index| {
                let item = self.run(Op::Component, |io| io.index = index);
                ComponentInfo {
                    kind: Self::text(&item),
                    class: match item.class {
                        0 => Class::Disabled,
                        1 => Class::Unavailable,
                        2 => Class::Behaviour,
                        _ => Class::Adapter,
                    },
                    camera: item.camera != 0,
                    current: item.current != 0,
                }
            })
            .collect();
        EntityInfo {
            id: io.id.into(),
            parent: io.parent.into(),
            name,
            transform: io.transform,
            active: io.flag != 0,
            groups,
            components,
        }
    }

    /// Whether a document has an instance.
    fn has_instance(&mut self, document: u32, id: Guid) -> bool {
        self.run(Op::HasInstance, |io| {
            io.document = document;
            io.id = id.into();
        })
        .flag
            != 0
    }

    /// How many instances a document has.
    fn instance_count(&mut self, document: u32) -> u32 {
        self.run(Op::InstanceCount, |io| io.document = document)
            .index
    }

    /// An instance of a document.
    fn instance(&mut self, document: u32, enclosing: Option<u32>, position: u32) -> InstanceInfo {
        let io = self.run(Op::Instance, |io| {
            io.document = document;
            io.has_instance = u32::from(enclosing.is_some());
            io.instance = enclosing.unwrap_or(0);
            io.index = position;
        });
        InstanceInfo {
            index: io.instance,
            id: io.id.into(),
            parent: io.parent.into(),
            name: Self::text(&io),
            transform: io.transform,
            active: io.flag != 0,
        }
    }

    /// Loads the prefab of an instance.
    fn prefab(&mut self, instance: u32) -> Result<u32, Abort> {
        let mut io = Self::io();
        io.instance = instance;
        self.perform(Op::Prefab, &mut io)?;
        Ok(io.document)
    }

    /// Creates an entity.
    fn create_entity(&mut self, config: &EntityConfig) -> Result<Handle, Abort> {
        let mut io = Self::io();
        Self::with_text(&mut io, &config.name);
        io.transform = config.transform;
        io.entity = config.parent.into();
        io.flag = u32::from(config.active);
        self.perform(Op::CreateEntity, &mut io)?;
        Ok(io.handle.into())
    }

    /// Adds an entity to a group.
    fn add_group(&mut self, entity: Handle, group: &str) -> Result<(), Abort> {
        let mut io = Self::io();
        io.entity = entity.into();
        Self::with_text(&mut io, group);
        self.perform(Op::AddGroup, &mut io)
    }

    /// Creates a component.
    fn create_component(&mut self, entity: Handle, index: u32) -> Result<(), Abort> {
        let mut io = Self::io();
        io.entity = entity.into();
        io.index = index;
        self.perform(Op::CreateComponent, &mut io)
    }

    /// Finds the camera of an entity.
    fn find_camera(&mut self, entity: Handle) -> Handle {
        self.run(Op::FindCamera, |io| io.entity = entity.into())
            .handle
            .into()
    }

    /// Whether the current camera is live.
    fn has_current_camera(&mut self) -> bool {
        self.run(Op::HasCurrentCamera, |_| ()).flag != 0
    }

    /// Makes a camera current.
    fn set_current_camera(&mut self, camera: Handle) -> Result<(), Abort> {
        let mut io = Self::io();
        io.handle = camera.into();
        self.perform(Op::SetCurrentCamera, &mut io)
    }

    /// Whether an entity is live.
    fn has_entity(&mut self, entity: Handle) -> bool {
        self.run(Op::HasEntity, |io| io.entity = entity.into()).flag != 0
    }

    /// Destroys an entity.
    fn destroy_entity(&mut self, entity: Handle) -> Result<(), Abort> {
        let mut io = Self::io();
        io.entity = entity.into();
        self.perform(Op::DestroyEntity, &mut io)
    }

    /// Records a realized entity.
    fn push_entity(&mut self, path: &[Guid], id: Guid, handle: Handle) {
        self.push_path(Op::PushEntity, path, |io| {
            io.id = id.into();
            io.handle = handle.into();
        });
    }

    /// Records a behaviour component.
    fn push_behavior(&mut self, path: &[Guid], id: Guid, handle: Handle, index: u32) {
        self.push_path(Op::PushBehavior, path, |io| {
            io.id = id.into();
            io.handle = handle.into();
            io.index = index;
        });
    }

    /// Records a camera.
    fn push_camera(&mut self, camera: Handle) {
        self.run(Op::PushCamera, |io| io.handle = camera.into());
    }

    /// Records a diagnostic.
    fn push_diagnostic(&mut self, text: &str) {
        self.run(Op::PushDiagnostic, |io| Self::with_text(io, text));
    }

    /// Records the root.
    fn set_root(&mut self, root: Handle) {
        self.run(Op::SetRoot, |io| io.handle = root.into());
    }

    /// Applies the scene settings.
    fn apply_settings(&mut self) {
        self.run(Op::ApplySettings, |_| ());
    }

    /// Reads the starting camera.
    fn starting_camera(&mut self) -> Guid {
        self.run(Op::StartingCamera, |_| ()).id.into()
    }
}

/// Maps the outcome of a realization to a status.
fn status_of(outcome: Result<(), Abort>) -> i32 {
    match outcome {
        Ok(()) => STATUS_OK,
        Err(Abort::Host) => STATUS_HOST,
        Err(Abort::TooDeep) => STATUS_TOO_DEEP,
    }
}

/// Realizes the document the host holds as document zero.
///
/// # Safety
///
/// `host` and `config` must be null or point to valid structs for the duration
/// of the call; the host's callback may be called with its `user` pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_scene_realize_document(
    host: *const HostC,
    config: *const ConfigC,
) -> i32 {
    // SAFETY: guaranteed by the caller.
    let (Some(host), Some(config)) = (unsafe { host.as_ref() }, unsafe { config.as_ref() }) else {
        return STATUS_PANIC;
    };
    catch_unwind(AssertUnwindSafe(|| {
        let name = if config.name.is_null() {
            String::new()
        } else {
            // SAFETY: the caller guarantees `name_length` bytes at `name`.
            String::from_utf8_lossy(unsafe {
                slice::from_raw_parts(config.name, config.name_length)
            })
            .into_owned()
        };
        let config = RealizeConfig {
            name,
            transform: config.transform,
            parent: config.parent.into(),
            create_root: config.create_root != 0,
            activate_camera: config.activate_camera != 0,
        };
        let mut callback = Callback { host };
        status_of(realize_document(&mut callback, 0, &config).map(|_| ()))
    }))
    .unwrap_or(STATUS_PANIC)
}

/// Realizes the scene asset the host holds, document zero being its content.
///
/// # Safety
///
/// `host` must be null or point to a valid struct for the duration of the call;
/// its callback may be called with its `user` pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn voxel_scene_realize_scene(host: *const HostC) -> i32 {
    // SAFETY: guaranteed by the caller.
    let Some(host) = (unsafe { host.as_ref() }) else {
        return STATUS_PANIC;
    };
    catch_unwind(AssertUnwindSafe(|| {
        let mut callback = Callback { host };
        status_of(realize_scene(&mut callback).map(|_| ()))
    }))
    .unwrap_or(STATUS_PANIC)
}
