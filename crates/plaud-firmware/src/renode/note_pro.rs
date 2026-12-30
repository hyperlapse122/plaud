//! V67585 application entry. The OTA does not supply a hardware reset ROM.
//! See docs/renode.md for the evidence behind these package-specific offsets.

use super::{Profile, Runtime};
use crate::{link::Link, OBSERVED_181};
use std::{collections::BTreeSet, fs, path::Path, time::Duration};

const PROFILE: Profile = Profile {
    bytes: OBSERVED_181.0,
    sha256: OBSERVED_181.1,
};
const BOARD: &str = include_str!("note_pro.repl");
const PERIPHERALS: &[&str] = &[
    include_str!("audio.cs"),
    include_str!("counter.cs"),
    include_str!("display.cs"),
    include_str!("dma.cs"),
    include_str!("gpio.cs"),
    include_str!("i2c.cs"),
    include_str!("link.cs"),
    include_str!("power.cs"),
    include_str!("registers.cs"),
    include_str!("storage.cs"),
    include_str!("timer.cs"),
];
/// Our replacement for the mask ROM. `tools/rom.py` builds it from `rom/`.
const ROM: &[u8] = include_bytes!("note_pro.thumb");
const ROM_ADDRESS: u32 = 0x0080_0000;
/// The replacement ROM reads the vector table and both bank headers here.
const BOOT_WORDS: u32 = 0x007f_fff0;
/// The size of the storage, in blocks of 512 bytes.
pub(crate) const CARD_BLOCKS: u64 = 122_142_720;
const COMPILE_TIMEOUT: Duration = Duration::from_secs(60);

/// The application functions that store the serial number and the binding state.
pub(crate) const PROVISIONING: [u32; 2] = [0x0210_f3f9, 0x0210_f707];

/// Components of the first bank, and the header of the second one.
const APPLICATION: usize = 3;
const SPARE_HEADER: usize = 11;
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
        address: source,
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

/// Boots the application of the first bank and connects its board to `link`.
pub(crate) fn boot(path: &Path, card: &Path) -> Result<(Runtime, Link), String> {
    let mut runtime = Runtime::launch(path, &PROFILE)?;
    let data = fs::read(runtime.directory.0.join("firmware.bin")).map_err(|e| e.to_string())?;
    let regions = images(&data)?;
    let vector = vectors(&data, regions[APPLICATION])?;

    let card = std::path::absolute(card)
        .map_err(|error| format!("Could not use the card file. {error}"))?;
    let card = card
        .to_str()
        .filter(|path| !path.contains(['"', '\\']))
        .ok_or("The path of the card file has characters that Renode cannot read.")?;
    runtime.stage("note_pro.cs", merge(PERIPHERALS).as_bytes())?;
    runtime.stage("rom", ROM)?;
    runtime.command_within("include @note_pro.cs", COMPILE_TIMEOUT)?;
    runtime.create_machine(
        &BOARD
            .replace("CARD_PATH", card)
            .replace("CARD_BLOCKS", &CARD_BLOCKS.to_string()),
    )?;

    for region in &regions {
        load(&mut runtime, *region)?;
    }
    // A killed process cannot clean up, so the copy goes away as soon as the board holds it.
    fs::remove_file(runtime.directory.0.join("firmware.bin"))
        .map_err(|error| format!("Could not remove the staged copy. {error}"))?;
    runtime.command(&format!("sysbus LoadBinary @rom {ROM_ADDRESS:#x}"))?;
    let words = [
        vector.address,
        regions[0].address,
        regions[SPARE_HEADER].address,
    ];
    for (word, address) in words.into_iter().zip((BOOT_WORDS..).step_by(4)) {
        runtime.command(&format!("sysbus WriteDoubleWord {address:#x} {word:#x}"))?;
    }

    let listener = Link::listener().map_err(|error| format!("Could not listen. {error}"))?;
    let port = listener
        .local_addr()
        .map_err(|error| error.to_string())?
        .port();
    let mut token = [0; 16];
    getrandom::fill(&mut token).map_err(|error| format!("Could not generate a token. {error}"))?;
    let token: String = token.iter().map(|byte| format!("{byte:02x}")).collect();
    runtime.command(&format!("link Connect {port} \"{token}\""))?;
    let link = Link::accept(&listener, &token)
        .map_err(|error| format!("The board did not connect to this process. {error}"))?;
    // The application probes registers that no peripheral answers, which only warns.
    runtime.command("logLevel 3")?;
    start(&mut runtime)?;
    Ok((runtime, link))
}

fn start(runtime: &mut Runtime) -> Result<(), String> {
    runtime.command(&format!("cpu VectorTableOffset {ROM_ADDRESS:#x}"))?;
    runtime.command("start")?;
    Ok(())
}

pub(crate) fn restart(runtime: &mut Runtime) -> Result<(), String> {
    runtime.command("pause")?;
    runtime.command("machine Reset")?;
    start(runtime)
}

/// Joins C# files into one, because Renode compiles each file on its own.
fn merge(files: &[&str]) -> String {
    let imports: BTreeSet<_> = files
        .iter()
        .flat_map(|file| file.lines())
        .filter(|line| line.starts_with("using "))
        .collect();
    let code = files
        .iter()
        .flat_map(|file| file.lines())
        .filter(|line| !line.starts_with("using "));
    imports
        .into_iter()
        .chain(code)
        .flat_map(|line| [line, "\n"])
        .collect()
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
    fn merged_files_keep_every_line_and_state_each_import_once() {
        let merged = merge(&["using B;\nclass X {}\n", "using A;\nusing B;\nclass Y {}"]);
        assert_eq!(merged, "using A;\nusing B;\nclass X {}\nclass Y {}\n");
    }
}
