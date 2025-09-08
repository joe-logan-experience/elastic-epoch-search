use tantivy::schema::{
    Schema, SchemaBuilder, TextFieldIndexing, TextOptions, JsonObjectOptions,
    IndexRecordOption, STORED, // STRING is optional; see note below
};

pub fn build_schema() -> Schema {
    let mut builder = SchemaBuilder::new();

    // Shared indexing settings for text and json string values
    let text_indexing = TextFieldIndexing::default()
        .set_tokenizer("default")
        .set_index_option(IndexRecordOption::WithFreqsAndPositions);

    // Use a clone here, then move the original into json_opts below
    let text_opts = TextOptions::default()
        .set_indexing_options(text_indexing.clone())
        .set_stored();

    builder.add_text_field("body", text_opts);

    // JSON field: store + index string values with the same analyzer
    let json_opts = JsonObjectOptions::default()
        .set_stored()
        .set_expand_dots_enabled()
        .set_indexing_options(text_indexing); // moved here
    builder.add_json_field("attrs", json_opts);

    // Numeric timestamp: indexed + stored flags are fine for numeric fields
    builder.add_i64_field("ts", tantivy::schema::INDEXED | STORED);

    // Document id:
    //   - if you only need to retrieve it: store only
    builder.add_text_field("doc_id", TextOptions::default().set_stored());
    //   - if you also want to filter/term-query on it, prefer untokenized:
    // use tantivy::schema::STRING;
    // builder.add_text_field("doc_id", STRING | STORED);

    builder.build()
}
