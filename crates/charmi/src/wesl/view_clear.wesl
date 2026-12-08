import charmi::wesl::charmi::{view, GAP_CELL};

@compute @workgroup_size(1)
fn main(@builtin(global_invocation_id) global_id: vec3<u32>) {
    view.cells[global_id.x] = GAP_CELL;
}
