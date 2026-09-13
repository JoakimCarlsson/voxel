#include "document/document_list.hpp"

#include <algorithm>
#include <utility>

namespace voxel::editor {

std::size_t DocumentList::open(std::filesystem::path path, Prefab prefab) {
    const std::size_t existing = find(path);
    if (existing != not_found) {
        current_ = existing;
        return existing;
    }
    documents_.push_back(
        std::make_unique<Document>(std::move(path), std::move(prefab)));
    current_ = documents_.size() - 1;
    return current_;
}

std::size_t DocumentList::create() {
    documents_.push_back(std::make_unique<Document>());
    current_ = documents_.size() - 1;
    return current_;
}

void DocumentList::close(std::size_t index) {
    if (index >= documents_.size()) {
        return;
    }
    documents_.erase(documents_.begin() + static_cast<std::ptrdiff_t>(index));
    if (documents_.empty()) {
        current_ = 0;
        return;
    }
    current_ = std::min(current_, documents_.size() - 1);
}

void DocumentList::set_current(std::size_t index) noexcept {
    if (index < documents_.size()) {
        current_ = index;
    }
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
    if (documents_.empty()) {
        return nullptr;
    }
    return documents_[current_].get();
}

const Document* DocumentList::current() const noexcept {
    if (documents_.empty()) {
        return nullptr;
    }
    return documents_[current_].get();
}

Document& DocumentList::at(std::size_t index) noexcept {
    return *documents_[index];
}

const Document& DocumentList::at(std::size_t index) const noexcept {
    return *documents_[index];
}

std::size_t DocumentList::find(const std::filesystem::path& path) const {
    if (path.empty()) {
        return not_found;
    }
    for (std::size_t index = 0; index < documents_.size(); ++index) {
        if (documents_[index]->path() == path) {
            return index;
        }
    }
    return not_found;
}

bool DocumentList::any_modified() const noexcept {
    return std::ranges::any_of(documents_,
                               [](const std::unique_ptr<Document>& document) {
                                   return document->modified();
                               });
}

} // namespace voxel::editor
