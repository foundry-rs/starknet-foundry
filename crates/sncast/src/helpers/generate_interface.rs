use std::io::Write;

use anyhow::Result;
use starknet_rust::core::types::contract::AbiEntry;

pub fn render_interface(writer: &mut impl Write, abi: &[AbiEntry]) -> Result<()> {
    Ok(())
}
