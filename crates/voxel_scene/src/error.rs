//! The ways an entity operation can be refused.

/// The class of exception the caller raises.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// `std::out_of_range`.
    OutOfRange,
    /// `std::invalid_argument`.
    InvalidArgument,
}

/// Why an operation was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// The handle does not name a live object.
    NotLive,
    /// The parent of a new entity is not live.
    ParentNotLive,
    /// An entity name was empty.
    EmptyName,
    /// A parent is the entity itself or not live.
    ParentInvalid,
    /// A reparenting would make an entity its own ancestor.
    Cycle,
    /// A group name was empty.
    EmptyGroup,
}

impl Error {
    /// The class of exception the caller raises.
    pub const fn kind(self) -> Kind {
        match self {
            Self::NotLive | Self::ParentNotLive => Kind::OutOfRange,
            Self::EmptyName | Self::ParentInvalid | Self::Cycle | Self::EmptyGroup => {
                Kind::InvalidArgument
            }
        }
    }

    /// The message of the exception.
    pub const fn message(self) -> &'static str {
        match self {
            Self::NotLive => "Handle does not refer to a live object",
            Self::ParentNotLive => "Entity parent is not live",
            Self::EmptyName => "Entity name must not be empty",
            Self::ParentInvalid => "Entity parent is invalid",
            Self::Cycle => "Entity hierarchy cannot contain a cycle",
            Self::EmptyGroup => "Group name must not be empty",
        }
    }
}
