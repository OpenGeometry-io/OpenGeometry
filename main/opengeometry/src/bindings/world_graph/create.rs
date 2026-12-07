use super::{check_options, created, serialise, OGWorldGraph};
use crate::bindings::{errors, params, tessellator::field};
use crate::world_graph::{CreateOptions, CreatingOperation, ErrorCode, GraphError, Primitive};
use js_sys::Object;
use wasm_bindgen::prelude::wasm_bindgen;
use wasm_bindgen::JsValue;

#[wasm_bindgen]
impl OGWorldGraph {
    #[wasm_bindgen(js_name = createPrimitive)]
    pub fn create_primitive(
        &mut self,
        primitive_json: &str,
        options_json: &str,
    ) -> Result<String, JsValue> {
        let primitive: Primitive = params::parse(primitive_json).map_err(errors::json)?;
        let options: CreateOptions = params::parse(options_json).map_err(errors::json)?;
        check_options(&options).map_err(errors::json)?;
        if matches!(primitive, Primitive::Polyline { .. }) {
            return Err(errors::json(GraphError::code(
                ErrorCode::InvalidParameter,
                "polyline points must use createPolyline",
            )));
        }
        created(
            self.inner
                .create_primitive(primitive, options)
                .map_err(errors::json)?,
        )
    }

    #[wasm_bindgen(js_name = createPolyline)]
    pub fn create_polyline(
        &mut self,
        points: &[f64],
        closed: bool,
        options_json: &str,
    ) -> Result<String, JsValue> {
        let options: CreateOptions = params::parse(options_json).map_err(errors::json)?;
        check_options(&options).map_err(errors::json)?;
        let points = params::points(points).map_err(errors::json)?;
        created(
            self.inner
                .create_primitive(Primitive::Polyline { points, closed }, options)
                .map_err(errors::json)?,
        )
    }

    #[wasm_bindgen(js_name = createOperation)]
    pub fn create_operation(
        &mut self,
        operation_json: &str,
        options_json: &str,
    ) -> Result<String, JsValue> {
        let (operation, options) = operation_request(operation_json, options_json)?;
        created(
            self.inner
                .create_operation(operation, options)
                .map_err(errors::json)?,
        )
    }

    #[wasm_bindgen(js_name = createOperationWithExtrusionReceipt)]
    pub fn create_operation_with_extrusion_receipt(
        &mut self,
        operation_json: &str,
        options_json: &str,
    ) -> Result<JsValue, JsValue> {
        let (operation, options) = operation_request(operation_json, options_json)?;
        let (og_id, changes, receipt) = self
            .inner
            .create_operation_with_extrusion_receipt(operation, options)
            .map_err(errors::json)?;
        let json =
            serialise(&serde_json::json!({"ogId": og_id, "changes": changes, "receipt": receipt}))?;
        let packet = Object::new();
        field(&packet, "graphScope", &self.extrusion_receipt_scope())?;
        field(&packet, "json", &JsValue::from_str(&json))?;
        Ok(packet.into())
    }

    #[wasm_bindgen(js_name = extrusionReceiptScope)]
    pub fn extrusion_receipt_scope(&self) -> JsValue {
        self.extrusion_receipt_scope
            .borrow_mut()
            .get_or_insert_with(Object::new)
            .clone()
            .into()
    }

    #[wasm_bindgen(js_name = createSystemAssembly)]
    pub fn create_system_assembly(&mut self, options_json: &str) -> Result<String, JsValue> {
        let options: CreateOptions = params::parse(options_json).map_err(errors::json)?;
        check_options(&options).map_err(errors::json)?;
        created(
            self.inner
                .create_system_assembly(options)
                .map_err(errors::json)?,
        )
    }
}

fn operation_request(
    operation_json: &str,
    options_json: &str,
) -> Result<(CreatingOperation, CreateOptions), JsValue> {
    let operation: CreatingOperation = params::parse(operation_json).map_err(errors::json)?;
    let options: CreateOptions = params::parse(options_json).map_err(errors::json)?;
    check_options(&options).map_err(errors::json)?;
    if matches!(&operation, CreatingOperation::Extrude { holes, .. } if holes.len() > 1_000) {
        return Err(errors::json(GraphError::code(
            ErrorCode::LimitExceeded,
            "profile hole limit",
        )));
    }
    Ok((operation, options))
}
