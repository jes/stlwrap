use std::error::Error;
use std::fmt::{Display, Formatter};
use std::io::{Cursor, Read, Seek, Write};

use stl_io::{IndexedMesh, Normal, Triangle, Vertex};

#[derive(Debug, Clone, Copy)]
pub struct WrapConfig {
    pub max_length: f32,
    pub angle_axis: Axis,
    pub radius_axis: Axis,
    pub origin_offset: [f32; 3],
}

impl Default for WrapConfig {
    fn default() -> Self {
        Self {
            max_length: 1.0,
            angle_axis: Axis::X,
            radius_axis: Axis::Y,
            origin_offset: [0.0, 0.0, 0.0],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    X,
    Y,
    Z,
}

impl Axis {
    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "x" => Some(Self::X),
            "y" => Some(Self::Y),
            "z" => Some(Self::Z),
            _ => None,
        }
    }

    fn index(self) -> usize {
        match self {
            Self::X => 0,
            Self::Y => 1,
            Self::Z => 2,
        }
    }
}

#[derive(Debug)]
pub enum WrapError {
    InvalidMaxLength(f32),
    DuplicateAxes { angle_axis: Axis, radius_axis: Axis },
    Io(std::io::Error),
}

impl Display for WrapError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidMaxLength(v) => write!(f, "invalid max_length: {v} (must be > 0)"),
            Self::DuplicateAxes {
                angle_axis,
                radius_axis,
            } => write!(
                f,
                "invalid axis mapping: angle_axis ({angle_axis:?}) and radius_axis ({radius_axis:?}) must differ"
            ),
            Self::Io(e) => write!(f, "{e}"),
        }
    }
}

impl Error for WrapError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::InvalidMaxLength(_) | Self::DuplicateAxes { .. } => None,
            Self::Io(e) => Some(e),
        }
    }
}

impl From<std::io::Error> for WrapError {
    fn from(value: std::io::Error) -> Self {
        Self::Io(value)
    }
}

#[derive(Debug, Clone, Copy)]
struct WrapState {
    min_angle_axis: f32,
    max_angle_axis: f32,
    max_length: f32,
    angle_axis: Axis,
    radius_axis: Axis,
    height_axis: Axis,
    flip_winding: bool,
}

impl WrapState {
    fn from_triangles(triangles: &[Triangle], config: WrapConfig) -> Result<Self, WrapError> {
        if !config.max_length.is_finite() || config.max_length <= 0.0 {
            return Err(WrapError::InvalidMaxLength(config.max_length));
        }
        if config.angle_axis == config.radius_axis {
            return Err(WrapError::DuplicateAxes {
                angle_axis: config.angle_axis,
                radius_axis: config.radius_axis,
            });
        }
        let angle_idx = config.angle_axis.index();
        let mut min_angle_axis = f32::MAX;
        let mut max_angle_axis = f32::MIN;
        for t in triangles {
            for v in &t.vertices {
                min_angle_axis = min_angle_axis.min(v[angle_idx]);
                max_angle_axis = max_angle_axis.max(v[angle_idx]);
            }
        }
        if triangles.is_empty() {
            min_angle_axis = 0.0;
            max_angle_axis = 0.0;
        }

        let height_axis = [Axis::X, Axis::Y, Axis::Z]
            .iter()
            .copied()
            .find(|a| *a != config.angle_axis && *a != config.radius_axis)
            .unwrap_or(Axis::Z);
        let flip_winding = permutation_is_odd(config.angle_axis, config.radius_axis, height_axis);

        Ok(Self {
            min_angle_axis,
            max_angle_axis,
            max_length: config.max_length,
            angle_axis: config.angle_axis,
            radius_axis: config.radius_axis,
            height_axis,
            flip_winding,
        })
    }

    fn x_to_angle(&self, x: f32) -> f32 {
        let span = self.max_angle_axis - self.min_angle_axis;
        // convert x from the x range in the flat model into the corresponding angle on the cylindrical model
        let k = if span.abs() <= f32::EPSILON {
            0.0
        } else {
            (x - self.min_angle_axis) / span
        };
        k * std::f32::consts::TAU
    }

    fn wrap_xy(&self, x: f32, y: f32) -> (f32, f32) {
        // wrap (x,y) from the flat model onto the cylindrical model
        let angle = self.x_to_angle(x);
        (y * angle.cos(), y * angle.sin())
    }

    fn wrap_vertex(&self, v: Vertex) -> Vertex {
        let angle_coord = v[self.angle_axis.index()];
        let radius_coord = v[self.radius_axis.index()];
        let height_coord = v[self.height_axis.index()];
        let (x, y) = self.wrap_xy(angle_coord, radius_coord);
        Vertex::new([x, y, height_coord])
    }
}

pub fn wrap_stl_reader_writer<R: Read + Seek, W: Write>(
    reader: &mut R,
    writer: &mut W,
    config: WrapConfig,
) -> Result<(), WrapError> {
    let mesh = stl_io::read_stl(reader)?;
    let wrapped = wrap_indexed_mesh_with_config(&mesh, config)?;
    stl_io::write_stl(writer, wrapped.iter())?;
    Ok(())
}

pub fn wrap_stl_bytes(input: &[u8], config: WrapConfig) -> Result<Vec<u8>, WrapError> {
    let mut reader = Cursor::new(input);
    let mut output = Vec::new();
    wrap_stl_reader_writer(&mut reader, &mut output, config)?;
    Ok(output)
}

pub fn wrap_indexed_mesh(mesh: &IndexedMesh, max_length: f32) -> Result<Vec<Triangle>, WrapError> {
    wrap_indexed_mesh_with_config(
        mesh,
        WrapConfig {
            max_length,
            ..WrapConfig::default()
        },
    )
}

pub fn wrap_indexed_mesh_with_config(
    mesh: &IndexedMesh,
    config: WrapConfig,
) -> Result<Vec<Triangle>, WrapError> {
    wrap_indexed_mesh_with_progress(mesh, config, |_, _| {})
}

pub fn wrap_indexed_mesh_with_progress<F>(
    mesh: &IndexedMesh,
    config: WrapConfig,
    mut on_top_level_progress: F,
) -> Result<Vec<Triangle>, WrapError>
where
    F: FnMut(usize, usize),
{
    let mut triangles = Vec::with_capacity(mesh.faces.len());
    let ox = config.origin_offset[0];
    let oy = config.origin_offset[1];
    let oz = config.origin_offset[2];
    for face in &mesh.faces {
        let v0 = mesh.vertices[face.vertices[0]];
        let v1 = mesh.vertices[face.vertices[1]];
        let v2 = mesh.vertices[face.vertices[2]];
        triangles.push(Triangle {
            normal: face.normal,
            vertices: [
                Vertex::new([v0[0] - ox, v0[1] - oy, v0[2] - oz]),
                Vertex::new([v1[0] - ox, v1[1] - oy, v1[2] - oz]),
                Vertex::new([v2[0] - ox, v2[1] - oy, v2[2] - oz]),
            ],
        });
    }
    let state = WrapState::from_triangles(&triangles, config)?;
    let total = triangles.len();
    let mut subdivided = Vec::new();
    for (i, t) in triangles.iter().enumerate() {
        subdivide(t.clone(), &state, &mut subdivided);
        on_top_level_progress(i + 1, total);
    }

    let mut wrapped = Vec::with_capacity(subdivided.len());
    for t in subdivided {
        let v1 = state.wrap_vertex(t.vertices[0]);
        let v2 = state.wrap_vertex(t.vertices[1]);
        let v3 = state.wrap_vertex(t.vertices[2]);
        let (w1, w2, w3) = if state.flip_winding {
            (v1, v3, v2)
        } else {
            (v1, v2, v3)
        };
        wrapped.push(Triangle {
            normal: tri_normal(w1, w2, w3),
            vertices: [w1, w2, w3],
        });
    }
    Ok(wrapped)
}

pub fn wrap_triangles(input: &[Triangle], max_length: f32) -> Result<Vec<Triangle>, WrapError> {
    wrap_triangles_with_config(
        input,
        WrapConfig {
            max_length,
            ..WrapConfig::default()
        },
    )
}

pub fn wrap_triangles_with_config(
    input: &[Triangle],
    config: WrapConfig,
) -> Result<Vec<Triangle>, WrapError> {
    let state = WrapState::from_triangles(input, config)?;
    let mut subdivided = Vec::new();
    for t in input {
        subdivide(t.clone(), &state, &mut subdivided);
    }

    let mut wrapped = Vec::with_capacity(subdivided.len());
    for t in subdivided {
        let v1 = state.wrap_vertex(t.vertices[0]);
        let v2 = state.wrap_vertex(t.vertices[1]);
        let v3 = state.wrap_vertex(t.vertices[2]);
        let (w1, w2, w3) = if state.flip_winding {
            (v1, v3, v2)
        } else {
            (v1, v2, v3)
        };
        wrapped.push(Triangle {
            normal: tri_normal(w1, w2, w3),
            vertices: [w1, w2, w3],
        });
    }
    Ok(wrapped)
}

#[cfg(target_arch = "wasm32")]
mod wasm_api {
    use std::io::Cursor;

    use wasm_bindgen::prelude::*;
    use wasm_bindgen::JsValue;

    use crate::{Axis, WrapConfig};

    #[wasm_bindgen]
    pub fn wrap_stl_bytes_wasm(
        input: &[u8],
        max_length: f32,
        angle_axis: &str,
        radius_axis: &str,
    ) -> Result<Vec<u8>, JsValue> {
        let angle_axis = Axis::parse(angle_axis)
            .ok_or_else(|| JsValue::from_str("invalid angle-axis: expected x, y, or z"))?;
        let radius_axis = Axis::parse(radius_axis)
            .ok_or_else(|| JsValue::from_str("invalid radius-axis: expected x, y, or z"))?;
        crate::wrap_stl_bytes(
            input,
            WrapConfig {
                max_length,
                angle_axis,
                radius_axis,
                ..WrapConfig::default()
            },
        )
        .map_err(|e| JsValue::from_str(&e.to_string()))
    }

    #[wasm_bindgen]
    pub fn wrap_stl_bytes_wasm_with_progress(
        input: &[u8],
        max_length: f32,
        angle_axis: &str,
        radius_axis: &str,
        origin_x: f32,
        origin_y: f32,
        origin_z: f32,
        on_progress: &js_sys::Function,
    ) -> Result<Vec<u8>, JsValue> {
        let angle_axis = Axis::parse(angle_axis)
            .ok_or_else(|| JsValue::from_str("invalid angle-axis: expected x, y, or z"))?;
        let radius_axis = Axis::parse(radius_axis)
            .ok_or_else(|| JsValue::from_str("invalid radius-axis: expected x, y, or z"))?;
        let config = WrapConfig {
            max_length,
            angle_axis,
            radius_axis,
            origin_offset: [origin_x, origin_y, origin_z],
        };

        let mut reader = Cursor::new(input);
        let mut output = Vec::new();
        let mesh = stl_io::read_stl(&mut reader).map_err(|e| JsValue::from_str(&e.to_string()))?;
        let wrapped = crate::wrap_indexed_mesh_with_progress(&mesh, config, |done, total| {
            let _ = on_progress.call2(
                &JsValue::NULL,
                &JsValue::from_f64(done as f64),
                &JsValue::from_f64(total as f64),
            );
        })
        .map_err(|e| JsValue::from_str(&e.to_string()))?;
        stl_io::write_stl(&mut output, wrapped.iter())
            .map_err(|e| JsValue::from_str(&e.to_string()))?;
        Ok(output)
    }
}

fn side_length(v1: Vertex, v2: Vertex) -> f32 {
    let dx = v1[0] - v2[0];
    let dy = v1[1] - v2[1];
    let dz = v1[2] - v2[2];
    (dx * dx + dy * dy + dz * dz).sqrt()
}

fn midpoint(v1: Vertex, v2: Vertex) -> Vertex {
    Vertex::new([
        (v1[0] + v2[0]) / 2.0,
        (v1[1] + v2[1]) / 2.0,
        (v1[2] + v2[2]) / 2.0,
    ])
}

fn all_sides_too_long(t: &Triangle, max_length: f32) -> bool {
    side_length(t.vertices[0], t.vertices[1]) > max_length
        && side_length(t.vertices[1], t.vertices[2]) > max_length
        && side_length(t.vertices[2], t.vertices[0]) > max_length
}

fn subdivide(t: Triangle, state: &WrapState, triangles: &mut Vec<Triangle>) {
    // In order to make sure we don't produce non-manifold outputs, we need to
    // make sure we only split up edges that are too long; if we split up any
    // edge that is *not* too long, then the triangle on the other side of that
    // edge might not end up splitting the edge. At that point we've split the
    // edge on one side but not on the other, leaving 3 vertices that don't have
    // a face connecting them (albeit these vertices are in a straight line! But
    // it still counts as non-manifold).
    // The easy solution is to skip the "if allsidestoolong(&t) { ... }" part
    // and always run the "else { ... }" block instead. The problem with this
    // is that it tends to produce an enormous number of very long and thin
    // triangles, which results in huge output files. It's better if we notice
    // (the extremely common case) when *all* sides of a triangle need to be
    // split up, and split them all up in one go.
    if all_sides_too_long(&t, state.max_length) {
        let v1 = t.vertices[0];
        let v2 = t.vertices[1];
        let v3 = t.vertices[2];

        let v12 = midpoint(v1, v2);
        let v23 = midpoint(v2, v3);
        let v31 = midpoint(v3, v1);

        let t1 = Triangle {
            normal: t.normal,
            vertices: [v1, v12, v31],
        };
        let t2 = Triangle {
            normal: t.normal,
            vertices: [v2, v23, v12],
        };
        let t3 = Triangle {
            normal: t.normal,
            vertices: [v3, v31, v23],
        };
        let t4 = Triangle {
            normal: t.normal,
            vertices: [v12, v23, v31],
        };

        subdivide(t1, state, triangles);
        subdivide(t2, state, triangles);
        subdivide(t3, state, triangles);
        subdivide(t4, state, triangles);
        return;
    }

    for i in 0..=2 {
        let v1 = t.vertices[i];
        let v2 = t.vertices[(i + 1) % 3];
        let v3 = t.vertices[(i + 2) % 3];
        if side_length(v1, v2) <= state.max_length {
            continue;
        }

        let vmid = midpoint(v1, v2);
        // vertices are in anti-clockwise order
        let t1 = Triangle {
            normal: t.normal,
            vertices: [v1, vmid, v3],
        };
        let t2 = Triangle {
            normal: t.normal,
            vertices: [v2, v3, vmid],
        };
        subdivide(t1, state, triangles);
        subdivide(t2, state, triangles);
        return;
    }

    triangles.push(t);
}

fn tri_normal(v1: Vertex, v2: Vertex, v3: Vertex) -> Normal {
    // https://math.stackexchange.com/a/305914
    // return the normal vector of a triangle with the given 3 vertices
    let v = [v2[0] - v1[0], v2[1] - v1[1], v2[2] - v1[2]];
    let w = [v3[0] - v1[0], v3[1] - v1[1], v3[2] - v1[2]];

    let nx = (v[1] * w[2]) - (v[2] * w[1]);
    let ny = (v[2] * w[0]) - (v[0] * w[2]);
    let nz = (v[0] * w[1]) - (v[1] * w[0]);
    let len = (nx * nx + ny * ny + nz * nz).sqrt();

    if len <= f32::EPSILON {
        return Normal::new([0.0, 0.0, 0.0]);
    }
    Normal::new([nx / len, ny / len, nz / len])
}

fn permutation_is_odd(a0: Axis, a1: Axis, a2: Axis) -> bool {
    let p = [a0.index(), a1.index(), a2.index()];
    let mut inversions = 0;
    for i in 0..3 {
        for j in (i + 1)..3 {
            if p[i] > p[j] {
                inversions += 1;
            }
        }
    }
    inversions % 2 == 1
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_triangle(a: [f32; 3], b: [f32; 3], c: [f32; 3]) -> Triangle {
        Triangle {
            normal: Normal::new([0.0, 0.0, 1.0]),
            vertices: [Vertex::new(a), Vertex::new(b), Vertex::new(c)],
        }
    }

    #[test]
    fn wraps_x_range_over_full_turn() {
        let tris = [make_triangle([0.0, 2.0, 0.0], [10.0, 2.0, 0.0], [5.0, 2.0, 1.0])];
        let wrapped = wrap_triangles(&tris, 100.0).unwrap();
        // At x=min and x=max, angle maps to 0 and 2*pi.
        assert!((wrapped[0].vertices[0][1]).abs() < 1e-4);
        assert!((wrapped[0].vertices[1][1]).abs() < 1e-4);
    }

    #[test]
    fn subdivision_respects_max_length() {
        let tris = [make_triangle([0.0, 2.0, 0.0], [8.0, 2.0, 0.0], [0.0, 2.0, 8.0])];
        let state = WrapState::from_triangles(
            &tris,
            WrapConfig {
                max_length: 1.0,
                ..WrapConfig::default()
            },
        )
        .unwrap();
        let mut subdivided = Vec::new();
        subdivide(tris[0].clone(), &state, &mut subdivided);
        assert!(!subdivided.is_empty());
        for t in subdivided {
            let a = side_length(t.vertices[0], t.vertices[1]);
            let b = side_length(t.vertices[1], t.vertices[2]);
            let c = side_length(t.vertices[2], t.vertices[0]);
            assert!(a <= 1.0 + 1e-4);
            assert!(b <= 1.0 + 1e-4);
            assert!(c <= 1.0 + 1e-4);
        }
    }

    #[test]
    fn degenerate_triangle_normal_is_zero() {
        let n = tri_normal(
            Vertex::new([1.0, 1.0, 1.0]),
            Vertex::new([1.0, 1.0, 1.0]),
            Vertex::new([1.0, 1.0, 1.0]),
        );
        assert_eq!(n, Normal::new([0.0, 0.0, 0.0]));
    }

    #[test]
    fn rejects_invalid_max_length() {
        let tris = [make_triangle([0.0, 1.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 1.0])];
        let err = wrap_triangles(&tris, 0.0).unwrap_err();
        assert!(matches!(err, WrapError::InvalidMaxLength(0.0)));
    }

    #[test]
    fn supports_axis_selection() {
        let tris = [make_triangle([2.0, 0.0, 5.0], [2.0, 10.0, 5.0], [2.0, 5.0, 7.0])];
        let wrapped = wrap_triangles_with_config(
            &tris,
            WrapConfig {
                max_length: 100.0,
                angle_axis: Axis::Y,
                radius_axis: Axis::Z,
                ..WrapConfig::default()
            },
        )
        .unwrap();
        // z is radius, so output radius in XY plane should be about 5 for first vertex
        let r = (wrapped[0].vertices[0][0] * wrapped[0].vertices[0][0]
            + wrapped[0].vertices[0][1] * wrapped[0].vertices[0][1])
            .sqrt();
        assert!((r - 5.0).abs() < 1e-4);
        // x is the leftover axis and should become height unchanged
        assert!((wrapped[0].vertices[0][2] - 2.0).abs() < 1e-4);
    }

    #[test]
    fn rejects_duplicate_axis_selection() {
        let tris = [make_triangle([0.0, 1.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 1.0])];
        let err = wrap_triangles_with_config(
            &tris,
            WrapConfig {
                max_length: 1.0,
                angle_axis: Axis::X,
                radius_axis: Axis::X,
                ..WrapConfig::default()
            },
        )
        .unwrap_err();
        assert!(matches!(err, WrapError::DuplicateAxes { .. }));
    }
}
