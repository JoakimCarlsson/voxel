//! Parsing and formatting document addresses.

use voxel_cli::command::{Address, format_address, parse_address};
use voxel_document::Guid;

use crate::common::some;

/// Parses and formats every address form and rejects malformed ones.
#[test]
fn address_forms() {
    let entity = Guid::generate();
    let instance = Guid::generate();

    let parsed = some(parse_address("Levels/arena.scene"), "a document address");
    assert_eq!(parsed.document, "Levels/arena.scene");
    assert!(!parsed.entity.valid());
    assert!(!parsed.instance.valid());

    let with_entity = format!("Levels/arena.scene#{}", entity.to_text());
    let parsed = some(parse_address(&with_entity), "an entity address");
    assert_eq!(parsed.document, "Levels/arena.scene");
    assert_eq!(parsed.entity, entity);
    assert!(!parsed.instance.valid());

    let with_instance = format!("{with_entity}@{}", instance.to_text());
    let parsed = some(parse_address(&with_instance), "an instance address");
    assert_eq!(parsed.document, "Levels/arena.scene");
    assert_eq!(parsed.entity, entity);
    assert_eq!(parsed.instance, instance);

    let asset = Guid::generate();
    let by_asset = format!("{}#{}", asset.to_text(), entity.to_text());
    let parsed = some(parse_address(&by_asset), "an asset identity address");
    assert_eq!(parsed.document, asset.to_text());
    assert_eq!(parsed.entity, entity);

    let parsed: Address = some(parse_address(&entity.to_text()), "a bare entity address");
    assert!(parsed.document.is_empty());
    assert_eq!(parsed.entity, entity);

    assert!(parse_address("").is_none());
    assert!(parse_address("Levels/arena.scene#not-a-guid").is_none());
    assert!(parse_address(&format!("Levels/arena.scene#{}@nope", entity.to_text())).is_none());

    assert_eq!(
        format_address("Levels/arena.scene", entity, Guid::NONE),
        with_entity
    );
    assert_eq!(
        format_address("Levels/arena.scene", entity, instance),
        with_instance
    );
    assert_eq!(
        format_address("Levels/arena.scene", Guid::NONE, Guid::NONE),
        "Levels/arena.scene"
    );
}
