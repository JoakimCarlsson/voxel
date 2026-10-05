#pragma once

#include "authoring/document.hpp"

#include <cstddef>
#include <cstdint>
#include <filesystem>
#include <memory>
#include <vector>

namespace voxel::authoring {

/** @brief The open documents of the editor and which of them is current. The
 * list lives in Rust, where the session server polls it; this class keeps a
 * facade for each document, in the same order. */
class DocumentList final {
  public:
    /** @brief Creates an empty list. */
    DocumentList();
    /** @brief Closes the list and every document in it. */
    ~DocumentList();

    /** @brief Takes over the list of another, which is left unusable. */
    DocumentList(DocumentList&& other) noexcept;
    /** @brief Closes this list and takes over that of another. */
    DocumentList& operator=(DocumentList&& other) noexcept;
    DocumentList(const DocumentList&) = delete;
    DocumentList& operator=(const DocumentList&) = delete;

    /**
     * @brief Appends a document and makes it current.
     * @param document Document to take ownership of.
     * @return Index of the new document.
     */
    std::size_t add(Document document);
    /**
     * @brief Adds a new empty document and makes it current; every kind but
     * Scene creates a prefab.
     * @param kind Kind of document to create.
     * @return Index of the new document.
     */
    std::size_t create(DocumentKind kind);
    /**
     * @brief Removes the document at the index and keeps the current index in
     * range; an out of range index is ignored.
     * @param index Index of the document to close.
     */
    void close(std::size_t index);
    /**
     * @brief Makes the document at the index current; an out of range index is
     * ignored.
     * @param index Index of the document.
     */
    void set_current(std::size_t index);

    /** @brief Tells whether no document is open. */
    [[nodiscard]] bool empty() const noexcept;
    /** @brief Returns the number of open documents. */
    [[nodiscard]] std::size_t size() const noexcept;
    /** @brief Returns the index of the current document. */
    [[nodiscard]] std::size_t current_index() const noexcept;
    /** @brief Returns the current document, or nullptr when none is open. */
    [[nodiscard]] Document* current() noexcept;
    /** @brief Returns the current document, or nullptr when none is open. */
    [[nodiscard]] const Document* current() const noexcept;
    /**
     * @brief Returns the document at the index, which must be in range.
     * @param index Index of the document.
     */
    [[nodiscard]] Document& at(std::size_t index) noexcept;
    /**
     * @brief Returns the document at the index, which must be in range.
     * @param index Index of the document.
     */
    [[nodiscard]] const Document& at(std::size_t index) const noexcept;
    /**
     * @brief Finds the document saved at a path.
     * @param path Document path to compare.
     * @return Its index, or not_found.
     */
    [[nodiscard]] std::size_t find(const std::filesystem::path& path) const;
    /** @brief Tells whether any open document has unsaved changes. */
    [[nodiscard]] bool any_modified() const noexcept;

    /** @brief Returns the token of the list in Rust. */
    [[nodiscard]] std::uint64_t token() const noexcept;
    /** @brief Matches the facades to the Rust list, which the session server
     * can add documents to, and refreshes each of them. */
    void sync();

    /** @brief Index returned by find when no document matches. */
    static constexpr std::size_t not_found = static_cast<std::size_t>(-1);

  private:
    std::uint64_t list_{};
    std::vector<std::unique_ptr<Document>> documents_;
    std::size_t current_{};
};

} // namespace voxel::authoring
