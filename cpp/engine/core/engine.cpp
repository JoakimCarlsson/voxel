#include "core/allocation_counter.hpp"
#include "core/byte_stream.hpp"
#include "core/engine_loop_bridge.hpp"
#include "core/profiler.hpp"
#include "core/profiling.hpp"
#include "platform/process_memory.hpp"
#include "platform/window/desktop_window.hpp"
#include "platform/window/input_window.hpp"
#include "platform/window/ui_events_window.hpp"
#include "platform/window/window.hpp"
#include "renderer/renderer.hpp"
#include "scene/render_frame.hpp"
#include "ui/imgui/ui_imgui.hpp"

#include <algorithm>
#include <array>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <exception>
#include <filesystem>
#include <optional>
#include <stdexcept>
#include <string>
#include <string_view>
#include <voxel/asset_library.hpp>
#include <voxel/component_type.hpp>
#include <voxel/document_file.hpp>
#include <voxel/engine.hpp>
#include <voxel/image.hpp>
#include <voxel/scene_audio.hpp>
#include <voxel/scene_runtime.hpp>

namespace voxel {
namespace {

constexpr double bytes_per_megabyte = 1024.0 * 1024.0;

/** Per-frame values the counters need that the scene does not hold. */
struct FrameCounts {
    std::size_t queued_entities{};
    std::size_t recent_changes{};
    std::uint32_t physics_steps{};
    std::optional<ui::DrawStats> ui_draw;
};

/**
 * @brief Counts a control and all its descendants.
 * @param control Subtree root.
 * @return Number of controls in the subtree.
 */
[[nodiscard]] std::size_t count_controls(ui::Node control) {
    std::size_t count = 1;
    for (const ui::Node child : control.children()) {
        count += count_controls(child);
    }
    return count;
}

/**
 * @brief Records audio statistics as profile counters.
 * @param scene Scene whose audio world is read.
 */
void record_audio_counters(Scene& scene) {
    const AudioStats& audio = scene.audio().stats();
    profile_counter("audio/sources", static_cast<double>(audio.sources));
    profile_counter("audio/voices", static_cast<double>(audio.voices));
    profile_counter("audio/audible voices",
                    static_cast<double>(audio.audible_voices));
    profile_counter("audio/virtual voices",
                    static_cast<double>(audio.virtual_voices));
    profile_counter("audio/stolen voices",
                    static_cast<double>(audio.stolen_voices));
    profile_counter("audio/obstruction queries",
                    static_cast<double>(audio.obstruction_queries));
}

/**
 * @brief Records animation player counts as profile counters.
 * @param scene Scene whose animation world is read.
 */
void record_animation_counters(Scene& scene) {
    AnimationWorld& animations = scene.animations();
    const std::span<const AnimationPlayerHandle> players = animations.players();
    const auto playing = std::ranges::count_if(
        players, [&animations](AnimationPlayerHandle handle) {
            return animations.player(handle).playing();
        });
    profile_counter("animation/players", static_cast<double>(players.size()));
    profile_counter("animation/playing", static_cast<double>(playing));
}

/**
 * @brief Records particle statistics as profile counters.
 * @param scene Scene whose particle world is read.
 */
void record_particle_counters(Scene& scene) {
    const ParticleStats& particles = scene.particles().stats();
    profile_counter("particles/emitters",
                    static_cast<double>(particles.emitters));
    profile_counter("particles/alive", static_cast<double>(particles.alive));
    profile_counter("particles/collisions",
                    static_cast<double>(particles.collisions));
}

/**
 * @brief Records control and draw statistics as profile counters.
 * @param scene Scene whose control tree is counted.
 * @param draw Draw statistics of the frame, or empty to skip draw counters.
 */
void record_ui_counters(Scene& scene,
                        const std::optional<ui::DrawStats>& draw) {
    profile_counter("ui/controls",
                    static_cast<double>(count_controls(scene.ui().root())));
    if (draw.has_value()) {
        profile_counter("ui/draw commands",
                        static_cast<double>(draw->commands));
        profile_counter("ui/vertices", static_cast<double>(draw->vertices));
    }
}

/**
 * @brief Records resident memory and allocation deltas as profile counters.
 * @param previous Allocation totals at the last call; updated to the current
 * totals.
 */
void record_memory_counters(AllocationTotals& previous) {
    const std::uint64_t resident = resident_memory_bytes();
    if (resident != 0) {
        profile_counter("memory/resident MB",
                        static_cast<double>(resident) / bytes_per_megabyte);
    }
    if (!counting_allocations()) {
        return;
    }
    const AllocationTotals totals = allocation_totals();
    profile_counter(
        "memory/allocations",
        static_cast<double>(totals.allocations - previous.allocations));
    profile_counter("memory/allocated MB",
                    static_cast<double>(totals.bytes - previous.bytes) /
                        bytes_per_megabyte);
    previous = totals;
}

/**
 * @brief Records every per-frame profile counter when a profile is recording.
 * @param scene Scene the counters describe.
 * @param frame Render frame built for this frame.
 * @param counts Queued destroys, recent changes, physics steps and UI draw
 * data.
 * @param allocations Allocation totals at the last call; updated even when not
 * recording.
 */
void record_frame_counters(Scene& scene, const RenderFrame& frame,
                           const FrameCounts& counts,
                           AllocationTotals& allocations) {
    if (!profiling()) {
        allocations = allocation_totals();
        return;
    }
    VOXEL_PROFILE_ZONE("counters");
    record_audio_counters(scene);
    record_animation_counters(scene);
    record_particle_counters(scene);
    record_ui_counters(scene, counts.ui_draw);
    record_memory_counters(allocations);
    double voxel_cells = 0.0;
    for (const RenderGrid& entry : frame.grids) {
        if (entry.grid != nullptr) {
            const GridDims dims = entry.grid->dims();
            voxel_cells += static_cast<double>(dims.x) * dims.y * dims.z;
        }
    }
    const auto inactive =
        std::ranges::count_if(scene.entities(), [&scene](EntityHandle entity) {
            return !scene.is_entity_active_in_hierarchy(entity);
        });
    profile_counter("scene/entities",
                    static_cast<double>(scene.entities().size()));
    profile_counter("scene/inactive entities", static_cast<double>(inactive));
    profile_counter("scene/groups",
                    static_cast<double>(scene.group_names().size()));
    profile_counter("scene/queued destroys",
                    static_cast<double>(counts.queued_entities));
    profile_counter("scene/changes",
                    static_cast<double>(counts.recent_changes));
    profile_counter("render/grids", static_cast<double>(frame.grids.size()));
    profile_counter("render/lights", static_cast<double>(frame.lights.size()));
    profile_counter("render/voxel cells", voxel_cells);
    profile_counter("render/pixels", static_cast<double>(frame.extent.width) *
                                         frame.extent.height);
    const PhysicsStats& physics = scene.physics().stats();
    profile_counter("physics/steps", counts.physics_steps);
    profile_counter("physics/awake bodies", physics.awake_bodies);
    profile_counter("physics/sleeping bodies", physics.sleeping_bodies);
    profile_counter("physics/inactive bodies", physics.inactive_bodies);
    profile_counter("physics/static bodies", physics.static_bodies);
    profile_counter("physics/broad phase pairs", physics.broad_phase_pairs);
    profile_counter("physics/contacts", physics.touching_contacts);
    profile_counter("physics/contact points", physics.contact_points);
    profile_counter("physics/islands", physics.islands);
    profile_counter("physics/contact colors", physics.contact_colors);
    profile_counter("physics/overflow contacts", physics.overflow_contacts);
    const TransformStats& transforms = scene.transform_stats();
    profile_counter("transforms/dirty", static_cast<double>(transforms.dirty));
    profile_counter("transforms/invalidated",
                    static_cast<double>(transforms.invalidated));
    profile_counter("transforms/resolved",
                    static_cast<double>(transforms.resolved));
    profile_counter("transforms/synchronized",
                    static_cast<double>(transforms.synchronized));
    profile_counter("transforms/interpolated",
                    static_cast<double>(transforms.interpolated));
}

/** Owns an optional frame profiler and binds it as the active one. */
class ProfilerSession final {
  public:
    /**
     * @brief Starts a capture when a path is given.
     * @param output Capture path; empty disables profiling.
     */
    explicit ProfilerSession(const std::filesystem::path& output) {
        if (!output.empty()) {
            profiler_.emplace(output);
            profiler_->bind();
        }
    }
    /** @brief Unbinds the active profiler. */
    ~ProfilerSession() {
        unbind_profiler();
    }

    ProfilerSession(const ProfilerSession&) = delete;
    ProfilerSession& operator=(const ProfilerSession&) = delete;
    ProfilerSession(ProfilerSession&&) = delete;
    ProfilerSession& operator=(ProfilerSession&&) = delete;

    /** @brief Opens the startup frame when profiling. */
    void begin_startup() {
        if (profiler_.has_value()) {
            profiler_->begin_startup();
        }
    }
    /**
     * @brief Opens a frame when profiling.
     * @param index Frame number.
     * @param warmup Whether the frame is flagged as warmup.
     */
    void begin_frame(std::uint64_t index, bool warmup) {
        if (profiler_.has_value()) {
            profiler_->begin_frame(index, warmup);
        }
    }
    /** @brief Closes the open frame when profiling. */
    void end_frame() {
        if (profiler_.has_value()) {
            profiler_->end_frame();
        }
    }
    /**
     * @brief Collects pending GPU results and closes the capture when
     * profiling.
     * @param renderer Renderer holding the outstanding GPU profile data.
     */
    void finish(Renderer& renderer) {
        if (profiler_.has_value()) {
            renderer.finish_profile();
            profiler_->finish();
        }
    }

  private:
    std::optional<FrameProfiler> profiler_;
};

/** Performs the steps the Rust frame loop asks for on the engine's objects. */
class FrameHost final {
  public:
    /** The objects the loop's steps act on. */
    struct Parts {
        App& app;
        const RunOptions& options;
        ProfilerSession& profiler;
        Window* window;
        Renderer& renderer;
        UiImgui* ui;
        Input& input;
        Scene& scene;
        SceneRuntime& runtime;
        const AppContext& context;
    };

    /**
     * @brief Binds the host to the objects it acts on.
     * @param parts The objects; they must outlive the host.
     */
    explicit FrameHost(const Parts& parts)
        : parts_{parts}, allocations_{allocation_totals()} {}

    /**
     * @brief Runs the frame loop to its end.
     * @throws Whatever a step threw, or std::runtime_error when the loop itself
     * failed.
     */
    void run() {
        const WindowConfig& window = parts_.options.window;
        const VoxelLoopConfig config{
            .screenshot_frame = parts_.options.screenshot_frame,
            .max_frames = parts_.options.max_frames,
            .profile_warmup = parts_.options.profile_warmup,
            .width = window.width,
            .height = window.height,
            .headless = parts_.options.headless ? 1U : 0U,
            .fixed_frame_time = parts_.options.fixed_frame_time ? 1U : 0U,
            .audible = parts_.app.plays_audio() ? 1U : 0U,
            .screenshot = parts_.options.screenshot.empty() ? 0U : 1U,
            .quit_after_screenshot =
                parts_.options.quit_after_screenshot ? 1U : 0U,
            .padding = 0U};
        const VoxelLoopHost host{this, &FrameHost::trampoline};
        std::string message;
        int outcome = 0;
        message = sized_bytes<VoxelLoopBuffer>([&](VoxelLoopBuffer* buffer) {
            outcome = voxel_frame_loop_run(&config, &host, buffer);
        });
        if (outcome == 1 && failure_) {
            std::rethrow_exception(failure_);
        }
        if (outcome != 0) {
            throw std::runtime_error{message};
        }
    }

  private:
    /**
     * @brief Entry point of the C callback.
     * @param user The FrameHost.
     * @param op The step to perform.
     * @param io What the step reads and writes.
     * @return Nonzero when the step threw; the exception is kept.
     */
    static int trampoline(void* user, std::uint32_t op,
                          VoxelLoopIo* io) noexcept {
        auto& self = *static_cast<FrameHost*>(user);
        try {
            self.perform(static_cast<VoxelLoopOp>(op), *io);
            return 0;
        } catch (...) {
            self.failure_ = std::current_exception();
            return 1;
        }
    }

    /**
     * @brief Routes a window event to the interface, the input and the
     * application.
     * @param event The event.
     */
    void dispatch_event(const WindowEvent& event) {
        UiImgui& ui = *parts_.ui;
        ui::Ui& ui_system = parts_.context.ui;
        Input& input = parts_.input;
        ui.process_event(event);
        const bool imgui_owns_mouse = ui.wants_mouse();
        const bool imgui_owns_keyboard = ui.wants_keyboard();
        if (!imgui_owns_mouse && !imgui_owns_keyboard) {
            if (ui::Event translated; translate_ui_event(event, translated)) {
                ui_system.push_event(std::move(translated));
            }
        }
        const bool ui_owns_mouse =
            (imgui_owns_mouse || ui_system.wants_mouse()) &&
            input.mouse_mode() == MouseMode::Visible;
        InputAccess::process_event(input, event, ui_owns_mouse,
                                   imgui_owns_keyboard ||
                                       ui_system.wants_keyboard());
        if (event.kind == WindowEventKind::file_dropped &&
            !event.text.empty()) {
            parts_.app.file_dropped(
                FileDrop{std::filesystem::path{event.text}, event.position});
        }
    }

    /**
     * @brief Answers a poll or wait for a window event.
     * @param found Whether an event arrived.
     * @param io Receives the event's kind, or loop_no_event.
     */
    void answer_event(bool found, VoxelLoopIo& io) {
        if (!found) {
            io.value = loop_no_event;
            return;
        }
        dispatch_event(event_);
        io.value = static_cast<std::uint32_t>(event_.kind);
    }

    /**
     * @brief Builds the frame information a step reads.
     * @param io The step's data.
     * @return The frame information.
     */
    static FrameInfo frame_info(const VoxelLoopIo& io) {
        FrameInfo info{};
        info.delta_seconds = io.delta_seconds;
        info.elapsed_seconds = io.elapsed_seconds;
        info.frame_index = io.frame_index;
        info.aspect_ratio = io.aspect_ratio;
        info.physics_steps = io.physics_steps;
        info.physics_alpha = io.alpha;
        return info;
    }

    /**
     * @brief Builds the fixed step information a step reads.
     * @param io The step's data.
     * @return The fixed step information.
     */
    FixedFrameInfo fixed_info(const VoxelLoopIo& io) {
        FixedFrameInfo fixed{};
        fixed.elapsed_seconds = io.elapsed_seconds;
        fixed.step_seconds = io.step_seconds;
        fixed.step_index = parts_.scene.physics().step_index();
        return fixed;
    }

    /**
     * @brief Performs the steps that read and write the window and the input.
     * @param op The step.
     * @param io What the step reads and writes.
     * @return True when the step was one of these.
     */
    bool perform_window(VoxelLoopOp op, VoxelLoopIo& io) {
        Window& window = *parts_.window;
        ui::Ui& ui_system = parts_.context.ui;
        switch (op) {
        case VoxelLoopOp::poll_event:
            answer_event(window.poll_event(event_), io);
            return true;
        case VoxelLoopOp::pump_dialogs:
            pump_file_dialogs();
            return true;
        case VoxelLoopOp::drawable_size:
            io.value = window.drawable_size(io.width, io.height) ? 1U : 0U;
            return true;
        case VoxelLoopOp::wait_event:
            answer_event(window.wait_event(event_, io.width), io);
            return true;
        case VoxelLoopOp::window_size:
            io.value = window.size(io.width, io.height) ? 1U : 0U;
            return true;
        case VoxelLoopOp::mouse_mode:
            io.value = static_cast<std::uint32_t>(parts_.input.mouse_mode());
            return true;
        case VoxelLoopOp::apply_mouse_mode:
            static_cast<void>(
                window.set_mouse_mode(static_cast<MouseMode>(io.value)));
            return true;
        case VoxelLoopOp::wants_text_input:
            io.value =
                ui_system.wants_keyboard() || parts_.ui->wants_text_input()
                    ? 1U
                    : 0U;
            return true;
        case VoxelLoopOp::set_text_input:
            window.set_text_input(io.value != 0);
            return true;
        case VoxelLoopOp::render_resolution: {
            const DisplaySize requested = render_resolution();
            const bool requesting = requested.width > 0 && requested.height > 0;
            io.value = requesting ? 1U : 0U;
            io.width = requested.width;
            io.height = requested.height;
            return true;
        }
        case VoxelLoopOp::request_resize:
            parts_.renderer.request_resize();
            return true;
        default:
            return false;
        }
    }

    /**
     * @brief Performs the steps of a fixed step and of the update.
     * @param op The step.
     * @param io What the step reads and writes.
     * @return True when the step was one of these.
     */
    bool perform_simulation(VoxelLoopOp op, VoxelLoopIo& io) {
        Scene& scene = parts_.scene;
        switch (op) {
        case VoxelLoopOp::physics_settings: {
            PhysicsWorld& physics = scene.physics();
            const PhysicsSettings& settings = physics.settings();
            const PhysicsDebug& debug = physics.debug();
            io.step_seconds = settings.fixed_step_seconds;
            io.max_steps = settings.max_steps_per_frame;
            io.mode = !parts_.app.simulates_physics() ? 0U
                      : debug.paused                  ? 1U
                                                      : 2U;
            io.single_steps = debug.single_steps;
            return true;
        }
        case VoxelLoopOp::consume_single_steps:
            scene.physics().debug().single_steps -= io.value;
            return true;
        case VoxelLoopOp::begin_fixed_step:
            InputAccess::begin_step(parts_.input);
            return true;
        case VoxelLoopOp::game_fixed_update:
            parts_.app.fixed_update(parts_.context, fixed_info(io));
            return true;
        case VoxelLoopOp::runtime_fixed_update:
            parts_.runtime.fixed_update(fixed_info(io));
            InputAccess::end_step(parts_.input);
            return true;
        case VoxelLoopOp::step_physics:
            scene.step_physics();
            return true;
        case VoxelLoopOp::physics_events:
            parts_.runtime.after_physics_step();
            return true;
        case VoxelLoopOp::game_update:
            parts_.app.update(parts_.context, frame_info(io));
            return true;
        case VoxelLoopOp::runtime_update:
            parts_.runtime.update(frame_info(io));
            return true;
        case VoxelLoopOp::ui_layout:
            scene.resolve_ui_hierarchy();
            parts_.context.ui.update();
            return true;
        default:
            return false;
        }
    }

    /**
     * @brief Performs the steps from the interface frame to the draw.
     * @param op The step.
     * @param io What the step reads and writes.
     * @return True when the step was one of these.
     */
    bool perform_presentation(VoxelLoopOp op, VoxelLoopIo& io) {
        Scene& scene = parts_.scene;
        ui::Ui& ui_system = parts_.context.ui;
        switch (op) {
        case VoxelLoopOp::ui_begin:
            parts_.ui->begin_frame();
            return true;
        case VoxelLoopOp::ui_draw:
            ui_system.draw();
            parts_.ui->end_frame();
            return true;
        case VoxelLoopOp::snapshot_counts:
            counts_ = FrameCounts{};
            counts_.queued_entities = scene.queued_destroy_entities().size();
            counts_.recent_changes = scene.changes().size();
            counts_.physics_steps = io.value;
            return true;
        case VoxelLoopOp::structural_boundary:
            parts_.runtime.structural_boundary();
            return true;
        case VoxelLoopOp::resolve_transforms:
            scene.resolve_transforms();
            scene.apply_transform_interpolation(io.alpha);
            return true;
        case VoxelLoopOp::submit_audio:
            submit_scene_audio(scene, io.delta_seconds);
            return true;
        case VoxelLoopOp::build_render_frame:
            frame_.emplace(build_render_frame(
                scene, Extent{static_cast<std::uint32_t>(io.width),
                              static_cast<std::uint32_t>(io.height)}));
            frame_->delta_seconds = io.delta_seconds;
            return true;
        case VoxelLoopOp::snapshot_ui_draw:
            counts_.ui_draw = ui_system.draw_stats();
            return true;
        case VoxelLoopOp::record_counters:
            record_frame_counters(scene, frame(), counts_, allocations_);
            return true;
        case VoxelLoopOp::reset_allocations:
            allocations_ = allocation_totals();
            return true;
        case VoxelLoopOp::submit_interface:
            ui_system.present(parts_.renderer.token(),
                              static_cast<std::uint32_t>(io.width),
                              static_cast<std::uint32_t>(io.height));
            parts_.ui->submit(static_cast<std::uint32_t>(io.width),
                              static_cast<std::uint32_t>(io.height));
            return true;
        default:
            return false;
        }
    }

    /**
     * @brief Performs one step of the frame loop.
     * @param op The step.
     * @param io What the step reads and writes.
     */
    void perform(VoxelLoopOp op, VoxelLoopIo& io) {
        if (perform_window(op, io) || perform_simulation(op, io) ||
            perform_presentation(op, io)) {
            return;
        }
        Renderer& renderer = parts_.renderer;
        switch (op) {
        case VoxelLoopOp::begin_profile_frame:
            parts_.profiler.begin_frame(io.frame_index, io.value != 0);
            break;
        case VoxelLoopOp::end_profile_frame:
            parts_.profiler.end_frame();
            break;
        case VoxelLoopOp::begin_input_frame:
            InputAccess::begin_frame(parts_.input);
            break;
        case VoxelLoopOp::set_viewport: {
            const Vec2 size{static_cast<float>(io.width),
                            static_cast<float>(io.height)};
            InputAccess::set_viewport_size(parts_.input, size);
            parts_.context.ui.set_viewport_size(size);
            break;
        }
        case VoxelLoopOp::process_ui_events:
            parts_.context.ui.process_events();
            break;
        case VoxelLoopOp::capture_pending:
            io.value = renderer.capture_pending() ? 1U : 0U;
            break;
        case VoxelLoopOp::request_capture:
            renderer.request_capture();
            break;
        case VoxelLoopOp::draw: {
            const Color background = frame().environment.background;
            renderer.set_render_extent(
                Extent{static_cast<std::uint32_t>(io.extra_width),
                       static_cast<std::uint32_t>(io.extra_height)});
            renderer.draw(
                io.width, io.height,
                std::array{background.r, background.g, background.b, 1.0F},
                frame());
            break;
        }
        case VoxelLoopOp::take_capture:
            io.value = renderer.take_capture(captured_) ? 1U : 0U;
            break;
        case VoxelLoopOp::save_screenshot:
            save_screenshot();
            break;
        case VoxelLoopOp::frame_mark:
            VOXEL_PROFILE_FRAME_MARK;
            break;
        case VoxelLoopOp::wants_exit:
            io.value = parts_.app.wants_exit() ? 1U : 0U;
            break;
        case VoxelLoopOp::finish:
            parts_.profiler.finish(renderer);
            release_desktop_resources();
            break;
        default:
            throw std::logic_error{"Unknown frame loop step"};
        }
    }

    /** @brief Writes the captured image to the screenshot path. */
    void save_screenshot() const {
        try {
            save_png(captured_, parts_.options.screenshot);
            std::fprintf(stdout, "wrote %s (%ux%u)\n",
                         parts_.options.screenshot.string().c_str(),
                         captured_.width, captured_.height);
            std::fflush(stdout);
        } catch (const std::exception& problem) {
            std::fprintf(stderr, "%s\n", problem.what());
        }
    }

    /**
     * @brief Reads the render frame built this frame.
     * @return The frame.
     * @throws std::logic_error When no frame was built.
     */
    const RenderFrame& frame() const {
        if (!frame_.has_value()) {
            throw std::logic_error{"No render frame was built"};
        }
        return *frame_;
    }

    Parts parts_;
    WindowEvent event_;
    FrameCounts counts_;
    AllocationTotals allocations_;
    std::optional<RenderFrame> frame_;
    Image captured_;
    std::exception_ptr failure_;
};

} // namespace

int run(App& app) {
    return run(app, WindowConfig{});
}

RunOptions parse_run_options(int argc, char** argv) {
    BinaryWriter arguments;
    arguments.u32(static_cast<std::uint32_t>(argc));
    for (const char* argument :
         std::span<char* const>{argv, static_cast<std::size_t>(argc)}) {
        arguments.text(argument);
    }
    const std::string& encoded = arguments.bytes();
    std::uint32_t parsed = 0;
    const std::string options_bytes =
        sized_bytes<VoxelLoopBuffer>([&](VoxelLoopBuffer* buffer) {
            parsed = voxel_run_options_parse(
                reinterpret_cast<const std::uint8_t*>(encoded.data()),
                encoded.size(), buffer);
        });
    if (parsed == 0) {
        throw std::runtime_error{"The command line could not be parsed"};
    }
    BinaryReader in{options_bytes};
    RunOptions options;
    options.project_root = in.text();
    options.startup_scene = in.text();
    options.screenshot = in.text();
    options.profile = in.text();
    options.screenshot_frame = in.u64();
    options.max_frames = in.u64();
    options.profile_warmup = in.u64();
    options.window.embed_handle = static_cast<std::uintptr_t>(in.u64());
    options.window.width = in.i32();
    options.window.height = in.i32();
    options.headless = in.u8() != 0;
    options.vsync = in.u8() != 0;
    options.fixed_frame_time = in.u8() != 0;
    return options;
}

int run(App& app, const WindowConfig& window) {
    RunOptions options;
    options.window = window;
    return run(app, options);
}

int run(App& app, const RunOptions& options) {
    const WindowConfig& window_config = options.window;
    try {
        VOXEL_PROFILE_THREAD_NAME("main");
        ProfilerSession profiler{options.profile};
        profiler.begin_startup();
        const bool headless = options.headless;
        std::optional<Window> window;
        std::optional<Renderer> renderer;
        std::optional<UiImgui> ui;
        if (headless) {
            VOXEL_PROFILE_ZONE("renderer");
            renderer.emplace(static_cast<std::uint32_t>(window_config.width),
                             static_cast<std::uint32_t>(window_config.height));
        } else {
            {
                VOXEL_PROFILE_ZONE("window");
                window.emplace(window_config);
            }
            VOXEL_PROFILE_ZONE("renderer");
            renderer.emplace(*window);
            renderer->set_vsync(options.vsync);
        }
        if (!headless) {
            VOXEL_PROFILE_ZONE("user interface");
            ui.emplace(*window, *renderer);
            bind_desktop_window(&*window);
            app.configure_ui();
        }

        InputMap input_map;
        app.configure_input(input_map);
        Input input{input_map};
        Scene scene;
        ui::Ui& ui_system = scene.ui();
        if (!headless) {
            ui_system.enable_drawing(true);
        }
        AssetLibrary assets = [&options] {
            VOXEL_PROFILE_ZONE("asset library");
            return AssetLibrary{options.project_root.empty()
                                    ? std::filesystem::current_path()
                                    : options.project_root};
        }();
        const bool audible = app.plays_audio();
        if (!headless && audible) {
            VOXEL_PROFILE_ZONE("audio device");
            AudioWorldConfig audio_config;
            audio_config.backend = AudioBackendKind::Device;
            scene.configure_audio(audio_config);
            if (scene.audio().backend() != AudioBackendKind::Device) {
                std::fprintf(stderr, "voxel: audio is silent: %s\n",
                             scene.audio().diagnostic().c_str());
            }
        }
        if (!audible) {
            scene.audio().set_suspended(true);
        }
        SceneRuntime runtime{scene, assets, component_registry()};
        runtime.set_animating(app.plays_animation());
        runtime.set_playing_particles(app.plays_particles());
        const AppContext context{scene, runtime, assets, ui_system};
        if (!options.startup_scene.empty()) {
            VOXEL_PROFILE_ZONE("startup scene");
            SceneAsset startup = [&assets, &options] {
                VOXEL_PROFILE_ZONE("read scene");
                return load_scene(assets.root() / options.startup_scene);
            }();
            {
                VOXEL_PROFILE_ZONE("realize scene");
                runtime.load(startup);
            }
            if (!runtime.error().empty()) {
                throw std::runtime_error{runtime.error()};
            }
        }
        {
            VOXEL_PROFILE_ZONE("game start");
            app.start(context);
        }
        profiler.end_frame();

        FrameHost{{app, options, profiler, window ? &*window : nullptr,
                   *renderer, ui ? &*ui : nullptr, input, scene, runtime,
                   context}}
            .run();
        return 0;
    } catch (const std::exception& error) {
        std::fprintf(stderr, "voxel: %s\n", error.what());
        return 1;
    }
}

} // namespace voxel
