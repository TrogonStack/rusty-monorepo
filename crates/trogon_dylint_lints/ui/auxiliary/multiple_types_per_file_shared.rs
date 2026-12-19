pub struct LineId(pub u64);
pub struct LineItem(pub LineId);

#[expect(multiple_types_per_file, reason = "both module loads must honor this exception")]
pub struct LineBuilder;
