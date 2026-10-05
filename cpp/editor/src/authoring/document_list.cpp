#include "authoring/document_list.hpp"

#include "authoring/bridge.hpp"

#include <algorithm>
#include <utility>

namespace voxel::authoring {

DocumentList::DocumentList() : list_{voxel_authoring_list_create()} {}

DocumentList::~DocumentList() {
    if (list_ != 0) {
        voxel_authoring_list_close(list_);
    }
}

DocumentList::DocumentList(DocumentList&& other) noexcept
    : list_{std::exchange(other.list_, 0)},
      documents_{std::move(other.documents_)}, current_{other.current_} {}

DocumentList& DocumentList::operator=(DocumentList&& other) noexcept {
    if (this == &other) {
        return *this;
    }
    if (list_ != 0) {
        voxel_authoring_list_close(list_);
    }
    list_ = std::exchange(other.list_, 0);
    documents_ = std::move(other.documents_);
    current_ = other.current_;
    return *this;
}

std::size_t DocumentList::add(Document document) {
    ByteWriter request;
    request.u64(document.id());
    static_cast<void>(authoring_call(AuthoringOp::ListAdopt, list_,
                                     document.list_token(), request));
    sync();
    return documents_.size() - 1;
}

std::size_t DocumentList::create(DocumentKind kind) {
    ByteWriter request;
    request.u8(static_cast<std::uint8_t>(kind));
    static_cast<void>(
        authoring_call(AuthoringOp::ListCreateDocument, list_, 0, request));
    sync();
    return documents_.size() - 1;
}

void DocumentList::close(std::size_t index) {
    if (index >= documents_.size()) {
        return;
    }
    static_cast<void>(authoring_call(AuthoringOp::ListCloseDocument, list_,
                                     documents_[index]->id(), ByteWriter{}));
    sync();
}

void DocumentList::set_current(std::size_t index) {
    if (index >= documents_.size()) {
        return;
    }
    static_cast<void>(authoring_call(AuthoringOp::ListSetCurrent, list_,
                                     documents_[index]->id(), ByteWriter{}));
    current_ = index;
}

bool DocumentList::empty() const noexcept {
    return documents_.empty();
}

std::size_t DocumentList::size() const noexcept {
    return documents_.size();
}

std::size_t DocumentList::current_index() const noexcept {
    return current_;
}

Document* DocumentList::current() noexcept {
    return current_ < documents_.size() ? documents_[current_].get() : nullptr;
}

const Document* DocumentList::current() const noexcept {
    return current_ < documents_.size() ? documents_[current_].get() : nullptr;
}

Document& DocumentList::at(std::size_t index) noexcept {
    return *documents_[index];
}

const Document& DocumentList::at(std::size_t index) const noexcept {
    return *documents_[index];
}

std::size_t DocumentList::find(const std::filesystem::path& path) const {
    ByteWriter request;
    request.string(path_text(path));
    const std::vector<std::uint8_t> answer =
        authoring_call(AuthoringOp::ListFind, list_, 0, request);
    ByteReader reader{answer};
    const std::uint64_t id = reader.u64();
    const auto found = std::ranges::find_if(
        documents_, [id](const std::unique_ptr<Document>& document) {
            return document->id() == id;
        });
    return found == documents_.end()
               ? not_found
               : static_cast<std::size_t>(found - documents_.begin());
}

bool DocumentList::any_modified() const noexcept {
    return std::ranges::any_of(documents_,
                               [](const std::unique_ptr<Document>& document) {
                                   return document->modified();
                               });
}

std::uint64_t DocumentList::token() const noexcept {
    return list_;
}

void DocumentList::sync() {
    const std::vector<std::uint8_t> answer =
        authoring_call(AuthoringOp::ListLayout, list_, 0, ByteWriter{});
    ByteReader reader{answer};
    const std::size_t current = reader.u32();
    const std::size_t count = reader.count();
    std::vector<std::unique_ptr<Document>> next;
    next.reserve(count);
    for (std::size_t position = 0; position < count; ++position) {
        const std::uint64_t id = reader.u64();
        const auto known = std::ranges::find_if(
            documents_, [id](const std::unique_ptr<Document>& document) {
                return document && document->id() == id;
            });
        if (known != documents_.end()) {
            (*known)->refresh();
            next.push_back(std::move(*known));
        } else {
            next.push_back(
                std::make_unique<Document>(Document::attach({list_, id})));
        }
    }
    documents_ = std::move(next);
    current_ = current;
}

} // namespace voxel::authoring
