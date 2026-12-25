use crate::abi_types::abi_arg::AbiReturn;

#[repr(C)]
/// C-represented option value
///
/// Value should implement AbiValue
pub enum AbiOption<T> {
    Some(T),
    None,
}

impl<T: AbiReturn> From<Option<T>> for AbiOption<T> {
    fn from(res: Option<T>) -> Self {
        match res {
            Some(v) => AbiOption::Some(v),
            None => AbiOption::None,
        }
    }
}

#[allow(clippy::from_over_into)]
impl<T: AbiReturn> Into<Option<T>> for AbiOption<T> {
    fn into(self) -> Option<T> {
        match self {
            AbiOption::Some(v) => Some(v),
            AbiOption::None => None,
        }
    }
}
