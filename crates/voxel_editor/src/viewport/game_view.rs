//! How the Game panel sizes the game surface inside its area.

/// How the Game panel sizes the surface: to the whole area, to an aspect
/// ratio, or to a fixed pixel resolution.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GameFit {
    /// The whole available area.
    Free,
    /// An aspect ratio, given by the preset's width and height.
    Aspect,
    /// A fixed pixel resolution, capped at its native size.
    Resolution,
}

/// A selectable game surface preset.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct GameResolution {
    /// The label shown in the picker.
    pub label: &'static str,
    /// How the preset fits the area.
    pub fit: GameFit,
    /// The width, or the aspect ratio's numerator.
    pub width: i32,
    /// The height, or the aspect ratio's denominator.
    pub height: i32,
}

/// The least surface zoom.
pub const MIN_GAME_ZOOM: f32 = 1.0;

/// The greatest surface zoom.
pub const MAX_GAME_ZOOM: f32 = 5.0;

/// Every selectable resolution preset.
const RESOLUTIONS: [GameResolution; 7] = [
    GameResolution {
        label: "Free Aspect",
        fit: GameFit::Free,
        width: 0,
        height: 0,
    },
    GameResolution {
        label: "16:9 Aspect",
        fit: GameFit::Aspect,
        width: 16,
        height: 9,
    },
    GameResolution {
        label: "16:10 Aspect",
        fit: GameFit::Aspect,
        width: 16,
        height: 10,
    },
    GameResolution {
        label: "Full HD (1920x1080)",
        fit: GameFit::Resolution,
        width: 1920,
        height: 1080,
    },
    GameResolution {
        label: "WXGA (1366x768)",
        fit: GameFit::Resolution,
        width: 1366,
        height: 768,
    },
    GameResolution {
        label: "QHD (2560x1440)",
        fit: GameFit::Resolution,
        width: 2560,
        height: 1440,
    },
    GameResolution {
        label: "4K UHD (3840x2160)",
        fit: GameFit::Resolution,
        width: 3840,
        height: 2160,
    },
];

/// Returns every selectable resolution preset.
pub fn game_resolutions() -> &'static [GameResolution] {
    &RESOLUTIONS
}

/// Returns a preset by index, clamped to the valid range.
pub fn game_resolution(index: i32) -> &'static GameResolution {
    let last = RESOLUTIONS.len() - 1;
    let clamped = usize::try_from(index.max(0)).map_or(last, |value| value.min(last));
    &RESOLUTIONS[clamped]
}

/// The Game panel's chosen resolution preset and zoom.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GameViewSettings {
    /// Index of the chosen preset.
    pub resolution: i32,
    /// The requested zoom.
    pub zoom: f32,
}

impl Default for GameViewSettings {
    /// The first preset at unit zoom.
    fn default() -> Self {
        Self {
            resolution: 0,
            zoom: 1.0,
        }
    }
}

/// Where the game is shown on screen: its rectangle, scale relative to the
/// preset and whether it is visible.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GameSurface {
    /// Top-left corner in screen pixels.
    pub min: [f32; 2],
    /// Size in screen pixels.
    pub size: [f32; 2],
    /// Scale relative to the preset.
    pub scale: f32,
    /// Whether the surface is shown.
    pub visible: bool,
}

/// Computes the centred surface of a preset inside an area, shrinking it to
/// fit and capping fixed resolutions at their native size.
pub fn fit_game_surface(
    area_min: [f32; 2],
    area_size: [f32; 2],
    resolution: &GameResolution,
    zoom: f32,
) -> GameSurface {
    let area_width = area_size[0].max(1.0);
    let area_height = area_size[1].max(1.0);

    let mut fitted = [area_width, area_height];
    if resolution.width > 0 && resolution.height > 0 {
        let aspect = resolution.width as f32 / resolution.height as f32;
        fitted[1] = area_height.min(area_width / aspect);
        fitted[0] = fitted[1] * aspect;
    }
    if resolution.fit == GameFit::Resolution {
        let cap = (fitted[0] / resolution.width as f32).min(1.0);
        fitted[0] = resolution.width as f32 * cap;
        fitted[1] = resolution.height as f32 * cap;
    }

    let wanted = voxel_math::clamp(zoom, MIN_GAME_ZOOM, MAX_GAME_ZOOM);
    let sized = [fitted[0] * wanted, fitted[1] * wanted];
    let limit = 1.0_f32
        .min(area_width / sized[0])
        .min(area_height / sized[1]);
    let sized = [sized[0] * limit, sized[1] * limit];

    let size = [sized[0].floor().max(1.0), sized[1].floor().max(1.0)];
    let min = [
        area_min[0] + ((area_width - size[0]) * 0.5).floor(),
        area_min[1] + ((area_height - size[1]) * 0.5).floor(),
    ];
    let scale = if resolution.fit == GameFit::Resolution {
        size[0] / resolution.width as f32
    } else {
        wanted * limit
    };
    GameSurface {
        min,
        size,
        scale,
        visible: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Tells whether two floats agree.
    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-4
    }

    /// Finds a preset by label.
    fn by_label(label: &str) -> &'static GameResolution {
        game_resolutions()
            .iter()
            .find(|resolution| resolution.label == label)
            .unwrap_or_else(|| game_resolution(0))
    }

    #[test]
    fn free_and_aspect_fits() {
        let origin = [10.0, 20.0];
        let area = [800.0, 600.0];
        let free = fit_game_surface(origin, area, by_label("Free Aspect"), 1.0);
        assert!(near(free.size[0], 800.0) && near(free.size[1], 600.0));
        assert!(near(free.min[0], 10.0) && near(free.min[1], 20.0));
        assert!(near(free.scale, 1.0));

        let wide = fit_game_surface(origin, area, by_label("16:9 Aspect"), 1.0);
        assert!(near(wide.size[0], 800.0) && near(wide.size[1], 450.0));
        assert!(near(wide.min[0], 10.0) && near(wide.min[1], 95.0));

        let tall = fit_game_surface(origin, [400.0, 600.0], by_label("16:9 Aspect"), 1.0);
        assert!(near(tall.size[0], 400.0) && near(tall.size[1], 225.0));
        assert!(near(tall.min[1], 207.0));
    }

    #[test]
    fn fixed_resolutions_shrink_cap_and_zoom() {
        let qhd = fit_game_surface([0.0; 2], [1280.0, 900.0], by_label("QHD (2560x1440)"), 1.0);
        assert!(near(qhd.scale, 0.5));
        assert!(near(qhd.size[0], 1280.0) && near(qhd.size[1], 720.0));

        let big = [4000.0, 3000.0];
        let small = fit_game_surface([0.0; 2], big, by_label("WXGA (1366x768)"), 1.0);
        assert!(near(small.scale, 1.0));
        assert!(near(small.size[0], 1366.0) && near(small.size[1], 768.0));

        let zoomed = fit_game_surface([0.0; 2], big, by_label("WXGA (1366x768)"), 2.0);
        assert!(near(zoomed.scale, 2.0));
        assert!(near(zoomed.size[0], 2732.0) && near(zoomed.min[0], 634.0));

        let capped = fit_game_surface([0.0; 2], [1280.0, 900.0], by_label("QHD (2560x1440)"), 5.0);
        assert!(near(capped.scale, 0.5));
        assert!(near(capped.size[0], 1280.0) && near(capped.size[1], 720.0));

        let clamped = fit_game_surface([0.0; 2], [800.0, 600.0], by_label("Free Aspect"), 4.0);
        assert!(near(clamped.size[0], 800.0) && near(clamped.size[1], 600.0));
        assert!(near(clamped.scale, 1.0));
    }

    #[test]
    fn collapsed_area_and_index_clamping() {
        let collapsed = fit_game_surface([0.0; 2], [0.0; 2], by_label("Free Aspect"), 1.0);
        assert!(collapsed.size[0] >= 1.0 && collapsed.size[1] >= 1.0);
        assert_eq!(game_resolution(-1).label, game_resolutions()[0].label);
        assert_eq!(
            game_resolution(999).label,
            game_resolutions()[game_resolutions().len() - 1].label
        );
    }
}
