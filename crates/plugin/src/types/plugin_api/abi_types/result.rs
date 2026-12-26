use crate::abi_types::abi_arg::AbiReturn;

#[repr(C)]
/// C-represented result value
///
/// Value and Error should implement AbiValue
pub enum AbiResult<T, E> {
    Ok(T),
    Err(E),
}

impl<T: AbiReturn, E: AbiReturn> From<Result<T, E>> for AbiResult<T, E> {
    fn from(res: Result<T, E>) -> Self {
        match res {
            Ok(v) => AbiResult::Ok(v),
            Err(e) => AbiResult::Err(e),
        }
    }
}

#[allow(clippy::from_over_into)]
impl<T: AbiReturn, E: AbiReturn> Into<Result<T, E>> for AbiResult<T, E> {
    fn into(self) -> Result<T, E> {
        match self {
            AbiResult::Ok(v) => Ok(v),
            AbiResult::Err(e) => Err(e),
        }
    }
}
