//! The profiler panel: the frames of a running or loaded capture as a graph,
//! with the zones of the chosen frame as tables and a flame chart, and the
//! statistics and counters of the whole capture.

use std::cell::RefCell;
use std::collections::HashSet;
use std::path::Path;
use std::time::Instant;

use voxel_gui::{
    Element, FieldHandle, FocusId, Interactive, ScrollHandle, States, Styled, TabItem, TableState,
    TabsHandle, Tone, button, checkbox, div, field, field_state, h_flex, scroll_area, scroll_state,
    separator_text, tab_bar, tabs_state, text, v_flex,
};
use voxel_window::{DialogKind, FileDialog, FileFilter};

use super::profiler_graph::{GraphFrame, flame_chart, frame_graph};
use super::profiler_model::{
    FrameChoice, SummaryCache, ZoneLayout, distribution_line, graph_scale_ms, toggle_node,
};
use super::profiler_tables::{counters_table, summary_table, zone_table};
use super::registry::View;
use crate::app::context::EditorContext;
use crate::app::message::{DialogPurpose, Message as AppMessage};
use crate::app::state::{EditorState, OpenDialog};

/// The most frames handed to the graph.
const GRAPH_FRAMES: usize = 1500;
/// The names of the tabs, in order.
const TABS: [&str; 5] = ["Frame", "Timeline", "Summary", "Startup", "Counters"];

/// The zone tree a toggle belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TreeKind {
    /// The frame thread of the frame tab.
    Cpu,
    /// The graphics device of the frame tab.
    Gpu,
    /// The other threads of the frame tab.
    Worker,
    /// The startup tab.
    Startup,
}

impl TreeKind {
    /// The slot of the tree in the view state.
    const fn slot(self) -> usize {
        match self {
            Self::Cpu => 0,
            Self::Gpu => 1,
            Self::Worker => 2,
            Self::Startup => 3,
        }
    }
}

/// A message of the profiler panel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    /// Pins a frame.
    SelectFrame(u64),
    /// Goes back to following the newest frame.
    Latest,
    /// Pauses or resumes a live capture.
    TogglePause,
    /// Asks for a capture file to load.
    Open,
    /// Asks where to copy the capture file.
    SaveAs,
    /// Discards the capture.
    Clear,
    /// Sets whether a launched game writes a capture.
    SetProfileOnPlay(bool),
    /// Shows a tab.
    SelectTab(usize),
    /// Opens or closes a zone row.
    ToggleNode(TreeKind, usize),
    /// Sets the filter text of the summary.
    SetFilter(String),
}

/// The application message that carries a profiler message.
pub fn wrap(message: Message) -> AppMessage {
    AppMessage::Panel(super::Message::Profiler(message))
}

/// What the panel keeps between frames.
struct ProfilerView {
    /// Which frame the tabs show.
    choice: FrameChoice,
    /// Whether a live capture is paused.
    paused: bool,
    /// The tab shown.
    tab: usize,
    /// The merged zone trees.
    layouts: [ZoneLayout; 4],
    /// The rows whose open state was flipped, per tree.
    toggled: [HashSet<usize>; 4],
    /// The statistics.
    summary: SummaryCache,
    /// The filter text.
    filter: String,
    /// The filter field.
    field: FieldHandle,
    /// The tab strip.
    tabs: TabsHandle,
    /// The scroll of the frame tab.
    frame_scroll: ScrollHandle,
    /// The scroll of the timeline tab.
    timeline_scroll: ScrollHandle,
    /// The scroll of the startup tab.
    startup_scroll: ScrollHandle,
    /// The tables.
    tables: States<TableState>,
    /// The time the panel was first used.
    started: Instant,
}

impl ProfilerView {
    /// A view with nothing chosen.
    fn new() -> Self {
        Self {
            choice: FrameChoice::default(),
            paused: false,
            tab: 0,
            layouts: Default::default(),
            toggled: Default::default(),
            summary: SummaryCache::default(),
            filter: String::new(),
            field: field_state("", false),
            tabs: tabs_state(),
            frame_scroll: scroll_state(),
            timeline_scroll: scroll_state(),
            startup_scroll: scroll_state(),
            tables: States::new(),
            started: Instant::now(),
        }
    }

    /// Forgets the layouts and the pinned frame, for a new capture.
    fn reset(&mut self) {
        self.choice.selected = None;
        for layout in &mut self.layouts {
            layout.clear();
        }
        for set in &mut self.toggled {
            set.clear();
        }
    }
}

thread_local! {
    /// The state of the panel.
    static VIEW: RefCell<ProfilerView> = RefCell::new(ProfilerView::new());
}

/// Runs a function on the state of the panel.
fn with_view<R>(run: impl FnOnce(&mut ProfilerView) -> R) -> R {
    VIEW.with(|view| run(&mut view.borrow_mut()))
}

/// The filter that lists capture files.
fn capture_filter() -> FileFilter {
    FileFilter::from_pattern("Profile capture", "vprof")
}

/// Opens a file dialog whose answer arrives as a dialog message.
fn ask(state: &mut EditorState, kind: DialogKind, dialog: &FileDialog, purpose: DialogPurpose) {
    let pending = voxel_window::show_dialog(kind, dialog, state.window.as_deref());
    state.dialogs.push(OpenDialog { purpose, pending });
}

/// Applies a profiler message.
pub fn update(state: &mut EditorState, message: Message) {
    match message {
        Message::SelectFrame(index) => with_view(|view| view.choice.selected = Some(index)),
        Message::Latest => with_view(|view| view.choice.selected = None),
        Message::TogglePause => with_view(|view| view.paused = !view.paused),
        Message::SelectTab(tab) => with_view(|view| view.tab = tab),
        Message::SetFilter(filter) => with_view(|view| view.filter = filter),
        Message::ToggleNode(kind, node) => {
            with_view(|view| toggle_node(&mut view.toggled[kind.slot()], node));
        }
        Message::SetProfileOnPlay(on) => state.context.settings.profile_game = on,
        Message::Clear => {
            state.context.launcher.profile_mut().clear();
            with_view(ProfilerView::reset);
        }
        Message::Open => {
            let dialog = FileDialog {
                title: "Open Profile Capture".to_owned(),
                directory: state.context.project_root.clone(),
                filters: vec![capture_filter()],
                allow_many: false,
            };
            ask(
                state,
                DialogKind::OpenFile,
                &dialog,
                DialogPurpose::OpenProfile,
            );
        }
        Message::SaveAs => {
            let directory = state
                .context
                .launcher
                .profile()
                .path()
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_default();
            let dialog = FileDialog {
                title: "Save Profile Capture".to_owned(),
                directory,
                filters: vec![capture_filter()],
                allow_many: false,
            };
            ask(
                state,
                DialogKind::SaveFile,
                &dialog,
                DialogPurpose::SaveProfile,
            );
        }
    }
}

/// Does what the answer of a profiler file dialog was asked for: loads the
/// chosen capture, or copies the capture file to the chosen path and logs it.
pub fn dialog_answered(context: &mut EditorContext, purpose: DialogPurpose, path: &Path) {
    match purpose {
        DialogPurpose::OpenProfile => {
            context.launcher.profile_mut().load(path);
            with_view(ProfilerView::reset);
        }
        DialogPurpose::SaveProfile => {
            let source = context.launcher.profile().path().to_path_buf();
            let mut target = path.to_path_buf();
            if target.extension().is_none() {
                target.set_extension("vprof");
            }
            match std::fs::copy(&source, &target) {
                Ok(_) => context
                    .console
                    .success(format!("Saved profile capture {}", target.display())),
                Err(problem) => context
                    .console
                    .error(format!("Could not save the profile capture: {problem}")),
            }
        }
        _ => {}
    }
}

/// The toolbar with the capture description.
fn toolbar(state: &EditorState, view: &ProfilerView) -> impl Element<AppMessage> + use<> {
    let feed = state.context.launcher.profile();
    let mut bar = h_flex().items_center().gap(6.0).p(4.0);
    if feed.following() {
        bar = bar.child(
            button(if view.paused { "Resume" } else { "Pause" })
                .on_click(wrap(Message::TogglePause)),
        );
    }
    let can_save = !feed.path().as_os_str().is_empty() && !feed.capture().frames.is_empty();
    bar = bar
        .child(button("Open...").on_click(wrap(Message::Open)))
        .child(
            button("Save As...")
                .disabled(!can_save)
                .on_click(wrap(Message::SaveAs)),
        )
        .child(button("Clear").on_click(wrap(Message::Clear)))
        .child(
            checkbox("Profile on Play", state.context.settings.profile_game)
                .on_toggle(|on| wrap(Message::SetProfileOnPlay(on))),
        );
    if view.choice.selected.is_some() {
        bar = bar.child(button("Latest").on_click(wrap(Message::Latest)));
    }
    let description = if feed.path().as_os_str().is_empty() {
        "No capture. Press Play, or open a .vprof file.".to_owned()
    } else {
        let name = feed
            .path()
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        format!(
            "{} {}, {} frames",
            if feed.following() { "Live" } else { "File" },
            name,
            feed.capture().frames.len()
        )
    };
    let bar = bar.child(text(description).tone(Tone::Secondary));
    if feed.error().is_empty() {
        v_flex().child(bar)
    } else {
        v_flex().child(bar).child(
            div()
                .px(8.0)
                .child(text(feed.error().to_owned()).tone(Tone::Error).wrap()),
        )
    }
}

/// A line of quiet text.
fn quiet(content: &str) -> impl Element<AppMessage> + use<> {
    div()
        .p(8.0)
        .child(text(content.to_owned()).tone(Tone::Secondary))
}

/// Builds the panel.
pub fn view(state: &EditorState) -> View {
    with_view(|view| build(state, view))
}

/// Builds the panel from its state.
fn build(state: &EditorState, view: &mut ProfilerView) -> View {
    let feed = state.context.launcher.profile();
    let capture = feed.capture();
    let toolbar = toolbar(state, view);
    if capture.frames.is_empty() {
        return Box::new(
            v_flex()
                .full()
                .child(toolbar)
                .child(quiet("Frames appear here while the game runs.")),
        );
    }
    let now = view.started.elapsed().as_secs_f64();
    view.summary
        .refresh(capture, feed.revision(), feed.following(), view.paused, now);
    if view.paused && view.choice.selected.is_none() {
        view.choice.selected = capture.frames.back().map(|frame| frame.index);
    }
    let summary = view.summary.summary().clone();
    let lines = distribution_line(&summary.frame, &summary.gpu);
    let line = h_flex()
        .gap(24.0)
        .px(8.0)
        .py(2.0)
        .child(text(lines[0].clone()).small())
        .child(text(lines[1].clone()).small())
        .child(text(lines[2].clone()).small());
    let skip = capture.frames.len().saturating_sub(GRAPH_FRAMES);
    let frames: Vec<GraphFrame> = capture
        .frames
        .iter()
        .skip(skip)
        .map(|frame| GraphFrame {
            index: frame.index,
            cpu_ms: frame.duration_ms,
            gpu_ms: frame.gpu_ms(),
        })
        .collect();
    let graph = frame_graph(
        frames,
        view.choice.selected,
        graph_scale_ms(summary.frame.p99_ms),
        feed.following() && !view.paused,
    );
    let shown = view.choice.shown(capture, now);
    let tabs = tab_bar::<AppMessage>(
        1,
        TABS.iter().map(|name| TabItem::new(*name)).collect(),
        view.tab,
        view.tabs.clone(),
    )
    .on_select(|tab| wrap(Message::SelectTab(tab)));
    let body: Box<dyn Element<AppMessage>> = match shown {
        None => Box::new(quiet("No frame.")),
        Some(frame) => detail(state, view, &summary, frame),
    };
    Box::new(
        v_flex()
            .full()
            .child(toolbar)
            .child(line)
            .child(graph)
            .child(tabs)
            .child(div().grow().overflow_hidden().child(body)),
    )
}

/// The tab chosen, for the frame shown.
fn detail(
    state: &EditorState,
    view: &mut ProfilerView,
    summary: &voxel_diagnostic::capture::Summary,
    frame: &voxel_diagnostic::Frame,
) -> Box<dyn Element<AppMessage>> {
    let capture = state.context.launcher.profile().capture();
    match view.tab {
        0 => frame_tab(view, capture, frame),
        1 => timeline_tab(view, capture, frame),
        2 => {
            let (table, _) = summary_table(
                view.tables.get(FocusId::named("profiler summary")),
                summary.zones.clone(),
                &view.filter,
            );
            let filter = field::<AppMessage>(FocusId::named("profiler filter"), view.field.clone())
                .placeholder("Filter (comma separated, - excludes)")
                .on_change(|text| wrap(Message::SetFilter(text.to_owned())))
                .w(260.0);
            Box::new(
                v_flex()
                    .full()
                    .child(div().p(4.0).child(filter))
                    .child(div().grow().child(table)),
            )
        }
        3 => startup_tab(view, capture),
        _ => Box::new(counters_table(
            view.tables.get(FocusId::named("profiler counters")),
            capture,
            frame,
            summary.counters.clone(),
        )),
    }
}

/// The tab with the CPU, GPU and other thread tables of a frame.
fn frame_tab(
    view: &mut ProfilerView,
    capture: &voxel_diagnostic::Capture,
    frame: &voxel_diagnostic::Frame,
) -> Box<dyn Element<AppMessage>> {
    let header = text(format!(
        "Frame {}: CPU {:.3} ms, GPU {:.3} ms",
        frame.index,
        frame.duration_ms,
        frame.gpu_ms()
    ));
    let mut column = v_flex().p(4.0).gap(4.0);
    let sections: [(
        &'static str,
        &'static str,
        TreeKind,
        &[voxel_diagnostic::Zone],
        f64,
    ); 3] = [
        (
            "CPU",
            "profiler cpu",
            TreeKind::Cpu,
            &frame.cpu,
            frame.duration_ms,
        ),
        (
            "GPU",
            "profiler gpu",
            TreeKind::Gpu,
            &frame.gpu,
            frame.gpu_ms(),
        ),
        (
            "Other threads",
            "profiler workers",
            TreeKind::Worker,
            &frame.workers,
            frame.duration_ms,
        ),
    ];
    for (title, id, kind, zones, span) in sections {
        column = column.child(separator_text(title));
        let table_state = view.tables.get(FocusId::named(id));
        let slot = kind.slot();
        let (table, _) = zone_table(
            id,
            table_state,
            capture,
            &mut view.layouts[slot],
            &view.toggled[slot],
            kind,
            zones,
            span,
        );
        if view.layouts[slot].is_empty() {
            column = column.child(text("No zones recorded.").tone(Tone::Secondary));
        } else {
            column = column.child(table);
        }
    }
    Box::new(
        v_flex()
            .full()
            .child(div().px(8.0).py(2.0).child(header))
            .child(
                div()
                    .grow()
                    .child(scroll_area(view.frame_scroll.clone(), column)),
            ),
    )
}

/// The startup duration and its zone table.
fn startup_tab(
    view: &mut ProfilerView,
    capture: &voxel_diagnostic::Capture,
) -> Box<dyn Element<AppMessage>> {
    let Some(startup) = &capture.startup else {
        return Box::new(quiet("This capture has no startup record."));
    };
    let mut heading = format!("Startup {:.1} ms", startup.duration_ms);
    if let Some(first) = capture.frames.front() {
        heading.push_str(&format!(
            "    First frame {:.1} ms, GPU {:.1} ms",
            first.duration_ms,
            first.gpu_ms()
        ));
    }
    let slot = TreeKind::Startup.slot();
    let table_state = view.tables.get(FocusId::named("profiler startup"));
    let (table, _) = zone_table(
        "profiler startup",
        table_state,
        capture,
        &mut view.layouts[slot],
        &view.toggled[slot],
        TreeKind::Startup,
        &startup.cpu,
        startup.duration_ms,
    );
    let content = if view.layouts[slot].is_empty() {
        Box::new(quiet("No zones recorded.")) as Box<dyn Element<AppMessage>>
    } else {
        Box::new(table)
    };
    Box::new(
        v_flex()
            .full()
            .child(div().px(8.0).py(2.0).child(text(heading)))
            .child(
                div()
                    .grow()
                    .child(scroll_area(view.startup_scroll.clone(), content)),
            ),
    )
}

/// The flame charts of a frame.
fn timeline_tab(
    view: &ProfilerView,
    capture: &voxel_diagnostic::Capture,
    frame: &voxel_diagnostic::Frame,
) -> Box<dyn Element<AppMessage>> {
    let column = v_flex()
        .p(8.0)
        .gap(4.0)
        .child(text("CPU, scaled to the frame").tone(Tone::Secondary))
        .child(flame_chart(capture, &frame.cpu, frame.duration_ms))
        .child(text("GPU, scaled to the GPU frame").tone(Tone::Secondary))
        .child(flame_chart(capture, &frame.gpu, frame.gpu_ms()));
    Box::new(scroll_area(view.timeline_scroll.clone(), column))
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use voxel_gui::{Gui, Size, Theme};

    use super::*;
    use crate::app::context::EditorContext;
    use crate::testing::ScratchDirectory;

    /// A capture file with a startup record, two frames and counters.
    fn capture_text() -> String {
        let format = voxel_diagnostic::recorder::CAPTURE_FORMAT;
        let version = voxel_diagnostic::recorder::CAPTURE_VERSION;
        let mut text = format!("{{\"format\":\"{format}\",\"version\":{version}}}\n");
        for (id, name) in ["Frame", "Update", "Render", "Pass", "render/draws"]
            .iter()
            .enumerate()
        {
            text.push_str(&format!("{{\"name\":{id},\"text\":\"{name}\"}}\n"));
        }
        text.push_str("{\"startup\":1,\"begin\":0,\"ms\":120,\"cpu\":[[0,-1,0,120],[1,0,0,40]],\"gpu\":[],\"workers\":[],\"counters\":[]}\n");
        for index in 1..=40 {
            let ms = 8.0 + f64::from(index % 7) * 4.0;
            text.push_str(&format!(
                "{{\"frame\":{index},\"begin\":0,\"ms\":{ms},\"cpu\":[[0,-1,0,{ms}],[1,0,0,3],[2,0,3,5],[1,0,8,2]],\"gpu\":[[3,-1,0,4]],\"workers\":[[1,-1,1,2]],\"counters\":[[4,{index}]]}}\n"
            ));
        }
        text
    }

    /// A state whose feed holds the capture file.
    fn loaded() -> (EditorState, ScratchDirectory) {
        let directory = ScratchDirectory::new("profiler-panel");
        let path = directory.path().join("play.vprof");
        std::fs::write(&path, capture_text()).expect("write capture");
        let mut state = EditorState::new(EditorContext::default(), Theme::default());
        state.context.launcher.profile_mut().load(&path);
        with_view(ProfilerView::reset);
        (state, directory)
    }

    /// Paints the panel and returns whether anything was drawn.
    fn paints(state: &EditorState) -> bool {
        let mut gui = Gui::<AppMessage>::new(Theme::default());
        gui.set_time(Duration::ZERO);
        gui.frame(Size::new(900.0, 420.0), 1.0, |_| view(state));
        !gui.draw_output().is_empty()
    }

    /// Every tab paints with a loaded capture, and an empty one paints too.
    #[test]
    fn every_tab_paints() {
        assert!(paints(&EditorState::new(
            EditorContext::default(),
            Theme::default()
        )));
        let (mut state, _directory) = loaded();
        for tab in 0..TABS.len() {
            update(&mut state, Message::SelectTab(tab));
            assert!(paints(&state));
        }
        update(&mut state, Message::SelectFrame(3));
        update(&mut state, Message::ToggleNode(TreeKind::Cpu, 1));
        update(&mut state, Message::SetFilter("render".to_owned()));
        assert!(paints(&state));
        update(&mut state, Message::SelectTab(0));
    }

    /// The tabs keep the order of the C++ panel.
    #[test]
    fn tabs_keep_their_order() {
        assert_eq!(
            TABS,
            ["Frame", "Timeline", "Summary", "Startup", "Counters"]
        );
    }

    /// Clear discards the capture and the pinned frame.
    #[test]
    fn clear_discards_the_capture() {
        let (mut state, _directory) = loaded();
        update(&mut state, Message::SelectFrame(5));
        update(&mut state, Message::Clear);
        assert!(state.context.launcher.profile().capture().frames.is_empty());
        assert_eq!(with_view(|view| view.choice.selected), None);
    }

    /// A saved capture is a copy of the file and the outcome is logged.
    #[test]
    fn save_copies_the_capture() {
        let (mut state, directory) = loaded();
        let target = directory.path().join("copy");
        dialog_answered(&mut state.context, DialogPurpose::SaveProfile, &target);
        assert!(directory.path().join("copy.vprof").exists());
        assert_eq!(state.context.console.error_count(), 0);
        dialog_answered(
            &mut state.context,
            DialogPurpose::SaveProfile,
            &directory.path().join("missing").join("x.vprof"),
        );
        assert_eq!(state.context.console.error_count(), 1);
    }
}
