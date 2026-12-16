//! Explicit coordinate-space types and conversions for Veyra.
//!
//! Keeps layout in `Logical` units while separating `Render` and `Physical`
//! spaces at output/render/input boundaries (`ARCHITECTURE.md` §5).

use smithay::utils::{Logical, Physical, Point, Rectangle, Size};

/// Marker type for compositor scene render coordinates (`T = L * R`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Render;

/// Output geometry parameters across Physical, Logical, and Render spaces.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OutputGeometry {
    /// Physical output dimensions in device pixels (`W x H`).
    pub physical_size: Size<i32, Physical>,
    /// Output origin in global logical desktop coordinates.
    pub logical_origin: Point<f64, Logical>,
    /// Requested visual output scale `S > 0`.
    pub visual_scale: f64,
    /// Chosen integer scene render multiplier `R >= 1`.
    pub render_scale: i32,
}

impl OutputGeometry {
    /// Create a new validated output geometry.
    pub fn new(
        physical_size: Size<i32, Physical>,
        logical_origin: Point<f64, Logical>,
        visual_scale: f64,
        render_scale: i32,
    ) -> Self {
        assert!(
            visual_scale.is_finite() && visual_scale > 0.0,
            "visual_scale must be finite and > 0"
        );
        assert!(render_scale >= 1, "render_scale must be >= 1");
        Self {
            physical_size,
            logical_origin,
            visual_scale,
            render_scale,
        }
    }

    /// Logical desktop dimensions `L = (W / S, H / S)`.
    pub fn logical_size(&self) -> Size<f64, Logical> {
        Size::from((
            self.physical_size.w as f64 / self.visual_scale,
            self.physical_size.h as f64 / self.visual_scale,
        ))
    }

    /// Integer-rounded logical dimensions for Wayland/Smithay `Space` placement.
    pub fn logical_size_i32(&self) -> Size<i32, Logical> {
        let logical = self.logical_size();
        Size::from((logical.w.round() as i32, logical.h.round() as i32))
    }

    /// Reference scene render target dimensions `T = (W * R / S, H * R / S)`.
    pub fn reference_render_size(&self) -> Size<i32, Render> {
        let r = f64::from(self.render_scale);
        Size::from((
            ((self.physical_size.w as f64) * r / self.visual_scale).round() as i32,
            ((self.physical_size.h as f64) * r / self.visual_scale).round() as i32,
        ))
    }

    /// Convert a global logical point into output-local physical coordinates.
    pub fn logical_to_physical(&self, point: Point<f64, Logical>) -> Point<f64, Physical> {
        Point::from((
            (point.x - self.logical_origin.x) * self.visual_scale,
            (point.y - self.logical_origin.y) * self.visual_scale,
        ))
    }

    /// Convert an output-local physical point into global logical coordinates.
    pub fn physical_to_logical(&self, point: Point<f64, Physical>) -> Point<f64, Logical> {
        Point::from((
            self.logical_origin.x + point.x / self.visual_scale,
            self.logical_origin.y + point.y / self.visual_scale,
        ))
    }

    /// Convert a global logical point into output-local render coordinates.
    pub fn logical_to_render(&self, point: Point<f64, Logical>) -> Point<f64, Render> {
        let r = f64::from(self.render_scale);
        Point::from((
            (point.x - self.logical_origin.x) * r,
            (point.y - self.logical_origin.y) * r,
        ))
    }

    /// Convert normalized `[0.0, 1.0]` host pointer coordinates to global logical coordinates.
    pub fn normalized_to_logical(&self, norm_x: f64, norm_y: f64) -> Point<f64, Logical> {
        let logical = self.logical_size();
        Point::from((
            self.logical_origin.x + norm_x.clamp(0.0, 1.0) * logical.w,
            self.logical_origin.y + norm_y.clamp(0.0, 1.0) * logical.h,
        ))
    }

    /// Compute an outward-rounded integer rectangle from fractional coordinates.
    pub fn round_outward_rect<Kind>(rect: Rectangle<f64, Kind>) -> Rectangle<i32, Kind> {
        let x1 = rect.loc.x.floor() as i32;
        let y1 = rect.loc.y.floor() as i32;
        let x2 = (rect.loc.x + rect.size.w).ceil() as i32;
        let y2 = (rect.loc.y + rect.size.h).ceil() as i32;
        Rectangle::new((x1, y1).into(), ((x2 - x1).max(0), (y2 - y1).max(0)).into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_1x_geometry() {
        let geom = OutputGeometry::new((1280, 800).into(), (0.0, 0.0).into(), 1.0, 1);
        assert_eq!(geom.logical_size(), Size::from((1280.0, 800.0)));
        assert_eq!(geom.reference_render_size(), Size::from((1280, 800)));
    }

    #[test]
    fn five_k_200_percent_stays_native_integer() {
        // PLAN.md §6 & ADR-011: 5120x2880 at S=R=2 -> logical 2560x1440, render 5120x2880
        let geom = OutputGeometry::new((5120, 2880).into(), (0.0, 0.0).into(), 2.0, 2);
        assert_eq!(geom.logical_size(), Size::from((2560.0, 1440.0)));
        assert_eq!(geom.reference_render_size(), Size::from((5120, 2880)));
    }

    #[test]
    fn four_k_150_percent_supersampling_reference_geometry() {
        // PLAN.md §6: 3840x2160 at S=1.5, candidate R=3 -> logical 2560x1440, render 7680x4320
        let geom = OutputGeometry::new((3840, 2160).into(), (0.0, 0.0).into(), 1.5, 3);
        assert_eq!(geom.logical_size(), Size::from((2560.0, 1440.0)));
        assert_eq!(geom.reference_render_size(), Size::from((7680, 4320)));
    }

    #[test]
    fn forward_and_inverse_pointer_round_trip_with_origin() {
        let geom = OutputGeometry::new((3840, 2160).into(), (2560.0, 0.0).into(), 1.5, 3);
        let logical_pt = Point::from((3000.5, 720.25));
        let physical_pt = geom.logical_to_physical(logical_pt);
        let round_trip = geom.physical_to_logical(physical_pt);
        assert!((round_trip.x - logical_pt.x).abs() < 1e-9);
        assert!((round_trip.y - logical_pt.y).abs() < 1e-9);

        let render_pt = geom.logical_to_render(logical_pt);
        assert!((render_pt.x - (3000.5 - 2560.0) * 3.0).abs() < 1e-9);
        assert!((render_pt.y - 720.25 * 3.0).abs() < 1e-9);
    }

    #[test]
    fn outward_rounding_covers_fractional_bounds() {
        let rect: Rectangle<f64, Logical> =
            Rectangle::new((10.2, 20.8).into(), (100.1, 50.4).into());
        let rounded = OutputGeometry::round_outward_rect(rect);
        assert_eq!(rounded, Rectangle::new((10, 20).into(), (101, 52).into()));
    }
}
