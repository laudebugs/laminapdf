//! `CreateField`, `DeleteField`, `UpdateFieldDef`, `RenameField`, `MoveWidget`, `AddWidget` and
//! `RemoveWidget` ([E9 plan §2.1]), and `SetFieldBehaviour`, `SetCalculationOrder` and
//! `SetTabOrder` ([E9 plan §2.3]): authoring form fields. The ops are class
//! `Document`; they name the fields they author ([`Op::authored_fields`](crate::Op::authored_fields))
//! and need `/Form /Add` and `/Delete` under a usage-rights signature
//! ([`Op::form_right`](crate::Op::form_right)), so the save planner holds them to field locks
//! and signed signatures (ADR 0007 §13).
//!
//! [E9 plan §2.1]: https://github.com/laudebugs/laminapdf/blob/main/docs/plans/editor/e9-form-authoring.md#21-field-ops

mod behaviour;
mod build;
mod create;
mod delete;
mod draw;
mod edit;
mod form_tree;
mod mentions;
mod names;
mod order;
mod rename;
mod signature;
mod spec;
mod update;
mod widget_ops;

pub use behaviour::{
    CalculateSpec, FormatSpec, FunctionSpec, NegativeSpec, SeparatorSpec, SetFieldBehaviour, SpecialSpec, ValidateSpec,
};
pub use create::CreateField;
pub use delete::DeleteField;
pub(crate) use form_tree::or_sig_flags;
pub use order::{SetCalculationOrder, SetTabOrder, TabOrderSpec};
pub use rename::RenameField;
pub use signature::{LockSpec, SeedValue};
pub(crate) use signature::{has_signature, write_new_lock};
pub use spec::{ButtonAction, FieldOption, FieldSpec, FieldTextStyle, SubmitEncoding, WidgetSpec};
pub use update::UpdateFieldDef;
pub use widget_ops::{AddWidget, MoveWidget, RemoveWidget};
