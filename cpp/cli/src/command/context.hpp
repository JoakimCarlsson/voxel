#pragma once

#include "output/result.hpp"
#include "output/value.hpp"
#include "output/writer.hpp"
#include "session/attach.hpp"

#include <filesystem>
#include <functional>
#include <memory>
#include <optional>
#include <string>
#include <string_view>
#include <vector>
#include <voxel/asset_library.hpp>
#include <voxel/component_type.hpp>
#include <voxel/game_schema.hpp>
#include <voxel/project.hpp>

namespace voxel::cli {

/** @brief The global options shared by every command. */
struct Options {
    Format format{Format::Human};
    bool format_chosen{false};
    bool dry_run{false};
    bool attach{false};
    bool color{true};
    std::string session;
};

/**
 * @brief The VOXEL_* environment variables read at startup, empty when unset.
 */
struct Environment {
    std::string project;
    std::string format;
    std::string session;
    std::string no_color;
};

/**
 * @brief Reads the VOXEL_PROJECT, VOXEL_FORMAT, VOXEL_SESSION and
 * VOXEL_NO_COLOR environment variables.
 * @return The variables' values, empty where unset.
 */
[[nodiscard]] Environment read_environment();

/**
 * @brief Finds the project directory that contains or is an ancestor of a
 * directory.
 * @param from The directory to start from.
 * @return The project root, or an empty path when none is found; VOXEL_PROJECT
 * overrides the search.
 */
[[nodiscard]] std::filesystem::path
find_project_root(const std::filesystem::path& from);

/**
 * @brief Whether a stale or unreadable game schema fails opening a project or
 * is only reported.
 */
enum class SchemaPolicy : std::uint8_t { Require, Report };

struct OpenDocument;

/**
 * @brief The state of one command run: options, the opened project, its
 * documents and the editor session.
 */
class Context final {
  public:
    /**
     * @brief Creates a context with the built-in component types registered.
     * @param working_directory The directory the project is searched from.
     * @param options The global options for the run.
     */
    Context(std::filesystem::path working_directory, Options options);
    /** @brief Destroys the context and the documents it holds. */
    ~Context();

    /** @brief Contexts are not movable. */
    Context(Context&&) = delete;
    /** @brief Contexts are not move assignable. */
    Context& operator=(Context&&) = delete;
    /** @brief Contexts are not copyable. */
    Context(const Context&) = delete;
    /** @brief Contexts are not copy assignable. */
    Context& operator=(const Context&) = delete;

    /** @brief Returns the global options. */
    [[nodiscard]] const Options& options() const noexcept;
    /** @brief Returns the global options for modification. */
    [[nodiscard]] Options& options() noexcept;
    /** @brief Returns the directory the project is searched from. */
    [[nodiscard]] const std::filesystem::path&
    working_directory() const noexcept;

    /**
     * @brief Finds and loads the project and its exported game schema; does
     * nothing when already open.
     * @param policy Whether a stale or unreadable schema is a failure or only
     * reported.
     * @return The failure, or an empty optional on success.
     */
    [[nodiscard]] std::optional<Failure> open(SchemaPolicy policy);
    /** @brief Reports whether a project has been opened. */
    [[nodiscard]] bool opened() const noexcept;

    /** @brief Returns the project root directory. */
    [[nodiscard]] const std::filesystem::path& root() const noexcept;
    /** @brief Returns the opened project's settings. */
    [[nodiscard]] const ProjectSettings& settings() const noexcept;
    /** @brief Returns the project's asset directory. */
    [[nodiscard]] std::filesystem::path asset_root() const;
    /** @brief Returns the project's per-project editor state directory. */
    [[nodiscard]] std::filesystem::path state_directory() const;
    /** @brief Returns the component type registry. */
    [[nodiscard]] ComponentRegistry& registry() noexcept;
    /**
     * @brief Returns the asset library, scanning the asset root on first use.
     */
    [[nodiscard]] AssetLibrary& assets();
    /** @brief Returns the loaded game schema, if any. */
    [[nodiscard]] const std::optional<GameSchema>& schema() const noexcept;
    /**
     * @brief Reports whether the game schema is older than the executable or
     * unreadable.
     */
    [[nodiscard]] bool schema_stale() const noexcept;
    /** @brief Returns the human-readable state of the game schema. */
    [[nodiscard]] const std::string& schema_message() const noexcept;

    /**
     * @brief Resolves a path against the asset root.
     * @param relative A project-relative or absolute path.
     * @return The normalized absolute path.
     */
    [[nodiscard]] std::filesystem::path
    absolute(const std::filesystem::path& relative) const;
    /**
     * @brief Expresses a path relative to the asset root.
     * @param path The path to convert.
     * @return The generic relative path, or the path itself when no relative
     * form exists.
     */
    [[nodiscard]] std::string
    relative_of(const std::filesystem::path& path) const;

    /** @brief Receives events emitted while a command runs. */
    using Listener = std::function<void(const Value&)>;
    /**
     * @brief Sets the receiver of emitted events.
     * @param listener The new receiver; may be empty.
     */
    void set_listener(Listener listener);
    /**
     * @brief Sends an event to the listener, if one is set.
     * @param event The event to send.
     */
    void emit(const Value& event) const;

    /**
     * @brief Returns the open copy of a document, loading it or fetching it
     * from the attached editor first.
     * @param spec A document path or asset identity.
     * @param failure Receives the reason when the document cannot be opened.
     * @return The open document, or null on failure; owned by the context.
     */
    [[nodiscard]] OpenDocument* document(std::string_view spec,
                                         Failure& failure);
    /**
     * @brief Chooses whether edits wait for save_open_documents instead of
     * saving at once.
     * @param deferred True to defer saves.
     */
    void set_deferred_saves(bool deferred) noexcept;
    /** @brief Reports whether saves are deferred. */
    [[nodiscard]] bool deferred_saves() const noexcept;
    /**
     * @brief Writes every dirty open document.
     * @return The first failure, or an empty optional on success.
     */
    [[nodiscard]] std::optional<Failure> save_open_documents();
    /**
     * @brief Lists the open documents with unsaved edits.
     * @return Their project-relative paths.
     */
    [[nodiscard]] std::vector<std::string> dirty_documents() const;
    /**
     * @brief Replaces the edit history of each dirty document with one undo
     * entry.
     * @param name The label of the single entry.
     * @return The failure from reloading a document, or an empty optional on
     * success.
     */
    [[nodiscard]] std::optional<Failure>
    collapse_open_history(const std::string& name);

    /**
     * @brief Attaches to a running editor session for this project.
     * @return The failure when no matching session is found, or an empty
     * optional on success.
     */
    [[nodiscard]] std::optional<Failure> attach();
    /**
     * @brief Returns the attached editor session.
     * @return The session, or null when not attached.
     */
    [[nodiscard]] const SessionEntry* session() const noexcept;

  private:
    /** @brief The private state of a Context. */
    struct Impl;
    std::unique_ptr<Impl> impl_;
};

} // namespace voxel::cli
