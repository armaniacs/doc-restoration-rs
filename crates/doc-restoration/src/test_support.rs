//! Shared test-only builders used by unit tests and integration tests.
//! Included by `lib.rs` under `cfg(test)` and via `#[path]` in integration tests.

pub mod onnx_builder {
    fn push_varint(buf: &mut Vec<u8>, mut value: u64) {
        while value >= 0x80 {
            buf.push((value as u8 & 0x7f) | 0x80);
            value >>= 7;
        }
        buf.push(value as u8);
    }

    fn push_tag(buf: &mut Vec<u8>, field: u64, wire: u64) {
        push_varint(buf, (field << 3) | wire);
    }

    fn push_bytes(buf: &mut Vec<u8>, field: u64, data: &[u8]) {
        push_tag(buf, field, 2);
        push_varint(buf, data.len() as u64);
        buf.extend_from_slice(data);
    }

    fn push_int(buf: &mut Vec<u8>, field: u64, value: i64) {
        push_tag(buf, field, 0);
        push_varint(buf, value as u64);
    }

    fn encode_value_info(name: &str, dims: [i64; 4]) -> Vec<u8> {
        let mut shape = Vec::new();
        for d in dims {
            let mut dim = Vec::new();
            push_int(&mut dim, 1, d);
            push_bytes(&mut shape, 1, &dim);
        }
        let mut tensor_type = Vec::new();
        push_int(&mut tensor_type, 1, 1); // TensorProto.FLOAT
        push_bytes(&mut tensor_type, 2, &shape);
        let mut tp = Vec::new();
        push_bytes(&mut tp, 1, &tensor_type);
        let mut vi = Vec::new();
        push_bytes(&mut vi, 1, name.as_bytes());
        push_bytes(&mut vi, 2, &tp);
        vi
    }

    fn encode_attr_int(name: &str, value: i64) -> Vec<u8> {
        let mut a = Vec::new();
        push_bytes(&mut a, 1, name.as_bytes());
        push_int(&mut a, 3, value);
        push_int(&mut a, 20, 2); // AttributeProto.INT
        a
    }

    fn encode_attr_string(name: &str, value: &str) -> Vec<u8> {
        let mut a = Vec::new();
        push_bytes(&mut a, 1, name.as_bytes());
        push_bytes(&mut a, 4, value.as_bytes()); // AttributeProto.s = field 4
        push_int(&mut a, 20, 3); // AttributeProto.STRING
        a
    }

    fn encode_node(inputs: &[&str], outputs: &[&str], op: &str, attrs: &[Vec<u8>]) -> Vec<u8> {
        let mut n = Vec::new();
        for i in inputs {
            push_bytes(&mut n, 1, i.as_bytes());
        }
        for o in outputs {
            push_bytes(&mut n, 2, o.as_bytes());
        }
        push_bytes(&mut n, 4, op.as_bytes());
        for a in attrs {
            push_bytes(&mut n, 5, a);
        }
        n
    }

    fn wrap_model(graph: Vec<u8>) -> Vec<u8> {
        let mut opset = Vec::new();
        push_bytes(&mut opset, 1, b"");
        push_int(&mut opset, 2, 17);
        let mut model = Vec::new();
        push_int(&mut model, 1, 8); // ir_version = 8
        push_bytes(&mut model, 7, &graph);
        push_bytes(&mut model, 8, &opset);
        model
    }

    /// Minimal valid ONNX opset 17 `Identity` graph mapping `[1, 3, tile, tile]` -> `[1, 3, tile, tile]`.
    pub fn build_identity_1x_onnx(tile: usize) -> Vec<u8> {
        let t = tile as i64;
        let node = encode_node(&["x"], &["y"], "Identity", &[]);
        let mut graph = Vec::new();
        push_bytes(&mut graph, 1, &node);
        push_bytes(&mut graph, 2, b"identity_1x");
        push_bytes(&mut graph, 11, &encode_value_info("x", [1, 3, t, t]));
        push_bytes(&mut graph, 12, &encode_value_info("y", [1, 3, t, t]));
        wrap_model(graph)
    }

    /// Minimal valid ONNX opset 17 graph mapping `[1, 3, tile, tile]` -> `[1, 3, tile*2, tile*2]`
    /// via `Concat(axis=1)` + `DepthToSpace(blocksize=2, mode="DCR")`.
    pub fn build_upscale_2x_onnx(tile: usize) -> Vec<u8> {
        let t = tile as i64;
        let concat = encode_node(
            &["x", "x", "x", "x"],
            &["c"],
            "Concat",
            &[encode_attr_int("axis", 1)],
        );
        let d2s = encode_node(
            &["c"],
            &["y"],
            "DepthToSpace",
            &[
                encode_attr_int("blocksize", 2),
                encode_attr_string("mode", "DCR"),
            ],
        );
        let mut graph = Vec::new();
        push_bytes(&mut graph, 1, &concat);
        push_bytes(&mut graph, 1, &d2s);
        push_bytes(&mut graph, 2, b"upscale_2x");
        push_bytes(&mut graph, 11, &encode_value_info("x", [1, 3, t, t]));
        push_bytes(
            &mut graph,
            12,
            &encode_value_info("y", [1, 3, t * 2, t * 2]),
        );
        wrap_model(graph)
    }
}
