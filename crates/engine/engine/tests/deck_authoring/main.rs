//! Commands an agent uses to build a deck from a template: one test binary for these modules, so the
//! workspace builds one more test executable, not eight (each links the whole engine).
mod combination_scatter;
mod describe_insert_roundtrip;
mod design_backdrop;
mod drawing_connect_stroke;
mod drawing_delete_any;
mod fit_hints;
mod layout_names;
mod missing_shape_place;
mod plain_text_paragraphs;
mod render_click;
mod table_describe;
mod table_insert_data;
mod text_set_end_props;
mod text_set_keeps_frame;
mod words_keep_their_look;
