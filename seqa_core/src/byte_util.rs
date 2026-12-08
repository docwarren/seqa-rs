use crate::api::parsing_error::ParsingError;

pub fn read_slice(bytes: &[u8], begin: usize, length: usize) -> Result<&[u8], ParsingError> {
    let end = begin
        .checked_add(length)
        .ok_or(ParsingError::InsufficientBytes)?;
    bytes.get(begin..end).ok_or(ParsingError::InsufficientBytes)
}

pub fn read_i32(bytes: &[u8], offset: usize) -> Result<i32, ParsingError> {
    let slice = read_slice(bytes, offset, 4)?;
    Ok(i32::from_le_bytes(slice.try_into()?))
}

pub fn read_u16(bytes: &[u8], offset: usize) -> Result<u16, ParsingError> {
    let slice = read_slice(bytes, offset, 2)?;
    Ok(u16::from_le_bytes(slice.try_into()?))
}

pub fn read_u32(bytes: &[u8], offset: usize) -> Result<u32, ParsingError> {
    let slice = read_slice(bytes, offset, 4)?;
    Ok(u32::from_le_bytes(slice.try_into()?))
}

pub fn read_f32(bytes: &[u8], offset: usize) -> Result<f32, ParsingError> {
    let slice = read_slice(bytes, offset, 4)?;
    Ok(f32::from_le_bytes(slice.try_into()?))
}

pub fn read_u64(bytes: &[u8], offset: usize) -> Result<u64, ParsingError> {
    let slice = read_slice(bytes, offset, 8)?;
    Ok(u64::from_le_bytes(slice.try_into()?))
}
