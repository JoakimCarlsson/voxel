#include "assets/document_bridge.hpp"
#include "assets/file_io.hpp"

#include <utility>
#include <voxel/game_schema.hpp>

namespace voxel {

std::string write_game_schema(const GameSchema& schema) {
    ByteWriter request;
    put_game_schema(request, schema);
    return answer_text(document_call(DocumentOp::SchemaWrite, request));
}

GameSchema read_game_schema(std::string_view source) {
    ByteWriter request;
    request.string(source);
    const std::vector<std::uint8_t> answer =
        document_call(DocumentOp::SchemaRead, request);
    ByteReader reader{answer};
    return get_game_schema(reader);
}

GameSchema export_game_schema(const ComponentRegistry& registry,
                              std::string build_id) {
    GameSchema schema;
    schema.build_id = std::move(build_id);
    schema.fingerprint = registry.fingerprint();
    for (const ComponentTypeDescriptor& type : registry.types()) {
        if (type.source == ComponentSource::Game) {
            schema.types.push_back(type);
        }
    }
    return schema;
}

void save_game_schema(const GameSchema& schema,
                      const std::filesystem::path& path) {
    replace_text_file(path, write_game_schema(schema), {});
}

GameSchema load_game_schema(const std::filesystem::path& path) {
    return read_game_schema(read_text_file(path));
}

void apply_game_schema(const GameSchema& schema, ComponentRegistry& registry) {
    registry.remove_source(ComponentSource::Game);
    for (const ComponentTypeDescriptor& type : schema.types) {
        registry.add(type);
    }
}

std::string executable_identity(const std::filesystem::path& executable) {
    ByteWriter request;
    request.string(path_text(executable));
    return answer_text(document_call(DocumentOp::ExecutableIdentity, request));
}

} // namespace voxel
