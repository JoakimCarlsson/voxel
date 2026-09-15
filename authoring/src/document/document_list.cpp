#include "document/document_list.hpp"

#include <algorithm>
#include <utility>

namespace voxel::authoring {

std::size_t DocumentList::add(Document document) {
    documents_.push_back(std::make_unique<Document>(std::move(document)));
    current_ = documents_.size() - 1;
    return current_;
}

std::size_t DocumentList::create(DocumentKind kind) {
    return add(kind == DocumentKind::Scene
                   ? Document::scene({}, SceneAsset{})
                   : Document::prefab({}, PrefabAsset{}));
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

} // namespace voxel::authoring
