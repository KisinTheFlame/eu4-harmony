//! Scripted names arrive as game text from GUI definitions and as Unicode
//! strings from callers. Preserve the original bytes across both lookup and click.

use crate::{Fail, GResult, Status};
use eu4_harmony_core_native::game_text;
use std::{borrow::Cow, fmt};

/// Maximum length in game text bytes, excluding the terminating NUL.
pub const MAX_SCRIPTED_NAME_LEN: usize = 256;

/// Explicit capacity error when a variable-length value or collection exceeds
/// its fixed upper bound.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CapacityError {
    pub limit: usize,
    pub requested: usize,
}

impl fmt::Display for CapacityError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "requested {} exceeds capacity limit {}", self.requested, self.limit)
    }
}

impl std::error::Error for CapacityError {}

impl From<CapacityError> for Fail {
    fn from(error: CapacityError) -> Self {
        Self { status: Status::InvalidArgument, message: error.to_string() }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScriptedNameError {
    Empty,
    TooLong(CapacityError),
    InteriorNul,
}

impl fmt::Display for ScriptedNameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => f.write_str("scripted name is empty"),
            Self::TooLong(error) => write!(f, "scripted name exceeds the byte limit ({error})"),
            Self::InteriorNul => f.write_str("scripted name contains an interior NUL"),
        }
    }
}

impl std::error::Error for ScriptedNameError {}

impl From<ScriptedNameError> for Fail {
    fn from(error: ScriptedNameError) -> Self {
        Self { status: Status::InvalidArgument, message: error.to_string() }
    }
}

fn check_bytes(bytes: &[u8]) -> Result<(), ScriptedNameError> {
    if bytes.len() > MAX_SCRIPTED_NAME_LEN {
        return Err(ScriptedNameError::TooLong(CapacityError { limit: MAX_SCRIPTED_NAME_LEN, requested: bytes.len() }));
    }
    if bytes.contains(&0) {
        return Err(ScriptedNameError::InteriorNul);
    }
    Ok(())
}

pub(crate) fn validate_scripted_name_bytes(bytes: &[u8]) -> GResult<()> {
    Ok(check_bytes(bytes)?)
}

#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ScriptedControlName(Box<[u8]>);

impl ScriptedControlName {
    pub fn try_from_bytes(bytes: impl AsRef<[u8]>) -> Result<Self, ScriptedNameError> {
        let bytes = bytes.as_ref();
        check_bytes(bytes)?;
        Ok(Self(bytes.into()))
    }
    pub fn try_from_str(s: &str) -> Result<Self, ScriptedNameError> {
        let bytes = s.as_scripted_name();
        check_bytes(&bytes)?;
        Ok(bytes.into_owned().into())
    }
    // Live controls can report an empty name for an absent binding.
    // A command or demand must identify an actual definition.
    pub(crate) fn check_payload(&self) -> Result<(), ScriptedNameError> {
        if self.is_empty() {
            return Err(ScriptedNameError::Empty);
        }
        check_bytes(&self.0)
    }
    pub fn validate(&self) -> GResult<()> {
        Ok(self.check_payload()?)
    }
    pub fn checked(self) -> Result<Self, ScriptedNameError> {
        check_bytes(&self.0)?;
        Ok(self)
    }

    pub fn from_game_text(bytes: Vec<u8>) -> Self {
        Self(bytes.into_boxed_slice())
    }
    pub fn from_utf8_str(s: &str) -> Self {
        game_text::from_str(s).into()
    }
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }
    pub fn byte_len(&self) -> usize {
        self.0.len()
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub fn into_bytes(self) -> Vec<u8> {
        self.0.into_vec()
    }
    pub fn into_boxed_bytes(self) -> Box<[u8]> {
        self.0
    }
}

impl AsRef<[u8]> for ScriptedControlName {
    fn as_ref(&self) -> &[u8] {
        self.as_bytes()
    }
}

impl From<Vec<u8>> for ScriptedControlName {
    fn from(bytes: Vec<u8>) -> Self {
        Self::from_game_text(bytes)
    }
}

impl From<String> for ScriptedControlName {
    fn from(s: String) -> Self {
        if s.is_ascii() {
            s.into_bytes().into()
        } else {
            Self::from_utf8_str(&s)
        }
    }
}

impl<T: AsScriptedName + ?Sized> From<&T> for ScriptedControlName {
    fn from(name: &T) -> Self {
        name.as_scripted_name().into_owned().into()
    }
}

/// Borrow game text unchanged. Encode Unicode strings only when non-ASCII.
pub trait AsScriptedName {
    fn as_scripted_name(&self) -> Cow<'_, [u8]>;
}

impl<T: AsScriptedName + ?Sized> AsScriptedName for &T {
    fn as_scripted_name(&self) -> Cow<'_, [u8]> {
        (**self).as_scripted_name()
    }
}

impl AsScriptedName for ScriptedControlName {
    fn as_scripted_name(&self) -> Cow<'_, [u8]> {
        Cow::Borrowed(self.as_bytes())
    }
}

impl AsScriptedName for str {
    fn as_scripted_name(&self) -> Cow<'_, [u8]> {
        if self.is_ascii() {
            Cow::Borrowed(self.as_bytes())
        } else {
            Cow::Owned(game_text::from_str(self))
        }
    }
}

impl AsScriptedName for String {
    fn as_scripted_name(&self) -> Cow<'_, [u8]> {
        self.as_str().as_scripted_name()
    }
}

impl AsScriptedName for [u8] {
    fn as_scripted_name(&self) -> Cow<'_, [u8]> {
        Cow::Borrowed(self)
    }
}

impl<const N: usize> AsScriptedName for [u8; N] {
    fn as_scripted_name(&self) -> Cow<'_, [u8]> {
        Cow::Borrowed(self)
    }
}

impl AsScriptedName for Vec<u8> {
    fn as_scripted_name(&self) -> Cow<'_, [u8]> {
        Cow::Borrowed(self)
    }
}

impl fmt::Display for ScriptedControlName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&game_text::to_utf8(&self.0))
    }
}

impl From<Box<[u8]>> for ScriptedControlName {
    fn from(bytes: Box<[u8]>) -> Self {
        Self(bytes)
    }
}

impl AsScriptedName for Box<[u8]> {
    fn as_scripted_name(&self) -> Cow<'_, [u8]> {
        Cow::Borrowed(self)
    }
}
