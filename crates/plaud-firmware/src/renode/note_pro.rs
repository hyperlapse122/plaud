//! V67585 application entry. The OTA does not supply a hardware reset ROM.
//! See docs/renode.md for the evidence behind these package-specific offsets.

use super::{Profile, Runtime};
use crate::OBSERVED_181;
use std::{fs, path::Path};

const PROFILE: Profile = Profile {
    bytes: OBSERVED_181.0,
    sha256: OBSERVED_181.1,
    board: include_str!("note_pro.repl"),
    #[cfg(test)]
    load_address: 0,
};

const TABLE: usize = 0xa8;
const FIRST_COMPONENT: usize = 0x1a4;
const END_COMPONENTS: usize = 0x613a3c;
const MP_HEADER: usize = 0x200;
const APP_ID: u32 = 0x2793;
const VTOR: u32 = 0x0020_0000;
const VECTOR_BYTES: usize = 0x370;
const DATA_BYTES: usize = 0x2148;
const CODE_BYTES: usize = 0x36fc;

#[derive(Clone, Copy)]
struct Region {
    file: usize,
    address: u32,
    size: usize,
}

fn word(bytes: &[u8], offset: usize) -> Result<u32, String> {
    let value = bytes
        .get(offset..offset + 4)
        .ok_or("Truncated V67585 metadata")?;
    Ok(u32::from_le_bytes(value.try_into().unwrap()))
}

fn images(bytes: &[u8]) -> Result<Vec<Region>, String> {
    if !bytes.starts_with(b"PLAUD.AI") || bytes.len() < END_COMPONENTS {
        return Err("Missing V67585 package header or component data".into());
    }
    let mut offset = FIRST_COMPONENT;
    let mut result = Vec::<Region>::new();
    for row in (TABLE..FIRST_COMPONENT).step_by(12) {
        let address = word(bytes, row)?;
        let length = word(bytes, row + 4)? as usize;
        if length < MP_HEADER + 0x1000 || length > END_COMPONENTS - offset {
            return Err("Invalid V67585 component length".into());
        }
        let file = offset + MP_HEADER;
        let size = length - MP_HEADER;
        if (size - 0x1000) != word(bytes, file + 0x138)? as usize
            || !(0x0200_0000..0x0300_0000).contains(&address)
            || address + size as u32 > 0x0300_0000
            || result.iter().any(|other| {
                address < other.address + other.size as u32 && other.address < address + size as u32
            })
        {
            return Err("Inconsistent V67585 flash layout".into());
        }
        result.push(Region {
            file,
            address,
            size,
        });
        offset += length;
    }
    if offset != END_COMPONENTS {
        return Err("Unexpected V67585 component boundary".into());
    }
    Ok(result)
}

fn vectors(data: &[u8], app: Region) -> Result<Region, String> {
    let tail = VECTOR_BYTES + DATA_BYTES + CODE_BYTES;
    if app.size < tail + 0x1000 {
        return Err("Truncated V67585 application".into());
    }
    let source = app.address + (app.size - tail) as u32;
    let file = app.file + app.size - tail;
    let table = file - 0x50;
    let entry = app.address + 0x1000;
    if word(data, app.file + 0x134)? >> 16 != APP_ID
        || word(data, app.file + 0x158)? != app.address
        || word(data, app.file + 0x14c)? != entry
        || word(data, file)? != 0x0041_8000
        || word(data, file + 4)? != (entry | 1)
        || word(data, table)? != source
        || word(data, table + 4)? != VTOR
        || word(data, table + 8)? as usize != VECTOR_BYTES
        || word(data, table + 16)? != source + VECTOR_BYTES as u32
        || word(data, table + 20)? != 0x0041_8000
        || word(data, table + 24)? as usize != DATA_BYTES
        || word(data, table + 32)? != source + (VECTOR_BYTES + DATA_BYTES) as u32
        || word(data, table + 36)? != 0x0031_4000
        || word(data, table + 40)? as usize != CODE_BYTES
    {
        return Err("Inconsistent V67585 application vectors or startup regions".into());
    }
    Ok(Region {
        file,
        address: VTOR,
        size: VECTOR_BYTES,
    })
}

fn load(runtime: &mut Runtime, region: Region) -> Result<(), String> {
    runtime.command(&format!(
        "sysbus LoadBinary @firmware.bin {:#x} sysbus.cpu {:#x} {:#x}",
        region.address, region.file, region.size
    ))?;
    Ok(())
}

fn read_register(runtime: &mut Runtime, command: &str) -> Result<u32, String> {
    let response = runtime.command(command)?;
    let mut words = response
        .iter()
        .filter_map(|line| u32::from_str_radix(line.trim().strip_prefix("0x")?, 16).ok());
    match (words.next(), words.next()) {
        (Some(value), None) => Ok(value),
        _ => Err(format!("Expected one value from Renode for {command}")),
    }
}

fn read_memory(runtime: &mut Runtime, address: u32) -> Result<u32, String> {
    read_register(runtime, &format!("sysbus ReadDoubleWord {address:#x}"))
}

#[derive(Debug)]
struct Observation {
    entry: u32,
    checkpoint: u32,
    instructions: u32,
    fault: Option<u32>,
}

fn observe(path: &Path, bank: usize) -> Result<Observation, String> {
    let mut runtime = Runtime::prepare(path, &PROFILE)?;
    let data = fs::read(runtime._directory.0.join("firmware.bin")).map_err(|e| e.to_string())?;
    let regions = images(&data)?;
    let app = regions[[3, 14][bank]];
    let vector = vectors(&data, app)?;
    let entry = word(&data, vector.file + 4)?;
    for region in regions {
        load(&mut runtime, region)?;
    }
    // Supply the vector handoff only. The unmodified reset handler copies data
    // and code into SRAM. Nothing in the host implements a ROM function.
    load(&mut runtime, vector)?;
    runtime.command(&format!("cpu VectorTableOffset {VTOR:#x}"))?;
    let sample = 0x0031_4000;
    let expected = word(&data, vector.file + VECTOR_BYTES + DATA_BYTES)?;
    if read_memory(&mut runtime, VTOR + 4)? != entry
        || read_memory(&mut runtime, entry & !1)? != word(&data, app.file + 0x1000)?
        || read_memory(&mut runtime, sample)? == expected
    {
        return Err(
            "The loaded vectors, entry point or initial RAM do not match the startup layout".into(),
        );
    }

    runtime.command("cpu IsHalted true")?;
    runtime.command("emulation RunFor \"0.0001\"")?;
    if read_register(&mut runtime, "cpu ExecutedInstructions")? != 0
        || read_memory(&mut runtime, sample)? == expected
    {
        return Err("The halted CPU control failed before application entry".into());
    }
    runtime.command("cpu IsHalted false")?;
    runtime.command("emulation RunFor \"0.0001\"")?;
    // Renode may spend the first quantum resynchronizing a halted CPU.
    if read_register(&mut runtime, "cpu ExecutedInstructions")? == 0 {
        runtime.command("emulation RunFor \"0.0001\"")?;
    }
    if read_register(&mut runtime, "cpu ExecutedInstructions")? != 10_000 {
        return Err("The CPU did not reach the 100 us startup checkpoint".into());
    }
    let checkpoint = read_register(&mut runtime, "cpu PC")?;
    if !(app.address + 0x1000..app.address + app.size as u32).contains(&checkpoint) {
        return Err(format!(
            "Execution left the application at {checkpoint:#010x} before the first checkpoint"
        ));
    }
    runtime.command("emulation RunFor \"0.00079\"")?;
    if read_memory(&mut runtime, sample)? != expected {
        return Err("Application startup did not populate the executable RAM sample".into());
    }
    let mut messages = runtime.command("emulation RunFor \"0.0001\"")?;
    messages.extend(runtime.command("cpu PC")?);
    let fault = messages.iter().find_map(|line| {
        let (_, address) = line.split_once("Trying to execute code outside RAM or ROM at 0x")?;
        u32::from_str_radix(address.split(',').next()?, 16).ok()
    });
    let instructions = read_register(&mut runtime, "cpu ExecutedInstructions")?;
    Ok(Observation {
        entry,
        checkpoint,
        instructions,
        fault,
    })
}

pub(crate) fn run(path: &Path) -> Result<(), String> {
    eprintln!(
        "Note Pro V67585 application startup, {} bytes, SHA-256 {}",
        PROFILE.bytes, PROFILE.sha256
    );
    for bank in 0..2 {
        let result = observe(path, bank)?;
        eprintln!(
            "Bank {bank}: reset {:#010x}, PC at 100 us {:#010x}, RAM copy observed, {} instructions.",
            result.entry, result.checkpoint, result.instructions
        );
        if let Some(address) = result.fault {
            eprintln!("Bank {bank}: unmapped instruction fetch at {address:#010x}.");
        }
    }
    Err("Note Pro startup incomplete. The on-chip ROM and board peripherals are unavailable. No GATT bridge started.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_short_overlapping_and_out_of_range_components() {
        assert!(images(&[]).is_err());
        let mut bytes = vec![0; END_COMPONENTS];
        bytes[..8].copy_from_slice(b"PLAUD.AI");
        for row in [TABLE, TABLE + 12] {
            bytes[row..row + 4].copy_from_slice(&0x0200_6000u32.to_le_bytes());
            bytes[row + 4..row + 8].copy_from_slice(&0x1200u32.to_le_bytes());
        }
        assert_eq!(
            images(&bytes).err().unwrap(),
            "Inconsistent V67585 flash layout"
        );
        bytes[TABLE..TABLE + 4].copy_from_slice(&0x02ff_f001u32.to_le_bytes());
        assert_eq!(
            images(&bytes).err().unwrap(),
            "Inconsistent V67585 flash layout"
        );
        bytes[TABLE + 4..TABLE + 8].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(
            images(&bytes).err().unwrap(),
            "Invalid V67585 component length"
        );
    }

    #[test]
    #[ignore = "requires Renode and a local PLAUD_NOTE_PRO_FIRMWARE file, see docs/firmware.md"]
    fn v67585_reaches_the_first_unmapped_fetch_in_both_banks() {
        let path = std::env::var_os("PLAUD_NOTE_PRO_FIRMWARE")
            .expect("Set PLAUD_NOTE_PRO_FIRMWARE to an external V67585 OTA. See docs/firmware.md");
        for (bank, entry) in [0x0206_3001, 0x0251_1001].into_iter().enumerate() {
            let result = observe(Path::new(&path), bank).unwrap();
            eprintln!("Bank {bank}: {result:#x?}");
            assert_eq!(result.entry, entry);
            assert_eq!(result.checkpoint, entry + 0x13);
            assert_eq!(result.fault, Some(0x4d438));
            assert_eq!(result.instructions, 89_486);
        }
    }
}
