//! The HTTP view of a recorder whose application runs in Renode.

use std::time::Duration;

use plaud_firmware::{Recorder, Screen};
use serde_json::{json, Value};

pub(crate) fn millis(time: Duration) -> u64 {
    time.as_millis() as u64
}

pub(crate) fn status(recorder: &Recorder) -> Value {
    let screen = recorder.screen();
    json!({
        "backend": "firmware",
        "running": recorder.running(),
        "timeMs": millis(recorder.time()),
        "advertising": recorder.advertisement().is_some(),
        "connection": if recorder.connected() { "connected" } else { "none" },
        "battery": { "level": recorder.battery(), "charging": recorder.charging() },
        "display": {
            "awake": screen.as_ref().is_some_and(|screen| screen.visible),
            "brightness": screen.as_ref().map_or(0, |screen| screen.brightness),
        },
        "hapticCount": recorder.vibrations(),
        "log": recorder.log(),
    })
}

pub(crate) fn execute(
    recorder: &mut Recorder,
    method: &str,
    params: &Value,
) -> Result<Value, String> {
    let field = match method {
        "press_record" | "press_highlight" | "wake_display" | "drop_link" => None,
        "set_battery" => Some("level"),
        "set_charging" => Some("on"),
        _ => return Err("the firmware board has no such control".into()),
    };
    let params = params.as_object().ok_or("params must be an object")?;
    if let Some(name) = params.keys().find(|name| Some(name.as_str()) != field) {
        return Err(format!("unknown parameter {name}"));
    }
    let value = field.and_then(|field| params.get(field));
    match method {
        "press_record" => recorder.press_record()?,
        "press_highlight" | "wake_display" => recorder.tap_button()?,
        "drop_link" => recorder.disconnect(),
        "set_battery" => {
            let level = value
                .and_then(Value::as_u64)
                .and_then(|level| u8::try_from(level).ok())
                .filter(|level| *level <= 100)
                .ok_or("level must be an integer from 0 to 100")?;
            recorder.set_battery(level)?;
        }
        _ => {
            let on = value
                .and_then(Value::as_bool)
                .ok_or("on must be true or false")?;
            recorder.set_charging(on)?;
        }
    }
    Ok(Value::Null)
}

/// Encodes the picture as a 24-bit Windows bitmap, which every platform reads.
pub(crate) fn bitmap(screen: &Screen) -> Vec<u8> {
    const HEADER: usize = 54;
    let size = HEADER + 3 * Screen::WIDTH * Screen::HEIGHT;
    let mut file = Vec::with_capacity(size);
    file.extend_from_slice(b"BM");
    // The negative height puts the first row at the top. Each row fills whole words.
    for word in [
        size as u32,
        0,
        HEADER as u32,
        40,
        Screen::WIDTH as u32,
        (Screen::HEIGHT as u32).wrapping_neg(),
        24 << 16 | 1,
        0,
        0,
        0,
        0,
        0,
        0,
    ] {
        file.extend_from_slice(&word.to_le_bytes());
    }
    for pixel in &screen.pixels {
        let channel = |shift: u16, bits: u32| {
            let limit = (1u32 << bits) - 1;
            ((u32::from(pixel >> shift) & limit) * 255 / limit) as u8
        };
        file.extend_from_slice(&[channel(0, 5), channel(5, 6), channel(11, 5)]);
    }
    file
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bitmap_starts_with_the_top_left_pixel() {
        let mut pixels = vec![0; Screen::WIDTH * Screen::HEIGHT];
        pixels[0] = 0xf800;
        pixels[1] = 0x07e0;
        pixels[2] = 0x001f;
        let file = bitmap(&Screen {
            visible: true,
            brightness: 100,
            pixels,
        });
        assert_eq!(file.len(), 54 + 3 * 120 * 240);
        assert_eq!(file[2..6], (file.len() as u32).to_le_bytes());
        assert_eq!(file[54..63], [0, 0, 255, 0, 255, 0, 255, 0, 0]);
        assert_eq!(file[18..26], [120, 0, 0, 0, 0x10, 0xff, 0xff, 0xff]);
    }
}
