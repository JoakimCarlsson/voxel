#include "authoring/bridge.hpp"

#include <algorithm>
#include <stdexcept>
#include <utility>

namespace voxel::authoring {
namespace {

/** Bytes of the first answer buffer, grown when Rust asks for more. */
constexpr std::size_t initial_answer_capacity = 4096;
/** Bytes of the buffer that receives a failure message. */
constexpr std::size_t message_capacity = 1024;

} // namespace

std::vector<std::uint8_t> authoring_call(AuthoringOp op, std::uint64_t list,
                                         std::uint64_t subject,
                                         const ByteWriter& request) {
    const std::vector<std::uint8_t>& bytes = request.bytes();
    std::vector<std::uint8_t> answer(
        std::max(initial_answer_capacity, bytes.size() * 2U));
    std::string message(message_capacity, '\0');
    VoxelDocumentBuffer output{answer.data(), answer.size(), 0};
    VoxelDocumentBuffer error{reinterpret_cast<std::uint8_t*>(message.data()),
                              message.size(), 0};
    std::int32_t status =
        voxel_authoring_call(static_cast<std::uint32_t>(op), list, subject,
                             bytes.data(), bytes.size(), &output, &error);
    if (status == voxel_document_buffer_too_small) {
        answer.assign(output.length, 0);
        output = VoxelDocumentBuffer{answer.data(), answer.size(), 0};
        status =
            voxel_authoring_call(static_cast<std::uint32_t>(op), list, subject,
                                 bytes.data(), bytes.size(), &output, &error);
    }
    if (status != voxel_document_ok) {
        message.resize(std::min(error.length, message.size()));
        throw std::runtime_error{message};
    }
    answer.resize(output.length);
    return answer;
}

std::int64_t wire_time(std::filesystem::file_time_type stamp) {
    if (stamp == std::filesystem::file_time_type{}) {
        return 0;
    }
    const auto system =
        std::chrono::clock_cast<std::chrono::system_clock>(stamp);
    return std::chrono::duration_cast<std::chrono::nanoseconds>(
               system.time_since_epoch())
        .count();
}

std::filesystem::file_time_type time_from_wire(std::int64_t nanos) {
    if (nanos <= 0) {
        return {};
    }
    const std::chrono::sys_time<std::chrono::nanoseconds> system{
        std::chrono::nanoseconds{nanos}};
    return std::chrono::time_point_cast<
        std::filesystem::file_time_type::duration>(
        std::chrono::clock_cast<std::filesystem::file_time_type::clock>(
            system));
}

void put_entity_record(ByteWriter& out, const EntityRecord& entity) {
    EntityDocument document;
    document.entities.push_back(entity);
    put_document(out, document);
}

EntityRecord get_entity_record(ByteReader& in) {
    EntityDocument document = get_document(in);
    if (document.entities.empty()) {
        throw std::runtime_error{"the answer holds no entity"};
    }
    return std::move(document.entities.front());
}

void put_component_record(ByteWriter& out, const ComponentRecord& component) {
    EntityRecord holder;
    holder.components.push_back(component);
    put_entity_record(out, holder);
}

void put_instance_record(ByteWriter& out,
                         const PrefabInstanceRecord& instance) {
    EntityDocument document;
    document.instances.push_back(instance);
    put_document(out, document);
}

PrefabInstanceRecord get_instance_record(ByteReader& in) {
    EntityDocument document = get_document(in);
    if (document.instances.empty()) {
        throw std::runtime_error{"the answer holds no instance"};
    }
    return std::move(document.instances.front());
}

void put_state(ByteWriter& out, Guid asset, const EntityDocument& content,
               const SceneSettings& settings) {
    SceneAsset scene;
    scene.id = asset;
    scene.content = content;
    scene.settings = settings;
    put_scene(out, scene);
}

void put_registry(ByteWriter& out, const ComponentRegistry& registry) {
    put_component_types(out, registry.types());
}

void put_guids(ByteWriter& out, std::span<const Guid> guids) {
    out.count(guids.size());
    for (const Guid guid : guids) {
        out.guid(guid);
    }
}

std::vector<Guid> get_guids(ByteReader& in) {
    const std::size_t count = in.count();
    std::vector<Guid> guids;
    guids.reserve(count);
    for (std::size_t index = 0; index < count; ++index) {
        guids.push_back(in.guid());
    }
    return guids;
}

void put_asset_reference(ByteWriter& out, const AssetReference& reference) {
    out.guid(reference.asset);
    out.string(reference.last_known_path);
}

bool read_outcome(ByteReader& in, std::string& error) {
    if (in.boolean()) {
        return true;
    }
    error = in.string();
    return false;
}

} // namespace voxel::authoring
