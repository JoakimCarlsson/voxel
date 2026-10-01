#include "command/context.hpp"

#include "command/workspace.hpp"

#include <cstdlib>
#include <exception>
#include <system_error>
#include <utility>

namespace voxel::cli {
namespace {

/**
 * @brief Reads an environment variable.
 * @param name The variable name.
 * @return The value, or an empty string when unset.
 */
[[nodiscard]] std::string from_environment(const char* name) {
    const char* value = std::getenv(name);
    return value == nullptr ? std::string{} : std::string{value};
}

} // namespace

Environment read_environment() {
    Environment environment;
    environment.project = from_environment("VOXEL_PROJECT");
    environment.format = from_environment("VOXEL_FORMAT");
    environment.session = from_environment("VOXEL_SESSION");
    environment.no_color = from_environment("VOXEL_NO_COLOR");
    return environment;
}

std::filesystem::path find_project_root(const std::filesystem::path& from) {
    const std::string override_root = from_environment("VOXEL_PROJECT");
    if (!override_root.empty()) {
        const std::filesystem::path candidate{override_root};
        return is_project(candidate) ? candidate : std::filesystem::path{};
    }
    std::error_code failure;
    std::filesystem::path directory =
        std::filesystem::absolute(from, failure).lexically_normal();
    while (true) {
        if (is_project(directory)) {
            return directory;
        }
        const std::filesystem::path parent = directory.parent_path();
        if (parent == directory || parent.empty()) {
            return {};
        }
        directory = parent;
    }
}

/** @brief The private state of a Context. */
struct Context::Impl {
    Listener listener;
    ComponentRegistry registry;
    std::unique_ptr<AssetLibrary> assets;
    std::filesystem::path working_directory;
    std::filesystem::path root;
    std::string schema_message;
    std::vector<std::unique_ptr<OpenDocument>> documents;
    Options options;
    std::optional<GameSchema> schema;
    std::optional<SessionEntry> session;
    ProjectSettings settings;
    bool opened{false};
    bool schema_stale{false};
    bool deferred_saves{false};
};

Context::Context(std::filesystem::path working_directory, Options options)
    : impl_{std::make_unique<Impl>()} {
    impl_->working_directory = std::move(working_directory);
    impl_->options = std::move(options);
    register_builtin_component_types(impl_->registry);
}

Context::~Context() = default;

const Options& Context::options() const noexcept {
    return impl_->options;
}

Options& Context::options() noexcept {
    return impl_->options;
}

const std::filesystem::path& Context::working_directory() const noexcept {
    return impl_->working_directory;
}

std::optional<Failure> Context::open(SchemaPolicy policy) {
    if (impl_->opened) {
        return std::nullopt;
    }
    impl_->root = find_project_root(impl_->working_directory);
    if (impl_->root.empty()) {
        return Failure{ExitCode::NoProject,
                       "no_project",
                       "No project.voxel in " +
                           impl_->working_directory.generic_string() +
                           " or any directory above it",
                       {},
                       {}};
    }
    impl_->settings = load_project(impl_->root);
    impl_->opened = true;

    const std::filesystem::path schema_path =
        project_schema_path(impl_->root, impl_->settings);
    std::error_code failure;
    if (schema_path.empty() || !std::filesystem::exists(schema_path, failure)) {
        impl_->schema_message = "No exported game schema";
        return std::nullopt;
    }
    try {
        GameSchema loaded = load_game_schema(schema_path);
        const std::filesystem::path binary =
            project_binary(impl_->root, impl_->settings);
        const std::string identity = executable_identity(binary);
        impl_->schema_stale = !identity.empty() && loaded.build_id != identity;
        if (impl_->schema_stale) {
            impl_->schema_message =
                "The game schema " + loaded.build_id +
                " is older than the executable; run voxel project build";
        } else {
            impl_->schema_message = "Game schema " + loaded.build_id;
        }
        if (!impl_->schema_stale || policy == SchemaPolicy::Report) {
            apply_game_schema(loaded, impl_->registry);
        }
        impl_->schema = std::move(loaded);
    } catch (const std::exception& problem) {
        impl_->schema_stale = true;
        impl_->schema_message =
            std::string{"Could not read the game schema: "} + problem.what();
        if (policy == SchemaPolicy::Require) {
            return Failure{ExitCode::Document,
                           "schema_unreadable",
                           impl_->schema_message,
                           schema_path.generic_string(),
                           {}};
        }
        return std::nullopt;
    }
    if (impl_->schema_stale && policy == SchemaPolicy::Require) {
        return Failure{ExitCode::Document,
                       "schema_stale",
                       impl_->schema_message,
                       schema_path.generic_string(),
                       {}};
    }
    return std::nullopt;
}

bool Context::opened() const noexcept {
    return impl_->opened;
}

const std::filesystem::path& Context::root() const noexcept {
    return impl_->root;
}

const ProjectSettings& Context::settings() const noexcept {
    return impl_->settings;
}

std::filesystem::path Context::asset_root() const {
    return (impl_->root / impl_->settings.asset_root).lexically_normal();
}

std::filesystem::path Context::state_directory() const {
    return project_state_directory(impl_->root);
}

ComponentRegistry& Context::registry() noexcept {
    return impl_->registry;
}

AssetLibrary& Context::assets() {
    if (!impl_->assets) {
        impl_->assets = std::make_unique<AssetLibrary>(asset_root());
        impl_->assets->index().scan();
    }
    return *impl_->assets;
}

const std::optional<GameSchema>& Context::schema() const noexcept {
    return impl_->schema;
}

bool Context::schema_stale() const noexcept {
    return impl_->schema_stale;
}

const std::string& Context::schema_message() const noexcept {
    return impl_->schema_message;
}

std::filesystem::path
Context::absolute(const std::filesystem::path& relative) const {
    if (relative.is_absolute()) {
        return relative.lexically_normal();
    }
    return (asset_root() / relative).lexically_normal();
}

void Context::set_listener(Listener listener) {
    impl_->listener = std::move(listener);
}

void Context::emit(const Value& event) const {
    if (impl_->listener) {
        impl_->listener(event);
    }
}

std::optional<Failure> Context::attach() {
    Failure failure;
    std::optional<SessionEntry> found =
        choose_session(impl_->root, impl_->options.session, failure);
    if (!found.has_value()) {
        return failure;
    }
    impl_->session = std::move(found);
    return std::nullopt;
}

const SessionEntry* Context::session() const noexcept {
    return impl_->session.has_value() ? &*impl_->session : nullptr;
}

OpenDocument* Context::document(std::string_view spec, Failure& failure) {
    const std::optional<Located> located =
        resolve_document(*this, spec, failure);
    if (!located.has_value()) {
        return nullptr;
    }
    for (const std::unique_ptr<OpenDocument>& open : impl_->documents) {
        if (open->located.path == located->path) {
            return open.get();
        }
    }
    std::unique_ptr<OpenDocument> open =
        impl_->session.has_value()
            ? fetch_document(*this, *located, failure)
            : load_document(*this, located->relative, failure);
    if (!open) {
        return nullptr;
    }
    impl_->documents.push_back(std::move(open));
    return impl_->documents.back().get();
}

void Context::set_deferred_saves(bool deferred) noexcept {
    impl_->deferred_saves = deferred;
}

bool Context::deferred_saves() const noexcept {
    return impl_->deferred_saves;
}

std::optional<Failure> Context::save_open_documents() {
    for (const std::unique_ptr<OpenDocument>& open : impl_->documents) {
        if (!open->dirty) {
            continue;
        }
        if (std::optional<Failure> problem = write_document(*this, *open);
            problem.has_value()) {
            return problem;
        }
    }
    return std::nullopt;
}

std::optional<Failure> Context::collapse_open_history(const std::string& name) {
    for (const std::unique_ptr<OpenDocument>& open : impl_->documents) {
        if (!open->dirty) {
            continue;
        }
        authoring::DocumentState after = open->document.state();
        Failure problem;
        std::unique_ptr<OpenDocument> fresh =
            load_document(*this, open->located.relative, problem);
        if (!fresh) {
            return problem;
        }
        fresh->document.apply(std::make_unique<authoring::ReplaceStateCommand>(
            std::move(after), name));
        open->document = std::move(fresh->document);
        open->opened_at = fresh->opened_at;
    }
    return std::nullopt;
}

std::vector<std::string> Context::dirty_documents() const {
    std::vector<std::string> names;
    for (const std::unique_ptr<OpenDocument>& open : impl_->documents) {
        if (open->dirty) {
            names.push_back(open->located.relative);
        }
    }
    return names;
}

std::string Context::relative_of(const std::filesystem::path& path) const {
    std::error_code failure;
    const std::filesystem::path relative =
        std::filesystem::relative(path, asset_root(), failure);
    if (failure || relative.empty()) {
        return path.generic_string();
    }
    return relative.generic_string();
}

} // namespace voxel::cli
