//! [`DbText`] — any value with a text form, as a TEXT column.

use std::error::Error;
use std::fmt::{self, Display};
use std::ops::Deref;
use std::str::FromStr;

use sqlx::encode::IsNull;
use sqlx::error::BoxDynError;
use sqlx::sqlite::{SqliteArgumentValue, SqliteTypeInfo, SqliteValueRef};
use sqlx::{Decode, Encode, Sqlite, Type};

/// A value stored as the text it displays as and read back by parsing
/// it: a name, a branch, a state. A model's field is `DbText<RepoName>`,
/// not `String`, so what comes out of the database is the checked type
/// and a row that doesn't parse is an error where it is read.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DbText<T>(T);

impl<T> DbText<T> {
    pub fn into_inner(self) -> T {
        self.0
    }
}

impl<T> From<T> for DbText<T> {
    fn from(value: T) -> Self {
        Self(value)
    }
}

impl<T> Deref for DbText<T> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<T: Display> Display for DbText<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl<T> Type<Sqlite> for DbText<T> {
    fn type_info() -> SqliteTypeInfo {
        <String as Type<Sqlite>>::type_info()
    }
}

impl<'q, T: Display> Encode<'q, Sqlite> for DbText<T> {
    fn encode_by_ref(
        &self,
        args: &mut Vec<SqliteArgumentValue<'q>>,
    ) -> Result<IsNull, BoxDynError> {
        args.push(SqliteArgumentValue::Text(self.0.to_string().into()));
        Ok(IsNull::No)
    }
}

impl<'r, T> Decode<'r, Sqlite> for DbText<T>
where
    T: FromStr,
    T::Err: Error + Send + Sync + 'static,
{
    fn decode(value: SqliteValueRef<'r>) -> Result<Self, BoxDynError> {
        let text = <&str as Decode<Sqlite>>::decode(value)?;
        Ok(Self(text.parse()?))
    }
}
