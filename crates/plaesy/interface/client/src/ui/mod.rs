//! Modul ui (ADR 0011). Tidak tahu fitur apa pun; hanya merender tampilan.

pub mod ai_elements;
pub mod ai_elements_tree;
pub mod citations;
pub mod editor_style;
pub mod palette;
pub mod test_results;

#[cfg(feature = "ui")]
pub mod components;
pub mod flow_view;
pub mod model_picker;
