//! Form fields on the wire: a field ID as its string, and a field value as `{ "type": …, "value": … }`.

use serde::{Deserializer, Serializer};

use super::parse;

/// A [`FieldId`](laminapdf_model::FieldId) written as its string form (`"f12.0"`); it is read
/// by [`SetFieldValue`](crate::SetFieldValue)'s own reader.
pub(crate) mod field_id {
    use laminapdf_model::FieldId;

    use super::{Deserializer, Serializer};

    pub(crate) fn serialize<S: Serializer>(id: &FieldId, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(id)
    }

    pub(crate) fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<FieldId, D::Error> {
        super::parse(d)
    }
}

/// A list of [`FieldId`](laminapdf_model::FieldId)s as their strings.
pub(crate) mod field_ids {
    use laminapdf_model::FieldId;
    use serde::{Deserialize, Serializer, de};

    use super::Deserializer;

    pub(crate) fn serialize<S: Serializer>(ids: &[FieldId], s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(ids.iter().map(ToString::to_string))
    }

    pub(crate) fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<FieldId>, D::Error> {
        Vec::<String>::deserialize(d)?
            .into_iter()
            .map(|s| s.parse().map_err(de::Error::custom))
            .collect()
    }
}

/// A [`FieldValue`](laminapdf_model::FieldValue) as `{ "type": "text", "value": "…" }`,
/// `{ "type": "button", "value": "Yes" }` (`null` for off), `{ "type": "choice", "value":
/// ["…"] }` or `{ "type": "clear" }`.
pub(crate) mod field_value {
    use laminapdf_model::FieldValue as Value;
    use serde::{Deserialize, Serialize};

    use super::Serializer;

    /// The wire form, under the name TypeScript gives it. [`SetFieldValue`](crate::SetFieldValue)
    /// reads it with its own reader, through one `serde_json::Value`; the values of
    /// [`CreateField`](crate::CreateField) are read by serde.
    #[derive(Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    #[serde(tag = "type", content = "value", rename_all = "camelCase")]
    #[cfg_attr(feature = "tsify", derive(tsify::Tsify))]
    pub(crate) enum FieldValue {
        Text(String),
        // An off button is `null` on the wire.
        Button(#[cfg_attr(feature = "tsify", tsify(type = "string | null"))] Option<String>),
        Choice(Vec<String>),
        Clear,
    }

    pub(crate) fn serialize<S: Serializer>(value: &Value, s: S) -> Result<S::Ok, S::Error> {
        match value {
            Value::Text(t) => FieldValue::Text(t.clone()),
            Value::Button(b) => FieldValue::Button(b.clone()),
            Value::Choice(c) => FieldValue::Choice(c.clone()),
            Value::Clear => FieldValue::Clear,
            // A later kind of value has no wire form yet: refuse rather than write another value.
            _ => return Err(serde::ser::Error::custom("this kind of field value has no wire form")),
        }
        .serialize(s)
    }

    fn from_wire(value: FieldValue) -> Value {
        match value {
            FieldValue::Text(t) => Value::Text(t),
            FieldValue::Button(b) => Value::Button(b),
            FieldValue::Choice(c) => Value::Choice(c),
            FieldValue::Clear => Value::Clear,
        }
    }

    /// `Option<Option<FieldValue>>`: absent leaves the entry, `null` removes it, a value sets it.
    pub(crate) mod double {
        use laminapdf_model::FieldValue as Value;

        use super::super::{Deserializer, Serializer};

        #[expect(
            clippy::ref_option,
            clippy::option_option,
            reason = "serde's `with` passes the field by reference; absent, null and a value are three cases"
        )]
        pub(crate) fn serialize<S: Serializer>(value: &Option<Option<Value>>, s: S) -> Result<S::Ok, S::Error> {
            match value {
                Some(Some(v)) => super::serialize(v, s),
                Some(None) | None => s.serialize_none(),
            }
        }

        #[expect(clippy::option_option, reason = "absent, null and a value are three cases")]
        pub(crate) fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Option<Value>>, D::Error> {
            use serde::Deserialize;
            Ok(Some(Option::<super::FieldValue>::deserialize(d)?.map(super::from_wire)))
        }
    }

    /// An optional value, absent for none.
    pub(crate) mod opt {
        use laminapdf_model::FieldValue as Value;

        use super::super::{Deserializer, Serializer};

        #[expect(clippy::ref_option, reason = "serde's `with` passes the field by reference")]
        pub(crate) fn serialize<S: Serializer>(value: &Option<Value>, s: S) -> Result<S::Ok, S::Error> {
            match value {
                Some(v) => super::serialize(v, s),
                None => s.serialize_none(),
            }
        }

        pub(crate) fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Value>, D::Error> {
            use serde::Deserialize;
            Ok(Option::<super::FieldValue>::deserialize(d)?.map(super::from_wire))
        }
    }
}
