use super::{serialise, OGWorldGraph};
use crate::bindings::{errors, params};
use crate::primitives::{edit_polyhedron, EditReport, PolyhedronEdit, PolyhedronShape};
use crate::world_graph::{ChangeSet, EditScope, ErrorContext, GraphError};
use serde::Serialize;
use wasm_bindgen::prelude::wasm_bindgen;
use wasm_bindgen::JsValue;

#[derive(Serialize)]
struct Edited<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    changes: Option<ChangeSet>,
    shape: Option<&'a PolyhedronShape>,
    report: EditReport,
}

#[wasm_bindgen]
impl OGWorldGraph {
    #[wasm_bindgen(js_name = editPolyhedron)]
    pub fn edit_polyhedron(
        &mut self,
        og_id: &str,
        edit_json: &str,
        scope_json: &str,
    ) -> Result<String, JsValue> {
        params::id(og_id).map_err(errors::json)?;
        let edit: PolyhedronEdit = params::parse(edit_json).map_err(errors::json)?;
        let scope: EditScope = params::parse(scope_json).map_err(errors::json)?;
        let (changes, report) = self
            .inner
            .edit_polyhedron(og_id, &edit, scope)
            .map_err(errors::json)?;
        let shape = self.inner.shape(og_id).map_err(errors::json)?;
        serialise(&Edited {
            changes: Some(changes),
            shape: shape.polyhedron.as_deref(),
            report,
        })
    }

    #[wasm_bindgen(js_name = editPolyhedronShape)]
    pub fn edit_polyhedron_shape(
        &self,
        shape_json: &str,
        edit_json: &str,
    ) -> Result<String, JsValue> {
        let shape: PolyhedronShape = params::parse(shape_json).map_err(errors::json)?;
        let edit: PolyhedronEdit = params::parse(edit_json).map_err(errors::json)?;
        let (shape, report) =
            edit_polyhedron(&shape, &edit, self.inner.accuracy()).map_err(|error| {
                errors::json(GraphError::of_polyhedron(error).in_context(ErrorContext::Rebuild))
            })?;
        serialise(&Edited {
            changes: None,
            shape: Some(&shape),
            report,
        })
    }
}
