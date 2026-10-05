#include "command/address.hpp"

#include <algorithm>
#include <system_error>

namespace voxel::cli {

bool parse_address(std::string_view text, Address& address) {
    address = Address{};
    if (text.empty()) {
        return false;
    }
    std::string_view head = text;
    const std::size_t at = head.rfind('@');
    if (at != std::string_view::npos) {
        const std::optional<Guid> instance =
            guid_from_string(head.substr(at + 1));
        if (!instance.has_value()) {
            return false;
        }
        address.instance = *instance;
        head = head.substr(0, at);
    }
    const std::size_t hash = head.rfind('#');
    if (hash == std::string_view::npos) {
        if (const std::optional<Guid> whole = guid_from_string(head);
            whole.has_value()) {
            address.entity = *whole;
            return true;
        }
        address.document = std::string{head};
        return true;
    }
    address.document = std::string{head.substr(0, hash)};
    const std::string_view entity = head.substr(hash + 1);
    if (entity.empty()) {
        return true;
    }
    const std::optional<Guid> value = guid_from_string(entity);
    if (!value.has_value()) {
        return false;
    }
    address.entity = *value;
    return true;
}

std::string format_address(std::string_view document, Guid entity,
                           Guid instance) {
    std::string text{document};
    if (entity.valid()) {
        text.push_back('#');
        text += to_string(entity);
    }
    if (instance.valid()) {
        text.push_back('@');
        text += to_string(instance);
    }
    return text;
}

std::optional<Located> resolve_document(Context& context,
                                        std::string_view document,
                                        Failure& failure) {
    if (document.empty()) {
        failure = Failure{ExitCode::Usage,
                          "no_document",
                          "This command needs a document",
                          {},
                          {}};
        return std::nullopt;
    }
    std::string relative{document};
    if (const std::optional<Guid> asset = guid_from_string(document);
        asset.has_value()) {
        relative = context.assets().index().path_for(*asset);
        if (relative.empty()) {
            failure = Failure{ExitCode::Usage,
                              "unknown_asset",
                              "No asset in this project has the identity " +
                                  std::string{document},
                              std::string{document},
                              {}};
            return std::nullopt;
        }
    }
    Located located;
    located.relative = relative;
    located.path = context.absolute(std::filesystem::path{relative});
    std::error_code problem;
    if (!std::filesystem::exists(located.path, problem)) {
        failure = Failure{ExitCode::Usage,
                          "no_such_document",
                          relative + " does not exist",
                          relative,
                          {}};
        return std::nullopt;
    }
    const std::string extension = located.path.extension().generic_string();
    if (extension == ".scene") {
        located.kind = authoring::DocumentKind::Scene;
    } else if (extension == ".prefab") {
        located.kind = authoring::DocumentKind::Prefab;
    } else if (extension == ".ui") {
        located.kind = authoring::DocumentKind::Ui;
    } else {
        failure = Failure{ExitCode::Usage,
                          "not_a_document",
                          relative + " is not a scene, a prefab or an "
                                     "interface",
                          relative,
                          {}};
        return std::nullopt;
    }
    located.asset = context.assets().index().id_for(located.relative);
    return located;
}

} // namespace voxel::cli
