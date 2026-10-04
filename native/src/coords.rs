pub const MAP_WORLD_MIN: f32 = -1.0;
pub const MAP_WORLD_MAX: f32 = 1.0;

/// How far the camera tips away from straight-down, in degrees.
///
/// Zero is a pure top-down view, which renders every 3D model as its top face
/// and makes elevation invisible. Around 55 degrees gives the conventional
/// strategy-game view: enough tilt for a unit to have a visible side, little
/// enough that the battlefield is still read from above.
///
/// Mirrored in `WorldCoords.tiltDegrees` in `app/lib/src/coords.dart`; the two
/// are asserted equal by `native/tests/format_parity.rs`. They must agree or the
/// desktop GPU render and the browser's 2D painter place things differently.
pub const TILT_DEGREES: f32 = 55.0;

/// Maps canvas pixel coordinates (px, py) to canonical orthographic world space [-1.0, 1.0].
pub fn pixel_to_world(
    px: f32,
    py: f32,
    width: f32,
    height: f32,
    cam_x: f32,
    cam_y: f32,
) -> (f32, f32) {
    let ndc_x = (px / width) * 2.0 - 1.0;
    let ndc_y = 1.0 - (py / height) * 2.0;
    (cam_x + ndc_x, cam_y + ndc_y)
}

/// Maps canonical orthographic world coordinates (wx, wy) to canvas pixel coordinates.
pub fn world_to_pixel(
    wx: f32,
    wy: f32,
    width: f32,
    height: f32,
    cam_x: f32,
    cam_y: f32,
) -> (f32, f32) {
    let ndc_x = wx - cam_x;
    let ndc_y = wy - cam_y;
    let px = (ndc_x + 1.0) * 0.5 * width;
    let py = (1.0 - ndc_y) * 0.5 * height;
    (px, py)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canvas_center_maps_to_camera() {
        let (x, y) = pixel_to_world(384.0, 288.0, 768.0, 576.0, 0.0, 0.0);
        assert!((x).abs() < 1e-4);
        assert!((y).abs() < 1e-4);
    }

    #[test]
    fn canvas_left_maps_to_world_minus_one() {
        let (x, _) = pixel_to_world(0.0, 288.0, 768.0, 576.0, 0.0, 0.0);
        assert!((x + 1.0).abs() < 1e-4);
    }

    #[test]
    fn round_trip_pixel_world() {
        let (wx, wy) = pixel_to_world(120.0, 80.0, 768.0, 576.0, 0.2, -0.1);
        let (px, py) = world_to_pixel(wx, wy, 768.0, 576.0, 0.2, -0.1);
        assert!((px - 120.0).abs() < 1e-3);
        assert!((py - 80.0).abs() < 1e-3);
    }

    #[test]
    fn rejects_perspective_frustum_scale() {
        // Old Flutter code used ndc * (11.0457 / 2). That must not be our contract.
        let (x, _) = pixel_to_world(0.0, 288.0, 768.0, 576.0, 0.0, 0.0);
        assert!((x + 1.0).abs() < 0.01);
        assert!(x.abs() < 2.0);
    }
}
