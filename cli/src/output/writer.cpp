#include "output/writer.hpp"

#include <algorithm>
#include <vector>

namespace voxel::cli {
namespace {

/**
 * @brief Escapes tabs and newlines in a cell and drops carriage returns.
 * @param text The cell text.
 */
[[nodiscard]] std::string escaped_cell(std::string_view text) {
    std::string out;
    out.reserve(text.size());
    for (const char character : text) {
        if (character == '\t') {
            out += "\\t";
        } else if (character == '\n') {
            out += "\\n";
        } else if (character == '\r') {
            continue;
        } else {
            out.push_back(character);
        }
    }
    return out;
}

/**
 * @brief Collects the scalar column names of a table in first-seen order.
 * @param table An array of row objects.
 * @return The names, without columns that hold arrays or objects in any row.
 */
[[nodiscard]] std::vector<std::string> column_names(const Value& table) {
    std::vector<std::string> names;
    std::vector<std::string> nested;
    for (const Value& row : table.items()) {
        for (const auto& entry : row.fields()) {
            if (entry.second.kind() == ValueKind::Array ||
                entry.second.kind() == ValueKind::Object) {
                nested.push_back(entry.first);
                continue;
            }
            if (std::ranges::find(names, entry.first) == names.end()) {
                names.push_back(entry.first);
            }
        }
    }
    std::erase_if(names, [&](const std::string& name) {
        return std::ranges::find(nested, name) != nested.end();
    });
    return names;
}

/**
 * @brief Reads a row's field as text.
 * @param row The row object.
 * @param name The field name.
 * @return The scalar text, or an empty string when the field is missing.
 */
[[nodiscard]] std::string cell_of(const Value& row, const std::string& name) {
    const Value* found = row.find(name);
    return found == nullptr ? std::string{} : found->scalar_text();
}

/**
 * @brief Appends an object's fields as aligned name and value lines.
 * @param out The text to append to.
 * @param value The object.
 * @param indent The number of leading spaces.
 */
void human_fields(std::string& out, const Value& value, std::size_t indent);

/**
 * @brief Appends one field value, nesting objects and arrays below it.
 * @param out The text to append to.
 * @param value The value.
 * @param indent The indentation of the field.
 */
void human_value(std::string& out, const Value& value, std::size_t indent) {
    if (value.kind() == ValueKind::Object) {
        out.push_back('\n');
        human_fields(out, value, indent + 2);
        return;
    }
    if (value.kind() == ValueKind::Array) {
        if (value.items().empty()) {
            out += "\n";
            return;
        }
        out.push_back('\n');
        for (const Value& item : value.items()) {
            if (item.kind() == ValueKind::Object) {
                human_fields(out, item, indent + 2);
                out.push_back('\n');
            } else {
                out += std::string(indent + 2, ' ');
                out += item.scalar_text();
                out.push_back('\n');
            }
        }
        return;
    }
    out += value.scalar_text();
    out.push_back('\n');
}

void human_fields(std::string& out, const Value& value, std::size_t indent) {
    std::size_t width = 0;
    for (const auto& entry : value.fields()) {
        if (entry.second.kind() != ValueKind::Object &&
            entry.second.kind() != ValueKind::Array) {
            width = std::max(width, entry.first.size());
        }
    }
    for (const auto& entry : value.fields()) {
        out += std::string(indent, ' ');
        out += entry.first;
        out.push_back(':');
        const bool nested = entry.second.kind() == ValueKind::Object ||
                            entry.second.kind() == ValueKind::Array;
        if (!nested) {
            out += std::string(width - entry.first.size() + 1, ' ');
        }
        human_value(out, entry.second, indent);
    }
}

constexpr std::string_view dim = "\x1b[2m";
constexpr std::string_view red = "\x1b[31m";
constexpr std::string_view plain = "\x1b[0m";

/**
 * @brief Appends a table with padded columns and a header, dimmed when colored.
 * @param out The text to append to.
 * @param table An array of row objects.
 * @param color Whether to color the header.
 */
void human_table(std::string& out, const Value& table, bool color) {
    const std::vector<std::string> names = column_names(table);
    if (names.empty()) {
        return;
    }
    std::vector<std::size_t> widths;
    widths.reserve(names.size());
    for (const std::string& name : names) {
        widths.push_back(name.size());
    }
    for (const Value& row : table.items()) {
        for (std::size_t index = 0; index < names.size(); ++index) {
            widths[index] =
                std::max(widths[index], cell_of(row, names[index]).size());
        }
    }
    if (color) {
        out += dim;
    }
    for (std::size_t index = 0; index < names.size(); ++index) {
        out += names[index];
        if (index + 1 < names.size()) {
            out += std::string(widths[index] - names[index].size() + 2, ' ');
        }
    }
    if (color) {
        out += plain;
    }
    out.push_back('\n');
    for (const Value& row : table.items()) {
        for (std::size_t index = 0; index < names.size(); ++index) {
            const std::string cell = cell_of(row, names[index]);
            out += cell;
            if (index + 1 < names.size()) {
                out += std::string(widths[index] - cell.size() + 2, ' ');
            }
        }
        out.push_back('\n');
    }
}

/**
 * @brief Appends tree nodes with two spaces of indentation per depth.
 * @param out The text to append to.
 * @param nodes An array of nodes with label, detail and children.
 * @param depth The depth of the nodes.
 */
void human_tree(std::string& out, const Value& nodes, std::size_t depth) {
    for (const Value& node : nodes.items()) {
        out += std::string(depth * 2, ' ');
        const Value* label = node.find("label");
        out += label == nullptr ? std::string{} : label->scalar_text();
        const Value* detail = node.find("detail");
        if (detail != nullptr && !detail->scalar_text().empty()) {
            out += "  ";
            out += detail->scalar_text();
        }
        out.push_back('\n');
        const Value* children = node.find("children");
        if (children != nullptr) {
            human_tree(out, *children, depth + 1);
        }
    }
}

/**
 * @brief Flattens tree nodes into rows with a depth column.
 * @param nodes An array of nodes.
 * @param depth The depth of the nodes.
 * @param table Receives one row per node, parents before children.
 */
void flatten_tree(const Value& nodes, std::size_t depth, Value& table) {
    for (const Value& node : nodes.items()) {
        Value row = Value::object();
        row.set("depth", static_cast<std::int64_t>(depth));
        for (const auto& entry : node.fields()) {
            if (entry.first != "children") {
                row.set(entry.first, entry.second);
            }
        }
        table.push(std::move(row));
        const Value* children = node.find("children");
        if (children != nullptr) {
            flatten_tree(*children, depth + 1, table);
        }
    }
}

/**
 * @brief Appends a table as tab-separated values with a header row.
 * @param out The text to append to.
 * @param table An array of row objects.
 */
void tsv_table(std::string& out, const Value& table) {
    const std::vector<std::string> names = column_names(table);
    for (std::size_t index = 0; index < names.size(); ++index) {
        out += names[index];
        out.push_back(index + 1 < names.size() ? '\t' : '\n');
    }
    for (const Value& row : table.items()) {
        for (std::size_t index = 0; index < names.size(); ++index) {
            out += escaped_cell(cell_of(row, names[index]));
            out.push_back(index + 1 < names.size() ? '\t' : '\n');
        }
    }
}

} // namespace

std::string_view format_key(Format format) noexcept {
    switch (format) {
    case Format::Human:
        return "human";
    case Format::Json:
        return "json";
    case Format::Ndjson:
        return "ndjson";
    case Format::Tsv:
        return "tsv";
    }
    return "human";
}

bool format_from_key(std::string_view key, Format& format) noexcept {
    if (key == "human") {
        format = Format::Human;
    } else if (key == "json") {
        format = Format::Json;
    } else if (key == "ndjson") {
        format = Format::Ndjson;
    } else if (key == "tsv") {
        format = Format::Tsv;
    } else {
        return false;
    }
    return true;
}

std::string render(const OpResult& result, Format format, bool color) {
    if (result.shape == Shape::None && result.value.is_null()) {
        return {};
    }
    if (format == Format::Json || format == Format::Ndjson) {
        return write_json(result.value, format == Format::Json) + "\n";
    }
    std::string out;
    if (format == Format::Human) {
        switch (result.shape) {
        case Shape::Fields:
            human_fields(out, result.value, 0);
            break;
        case Shape::Rows:
            human_table(out, result.value, color);
            break;
        case Shape::Tree:
            human_tree(out, result.value, 0);
            break;
        case Shape::Lines:
            for (const Value& item : result.value.items()) {
                out += item.scalar_text();
                out.push_back('\n');
            }
            break;
        case Shape::None:
            break;
        }
        return out;
    }
    switch (result.shape) {
    case Shape::Fields: {
        for (const auto& entry : result.value.fields()) {
            out += entry.first;
            out.push_back('\t');
            out += escaped_cell(entry.second.scalar_text());
            out.push_back('\n');
        }
        break;
    }
    case Shape::Rows:
        tsv_table(out, result.value);
        break;
    case Shape::Tree: {
        Value table = Value::array();
        flatten_tree(result.value, 0, table);
        tsv_table(out, table);
        break;
    }
    case Shape::Lines:
        for (const Value& item : result.value.items()) {
            out += escaped_cell(item.scalar_text());
            out.push_back('\n');
        }
        break;
    case Shape::None:
        break;
    }
    return out;
}

std::string render_failure(const Failure& failure, Format format, bool color) {
    if (format == Format::Json || format == Format::Ndjson) {
        Value object = Value::object();
        object.set("code", static_cast<std::int64_t>(failure.code));
        object.set("error", failure.error);
        object.set("message", failure.message);
        if (!failure.address.empty()) {
            object.set("address", failure.address);
        }
        if (!failure.property.empty()) {
            object.set("property", failure.property);
        }
        return write_json(object) + "\n";
    }
    std::string out;
    if (color) {
        out += red;
    }
    out += failure.message;
    if (!failure.address.empty()) {
        out += " (" + failure.address;
        if (!failure.property.empty()) {
            out += " " + failure.property;
        }
        out += ")";
    }
    if (color) {
        out += plain;
    }
    out.push_back('\n');
    return out;
}

std::string render_event(const Value& event, Format format) {
    if (format == Format::Json || format == Format::Ndjson) {
        return write_json(event) + "\n";
    }
    const Value* message = event.find("message");
    if (message == nullptr) {
        return {};
    }
    return message->scalar_text() + "\n";
}

} // namespace voxel::cli
