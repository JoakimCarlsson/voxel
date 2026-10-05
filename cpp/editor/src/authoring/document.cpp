#include "authoring/document.hpp"

#include "authoring/bridge.hpp"

#include <algorithm>
#include <utility>
#include <voxel/entity_document.hpp>

namespace voxel::authoring {
namespace {

/**
 * @brief Appends a path in the text the Rust crate takes.
 * @param out Request being built.
 * @param path Path to append.
 */
void put_path(ByteWriter& out, const std::filesystem::path& path) {
    out.string(path_text(path));
}

} // namespace

std::string_view document_extension(DocumentKind kind) noexcept {
    switch (kind) {
    case DocumentKind::Scene:
        return ".scene";
    case DocumentKind::Prefab:
        return ".prefab";
    case DocumentKind::Ui:
        return ".ui";
    }
    return ".scene";
}

std::string_view document_label(DocumentKind kind) noexcept {
    switch (kind) {
    case DocumentKind::Scene:
        return "Scene";
    case DocumentKind::Prefab:
        return "Prefab";
    case DocumentKind::Ui:
        return "Interface";
    }
    return "Scene";
}

DocumentKind document_kind_of(const std::filesystem::path& path) noexcept {
    const std::filesystem::path extension = path.extension();
    if (extension == ".prefab") {
        return DocumentKind::Prefab;
    }
    if (extension == ".ui") {
        return DocumentKind::Ui;
    }
    return DocumentKind::Scene;
}

bool History::can_undo() const noexcept {
    return can_undo_;
}

bool History::can_redo() const noexcept {
    return can_redo_;
}

std::string_view History::undo_name() const noexcept {
    return undo_name_;
}

std::string_view History::redo_name() const noexcept {
    return redo_name_;
}

bool History::saved() const noexcept {
    return saved_;
}

std::size_t History::depth() const noexcept {
    return depth_;
}

Selection::Selection(Document& owner) noexcept : owner_{&owner} {}

void Selection::run(AuthoringOp op, Guid node) {
    ByteWriter request;
    if (op != AuthoringOp::SelectionClear) {
        request.guid(node);
    }
    const std::vector<std::uint8_t> answer = owner_->call(op, request);
    ByteReader reader{answer};
    nodes_ = get_guids(reader);
    primary_ = reader.guid();
}

void Selection::clear() {
    run(AuthoringOp::SelectionClear, Guid{});
}

void Selection::set(Guid node) {
    run(AuthoringOp::SelectionSet, node);
}

void Selection::add(Guid node) {
    run(AuthoringOp::SelectionAdd, node);
}

void Selection::remove(Guid node) {
    run(AuthoringOp::SelectionRemove, node);
}

void Selection::toggle(Guid node) {
    run(AuthoringOp::SelectionToggle, node);
}

bool Selection::contains(Guid node) const noexcept {
    return std::ranges::find(nodes_, node) != nodes_.end();
}

bool Selection::empty() const noexcept {
    return nodes_.empty();
}

Guid Selection::primary() const noexcept {
    return primary_;
}

std::span<const Guid> Selection::nodes() const noexcept {
    return nodes_;
}

struct Document::Link {
    std::uint64_t list{};
    std::uint64_t id{};
    bool owns_list{false};

    Link() = default;
    Link(const Link&) = delete;
    Link& operator=(const Link&) = delete;
    Link(Link&&) = delete;
    Link& operator=(Link&&) = delete;

    ~Link() {
        if (owns_list) {
            voxel_authoring_list_close(list);
        }
    }
};

Document::Document(std::unique_ptr<Link> link)
    : link_{std::move(link)}, selection_{*this} {
    refresh();
}

Document::Document()
    : Document{DocumentKind::Scene, {}, DocumentState{}, Guid{}} {}

Document::Document(DocumentKind kind, const std::filesystem::path& path,
                   const DocumentState& state, Guid asset)
    : link_{std::make_unique<Link>()}, selection_{*this} {
    link_->list = voxel_authoring_list_create();
    link_->owns_list = true;
    ByteWriter request;
    request.u8(static_cast<std::uint8_t>(kind));
    put_path(request, path);
    put_state(request, asset, state.content, state.settings);
    const std::vector<std::uint8_t> answer =
        authoring_call(AuthoringOp::ListAdd, link_->list, 0, request);
    ByteReader reader{answer};
    link_->id = reader.u64();
    refresh();
}

Document::~Document() = default;

Document::Document(Document&& other) noexcept
    : link_{std::move(other.link_)}, kind_{other.kind_},
      state_{std::move(other.state_)}, asset_{other.asset_},
      path_{std::move(other.path_)}, title_{std::move(other.title_)},
      tab_label_{std::move(other.tab_label_)}, modified_{other.modified_},
      saved_at_{other.saved_at_}, revision_{other.revision_},
      history_{std::move(other.history_)},
      selection_{std::move(other.selection_)} {
    selection_.owner_ = this;
}

Document& Document::operator=(Document&& other) noexcept {
    if (this == &other) {
        return *this;
    }
    link_ = std::move(other.link_);
    kind_ = other.kind_;
    state_ = std::move(other.state_);
    asset_ = other.asset_;
    path_ = std::move(other.path_);
    title_ = std::move(other.title_);
    tab_label_ = std::move(other.tab_label_);
    modified_ = other.modified_;
    saved_at_ = other.saved_at_;
    revision_ = other.revision_;
    history_ = std::move(other.history_);
    selection_ = std::move(other.selection_);
    selection_.owner_ = this;
    return *this;
}

Document Document::scene(const std::filesystem::path& path, SceneAsset asset) {
    return Document{DocumentKind::Scene, path,
                    DocumentState{std::move(asset.content), asset.settings},
                    asset.id};
}

Document Document::prefab(const std::filesystem::path& path,
                          PrefabAsset asset) {
    return Document{DocumentKind::Prefab, path,
                    DocumentState{std::move(asset.content), SceneSettings{}},
                    asset.id};
}

Document Document::ui(const std::filesystem::path& path, UiAsset asset) {
    return Document{DocumentKind::Ui, path,
                    DocumentState{std::move(asset.content), SceneSettings{}},
                    asset.id};
}

Document Document::load(const std::filesystem::path& path) {
    auto link = std::make_unique<Link>();
    link->list = voxel_authoring_list_create();
    link->owns_list = true;
    ByteWriter request;
    put_path(request, path);
    const std::vector<std::uint8_t> answer =
        authoring_call(AuthoringOp::ListLoad, link->list, 0, request);
    ByteReader reader{answer};
    link->id = reader.u64();
    return Document{std::move(link)};
}

Document Document::attach(const DocumentLocation& location) {
    auto link = std::make_unique<Link>();
    link->list = location.list;
    link->id = location.id;
    return Document{std::move(link)};
}

DocumentKind Document::kind() const noexcept {
    return kind_;
}

const EntityDocument& Document::content() const noexcept {
    return state_.content;
}

const SceneSettings& Document::settings() const noexcept {
    return state_.settings;
}

const DocumentState& Document::state() const noexcept {
    return state_;
}

Guid Document::asset() const noexcept {
    return asset_;
}

void Document::set_asset(Guid asset) {
    ByteWriter request;
    request.guid(asset);
    edit(AuthoringOp::DocumentSetAsset, request);
}

SceneAsset Document::as_scene() const {
    return SceneAsset{asset_, state_.content, state_.settings};
}

PrefabAsset Document::as_prefab() const {
    return PrefabAsset{asset_, state_.content};
}

UiAsset Document::as_ui() const {
    return UiAsset{asset_, state_.content};
}

const std::filesystem::path& Document::path() const noexcept {
    return path_;
}

void Document::set_path(const std::filesystem::path& path) {
    ByteWriter request;
    put_path(request, path);
    edit(AuthoringOp::DocumentSetPath, request);
}

std::string Document::title() const {
    return title_;
}

std::string Document::tab_label() const {
    return tab_label_;
}

bool Document::modified() const noexcept {
    return modified_;
}

const History& Document::history() const noexcept {
    return history_;
}

Selection& Document::selection() noexcept {
    return selection_;
}

const Selection& Document::selection() const noexcept {
    return selection_;
}

void Document::apply(std::unique_ptr<Command> command) {
    if (!command) {
        return;
    }
    ByteWriter request;
    command->encode(request);
    edit(AuthoringOp::DocumentApply, request);
}

void Document::undo() {
    edit(AuthoringOp::DocumentUndo, ByteWriter{});
}

void Document::redo() {
    edit(AuthoringOp::DocumentRedo, ByteWriter{});
}

void Document::preview_entity(Guid id, const EntityRecord& value) {
    ByteWriter request;
    request.guid(id);
    put_entity_record(request, value);
    const std::vector<std::uint8_t> answer =
        call(AuthoringOp::DocumentPreviewEntity, request);
    ByteReader reader{answer};
    revision_ = reader.u64();
    if (EntityRecord* record = find_entity(state_.content, id)) {
        *record = value;
    }
}

void Document::preview_instance(Guid id, const PrefabInstanceRecord& value) {
    ByteWriter request;
    request.guid(id);
    put_instance_record(request, value);
    const std::vector<std::uint8_t> answer =
        call(AuthoringOp::DocumentPreviewInstance, request);
    ByteReader reader{answer};
    revision_ = reader.u64();
    if (PrefabInstanceRecord* record = find_instance(state_.content, id)) {
        *record = value;
    }
}

void Document::preview_transform(Guid node, const Transform& transform) {
    ByteWriter request;
    request.guid(node);
    request.transform(transform);
    const std::vector<std::uint8_t> answer =
        call(AuthoringOp::PreviewNodeTransform, request);
    ByteReader reader{answer};
    revision_ = reader.u64();
    if (EntityRecord* record = find_entity(state_.content, node)) {
        record->transform = transform;
    } else if (PrefabInstanceRecord* instance =
                   find_instance(state_.content, node)) {
        instance->transform = transform;
    }
}

DocumentChange Document::take_change() const {
    const std::vector<std::uint8_t> answer =
        call(AuthoringOp::DocumentTakeChange, ByteWriter{});
    ByteReader reader{answer};
    return static_cast<DocumentChange>(reader.u8());
}

Guid Document::take_focus() const {
    const std::vector<std::uint8_t> answer =
        call(AuthoringOp::DocumentTakeFocus, ByteWriter{});
    ByteReader reader{answer};
    return reader.guid();
}

void Document::note_change(DocumentChange change) const {
    ByteWriter request;
    request.u8(static_cast<std::uint8_t>(change));
    static_cast<void>(call(AuthoringOp::DocumentNoteChange, request));
}

std::string Document::text() const {
    return answer_text(call(AuthoringOp::DocumentText, ByteWriter{}));
}

void Document::mark_saved() {
    edit(AuthoringOp::DocumentMarkSaved, ByteWriter{});
}

std::filesystem::file_time_type Document::saved_at() const noexcept {
    return saved_at_;
}

void Document::set_saved_at(std::filesystem::file_time_type stamp) {
    ByteWriter request;
    request.i64(wire_time(stamp));
    edit(AuthoringOp::DocumentSetSavedAt, request);
}

std::uint64_t Document::id() const noexcept {
    return link_->id;
}

std::uint64_t Document::list_token() const noexcept {
    return link_->list;
}

std::vector<std::uint8_t> Document::call(AuthoringOp op,
                                         const ByteWriter& request) const {
    return authoring_call(op, link_->list, link_->id, request);
}

std::vector<std::uint8_t> Document::edit(AuthoringOp op,
                                         const ByteWriter& request) {
    std::vector<std::uint8_t> answer = call(op, request);
    refresh();
    return answer;
}

void Document::refresh() {
    ByteWriter request;
    request.u64(revision_);
    const std::vector<std::uint8_t> answer =
        call(AuthoringOp::DocumentSnapshot, request);
    ByteReader reader{answer};
    revision_ = reader.u64();
    kind_ = static_cast<DocumentKind>(reader.u8());
    path_ = path_from_text(reader.string());
    asset_ = reader.guid();
    title_ = reader.string();
    tab_label_ = reader.string();
    modified_ = reader.boolean();
    saved_at_ = time_from_wire(reader.i64());
    history_.can_undo_ = reader.boolean();
    history_.can_redo_ = reader.boolean();
    history_.undo_name_ = reader.string();
    history_.redo_name_ = reader.string();
    history_.saved_ = !modified_;
    history_.depth_ = static_cast<std::size_t>(reader.u64());
    selection_.nodes_ = get_guids(reader);
    selection_.primary_ = reader.guid();
    if (reader.boolean()) {
        SceneAsset scene = get_scene(reader);
        state_.content = std::move(scene.content);
        state_.settings = scene.settings;
    }
}

Document load_document(const std::filesystem::path& path) {
    return Document::load(path);
}

Guid save_document_file(const Document& document,
                        const std::filesystem::path& path,
                        const std::filesystem::path& backup_directory) {
    ByteWriter request;
    put_path(request, path);
    put_path(request, backup_directory);
    const std::vector<std::uint8_t> answer =
        document.call(AuthoringOp::DocumentSaveFile, request);
    ByteReader reader{answer};
    return reader.guid();
}

} // namespace voxel::authoring
