#pragma once

#include <array>
#include <cstddef>
#include <cstdint>
#include <string>
#include <utility>
#include <vector>
#include <voxel/vox_model.hpp>

namespace voxel::test {

using Bytes = std::vector<std::byte>;
using Dict = std::vector<std::pair<std::string, std::string>>;
using VoxCell = std::array<std::uint8_t, 4>;

inline void put_id(Bytes& out, const char* id) {
    for (std::size_t i = 0; i < 4; ++i) {
        out.push_back(static_cast<std::byte>(id[i]));
    }
}

inline void put_u32(Bytes& out, std::uint32_t value) {
    for (std::size_t i = 0; i < 4; ++i) {
        out.push_back(static_cast<std::byte>((value >> (8 * i)) & 0xFFU));
    }
}

inline void put_i32(Bytes& out, std::int32_t value) {
    put_u32(out, static_cast<std::uint32_t>(value));
}

inline void put_text(Bytes& out, const std::string& value) {
    put_u32(out, static_cast<std::uint32_t>(value.size()));
    for (const char character : value) {
        out.push_back(static_cast<std::byte>(character));
    }
}

inline void put_dict(Bytes& out, const Dict& dict) {
    put_u32(out, static_cast<std::uint32_t>(dict.size()));
    for (const auto& entry : dict) {
        put_text(out, entry.first);
        put_text(out, entry.second);
    }
}

inline void put_chunk(Bytes& out, const char* id, const Bytes& body) {
    put_id(out, id);
    put_u32(out, static_cast<std::uint32_t>(body.size()));
    put_u32(out, 0);
    out.insert(out.end(), body.begin(), body.end());
}

inline void put_size(Bytes& out, GridDims dims) {
    Bytes body;
    put_u32(body, dims.x);
    put_u32(body, dims.y);
    put_u32(body, dims.z);
    put_chunk(out, "SIZE", body);
}

inline void put_voxels(Bytes& out, const std::vector<VoxCell>& cells) {
    Bytes body;
    put_u32(body, static_cast<std::uint32_t>(cells.size()));
    for (const VoxCell& cell : cells) {
        for (const std::uint8_t component : cell) {
            body.push_back(static_cast<std::byte>(component));
        }
    }
    put_chunk(out, "XYZI", body);
}

inline void put_palette(Bytes& out, VoxCell color) {
    Bytes body;
    for (std::size_t entry = 0; entry < 256; ++entry) {
        for (const std::uint8_t component : color) {
            body.push_back(static_cast<std::byte>(component));
        }
    }
    put_chunk(out, "RGBA", body);
}

inline void put_palette_ramp(Bytes& out) {
    Bytes body;
    for (std::size_t entry = 0; entry < 256; ++entry) {
        const auto level = static_cast<std::uint8_t>(entry);
        body.push_back(static_cast<std::byte>(level));
        body.push_back(static_cast<std::byte>(0));
        body.push_back(static_cast<std::byte>(0));
        body.push_back(static_cast<std::byte>(255));
    }
    put_chunk(out, "RGBA", body);
}

inline void put_index_map(Bytes& out) {
    Bytes body;
    for (std::size_t entry = 0; entry < 256; ++entry) {
        body.push_back(static_cast<std::byte>((entry + 193) % 256));
    }
    put_chunk(out, "IMAP", body);
}

struct TransformSpec {
    std::int32_t id{};
    std::int32_t child{};
    std::string name;
    std::string translation;
    std::string rotation;
};

inline void put_transform(Bytes& out, const TransformSpec& spec) {
    Bytes body;
    put_i32(body, spec.id);
    Dict attributes;
    if (!spec.name.empty()) {
        attributes.emplace_back("_name", spec.name);
    }
    put_dict(body, attributes);
    put_i32(body, spec.child);
    put_i32(body, -1);
    put_i32(body, 0);
    put_i32(body, 1);
    Dict frame;
    if (!spec.translation.empty()) {
        frame.emplace_back("_t", spec.translation);
    }
    if (!spec.rotation.empty()) {
        frame.emplace_back("_r", spec.rotation);
    }
    put_dict(body, frame);
    put_chunk(out, "nTRN", body);
}

inline void put_group(Bytes& out, std::int32_t id,
                      const std::vector<std::int32_t>& children) {
    Bytes body;
    put_i32(body, id);
    put_dict(body, Dict{});
    put_i32(body, static_cast<std::int32_t>(children.size()));
    for (const std::int32_t child : children) {
        put_i32(body, child);
    }
    put_chunk(out, "nGRP", body);
}

struct ShapeSpec {
    std::int32_t id{};
    std::int32_t model{};
};

inline void put_shape(Bytes& out, const ShapeSpec& spec) {
    Bytes body;
    put_i32(body, spec.id);
    put_dict(body, Dict{});
    put_i32(body, 1);
    put_i32(body, spec.model);
    put_dict(body, Dict{});
    put_chunk(out, "nSHP", body);
}

struct FileSpec {
    std::uint32_t version{150};
    const char* magic{"VOX "};
};

[[nodiscard]] inline Bytes wrap(const FileSpec& spec, const Bytes& children) {
    Bytes file;
    put_id(file, spec.magic);
    put_u32(file, spec.version);
    put_id(file, "MAIN");
    put_u32(file, 0);
    put_u32(file, static_cast<std::uint32_t>(children.size()));
    file.insert(file.end(), children.begin(), children.end());
    return file;
}

} // namespace voxel::test
