//! The steps the entity, component and prefab commands share: reading an
//! address, opening its document and finding the node it names.

use voxel_authoring::document::DocumentKind;
use voxel_document::Guid;

use super::describe::describe_node;
use crate::command::{
    Address, Context, DocumentHandle, format_address, parse_address, resolve_node,
};
use crate::output::{ExitCode, Failure, OpResult, Value, fields};

/// A node of an open document together with the address that named it.
pub struct Site {
    /// The open document holding the node.
    pub handle: DocumentHandle,
    /// The node.
    pub node: Guid,
    /// The parsed address, with its instance part when it had one.
    pub address: Address,
}

/// The failure for text that is not an address; `named` adds the text as the
/// failure's address.
pub fn unreadable_address(text: &str, named: bool) -> Failure {
    let failure = Failure::new(
        ExitCode::Usage,
        "bad_address",
        format!("Could not read the address {text}"),
    );
    if named {
        Failure {
            address: text.to_owned(),
            ..failure
        }
    } else {
        failure
    }
}

/// Parses an address; `named` adds the text to the failure of a bad one.
pub fn read_address(text: &str, named: bool) -> Result<Address, Failure> {
    parse_address(text).ok_or_else(|| unreadable_address(text, named))
}

/// Parses an address that may be absent: empty text is an empty address.
pub fn read_optional_address(text: &str) -> Result<Address, Failure> {
    if text.is_empty() {
        return Ok(Address::default());
    }
    read_address(text, true)
}

/// Opens the document an address names and resolves its entity.
pub fn locate_node(context: &mut Context, text: &str, named: bool) -> Result<Site, Failure> {
    let address = read_address(text, named)?;
    let handle = context.document(&address.document)?;
    let node = resolve_node(context.open_document(handle), &address)?;
    Ok(Site {
        handle,
        node,
        address,
    })
}

/// The address of a node in an open document.
pub fn node_address(context: &Context, handle: DocumentHandle, node: Guid) -> String {
    format_address(
        &context.open_document(handle).located.relative,
        node,
        Guid::NONE,
    )
}

/// The path of an open document relative to the asset root.
pub fn relative_path(context: &Context, handle: DocumentHandle) -> String {
    context.open_document(handle).located.relative.clone()
}

/// Turns the outcome of a command body into the result a command returns.
pub fn finish(outcome: Result<OpResult, Failure>) -> OpResult {
    match outcome {
        Ok(result) => result,
        Err(failure) => failure.into(),
    }
}

/// Describes the node an address names, or the document when it names none.
pub fn show_address(context: &mut Context, text: &str) -> Result<OpResult, Failure> {
    let address = read_address(text, false)?;
    let handle = context.document(&address.document)?;
    let open = context.open_document(handle);
    if !address.entity.valid() {
        let content = open.document.content();
        let mut out = Value::object();
        out.set("document", open.located.relative.as_str());
        out.set("asset", open.located.asset.to_text());
        out.set(
            "kind",
            if open.document.kind() == DocumentKind::Scene {
                "scene"
            } else {
                "prefab"
            },
        );
        out.set("entities", Value::count(content.entities.len()));
        out.set("instances", Value::count(content.instances.len()));
        return Ok(fields(out));
    }
    let node = resolve_node(open, &address)?;
    Ok(fields(describe_node(
        open.document.content(),
        node,
        &open.located.relative,
        context.registry(),
        true,
    )))
}
