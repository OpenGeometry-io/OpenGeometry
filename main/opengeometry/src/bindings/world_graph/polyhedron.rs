use super::{serialise, OGWorldGraph};
use crate::bindings::{errors, params};
use crate::primitives::PolyhedronShape;
use crate::query::{
    height_bounds, plan_outline, planar_volume, polyhedron_faces, section_at_height, Region2,
};
use crate::world_graph::{CreateOptions, ErrorCode, GraphError, Primitive, WorldGraph};
use serde_json::{json, Value};
use wasm_bindgen::prelude::wasm_bindgen;
use wasm_bindgen::JsValue;

struct Plain {
    graph: WorldGraph,
    og_id: String,
}

#[wasm_bindgen]
impl OGWorldGraph {
    #[wasm_bindgen(js_name = polyhedronShape)]
    pub fn polyhedron_shape(&self, og_id: &str) -> Result<String, JsValue> {
        let shape = self.inner.shape(og_id).map_err(errors::json)?;
        serialise(&shape.polyhedron.as_deref())
    }

    #[wasm_bindgen(js_name = sectionAtHeight)]
    pub fn section_at_height(&self, og_id: &str, height: f64) -> Result<String, JsValue> {
        section(&self.inner, og_id, height)
            .map(text)
            .map_err(errors::json)
    }

    #[wasm_bindgen(js_name = planOutline)]
    pub fn plan_outline(&self, og_id: &str) -> Result<String, JsValue> {
        outline(&self.inner, og_id).map(text).map_err(errors::json)
    }

    #[wasm_bindgen(js_name = heightBounds)]
    pub fn height_bounds(&self, og_id: &str) -> Result<String, JsValue> {
        heights(&self.inner, og_id).map(text).map_err(errors::json)
    }

    #[wasm_bindgen(js_name = planarVolume)]
    pub fn planar_volume(&self, og_id: &str) -> Result<f64, JsValue> {
        volume(&self.inner, og_id).map_err(errors::json)
    }

    #[wasm_bindgen(js_name = polyhedronFaces)]
    pub fn polyhedron_faces(&self, og_id: &str) -> Result<String, JsValue> {
        faces(&self.inner, og_id).map(text).map_err(errors::json)
    }

    #[wasm_bindgen(js_name = polyhedronSectionAtHeight)]
    pub fn polyhedron_section_at_height(
        &self,
        shape_json: &str,
        height: f64,
    ) -> Result<String, JsValue> {
        self.plain(shape_json)
            .and_then(|plain| section(&plain.graph, &plain.og_id, height))
            .map(text)
            .map_err(errors::json)
    }

    #[wasm_bindgen(js_name = polyhedronPlanOutline)]
    pub fn polyhedron_plan_outline(&self, shape_json: &str) -> Result<String, JsValue> {
        self.plain(shape_json)
            .and_then(|plain| outline(&plain.graph, &plain.og_id))
            .map(text)
            .map_err(errors::json)
    }

    #[wasm_bindgen(js_name = polyhedronHeightBounds)]
    pub fn polyhedron_height_bounds(&self, shape_json: &str) -> Result<String, JsValue> {
        self.plain(shape_json)
            .and_then(|plain| heights(&plain.graph, &plain.og_id))
            .map(text)
            .map_err(errors::json)
    }

    #[wasm_bindgen(js_name = polyhedronVolume)]
    pub fn polyhedron_volume(&self, shape_json: &str) -> Result<f64, JsValue> {
        self.plain(shape_json)
            .and_then(|plain| volume(&plain.graph, &plain.og_id))
            .map_err(errors::json)
    }

    #[wasm_bindgen(js_name = polyhedronShapeFaces)]
    pub fn polyhedron_shape_faces(&self, shape_json: &str) -> Result<String, JsValue> {
        self.plain(shape_json)
            .and_then(|plain| faces(&plain.graph, &plain.og_id))
            .map(text)
            .map_err(errors::json)
    }
}

impl OGWorldGraph {
    fn plain(&self, shape_json: &str) -> Result<Plain, GraphError> {
        let shape: PolyhedronShape = params::parse(shape_json)?;
        let mut graph = WorldGraph::new(self.inner.accuracy())?;
        let (og_id, _) =
            graph.create_primitive(Primitive::Polyhedron(shape), CreateOptions::default())?;
        Ok(Plain { graph, og_id })
    }
}

fn section(graph: &WorldGraph, og_id: &str, height: f64) -> Result<Value, GraphError> {
    if !height.is_finite() {
        return Err(GraphError::code(
            ErrorCode::InvalidParameter,
            "height must be a finite number",
        ));
    }
    let body = graph.brep(og_id)?;
    Ok(regions(section_at_height(&body, height, body.accuracy)?))
}

fn outline(graph: &WorldGraph, og_id: &str) -> Result<Value, GraphError> {
    let body = graph.brep(og_id)?;
    Ok(regions(plan_outline(&body, body.accuracy)?))
}

fn heights(graph: &WorldGraph, og_id: &str) -> Result<Value, GraphError> {
    let bounds = height_bounds(&*graph.brep(og_id)?)?;
    Ok(json!({"lo": bounds.lo, "hi": bounds.hi}))
}

fn volume(graph: &WorldGraph, og_id: &str) -> Result<f64, GraphError> {
    Ok(planar_volume(&*graph.brep(og_id)?)?)
}

fn faces(graph: &WorldGraph, og_id: &str) -> Result<Value, GraphError> {
    let shape = graph.shape(og_id)?;
    let faces = polyhedron_faces(&shape.brep)?;
    let polyhedron = shape.polyhedron.as_deref().ok_or_else(|| {
        GraphError::code(
            ErrorCode::InvalidOperand,
            "the solid has no polyhedron shape, so its faces have no ids",
        )
    })?;
    let corner_ids = |ring: &Vec<u32>| {
        ring.iter()
            .map(|&corner| polyhedron.corner_ids[corner as usize])
            .collect::<Vec<_>>()
    };
    Ok(faces
        .iter()
        .zip(&polyhedron.face_ids)
        .map(|(face, id)| {
            json!({
                "id": id,
                "normal": face.normal,
                "area": face.area,
                "corners": corner_ids(&face.corners),
                "holes": face.holes.iter().map(corner_ids).collect::<Vec<_>>(),
            })
        })
        .collect())
}

fn regions(mut regions: Vec<Region2>) -> Value {
    for region in &mut regions {
        region.outer.reverse();
        region.holes.iter_mut().for_each(|hole| hole.reverse());
    }
    regions
        .iter()
        .map(|region| json!({"outer": region.outer, "holes": region.holes}))
        .collect()
}

fn text(value: Value) -> String {
    value.to_string()
}
