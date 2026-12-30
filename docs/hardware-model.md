# Note Pro hardware behavior model

`plaud-model` simulates the Plaud Note Pro's display and button feedback for tests. The behavior comes from public Plaud documentation and the model rules below. The model runs Rust code and uses no Plaud firmware images.

## Documented device behavior

- Holding Record starts capture with one vibration or stops it with two. A short press during capture adds a highlight and confirms it with one vibration. Pause and resume are available through the Plaud app. [Start recording](https://support.plaud.ai/hc/en-us/articles/50947244050201-Start-recording)
- Instant View shows a waveform during capture, a blinking white dot when the recording screen dims, a purple marker for a highlight, and an orange pause symbol when paused. It shows a setup QR code before binding and a green lightning bolt for charging after binding. [Instant View display status indicators](https://support.plaud.ai/hc/en-us/articles/50942892063129-Instant-View-display-status-indicators) · [Charge the device](https://support.plaud.ai/hc/en-us/articles/50944474357145-Charge-the-device)
- The display turns off automatically in standby. Plaud's component guide lists the display and Record button without a separate status LED. The model's `indicator` names display cues. [Can I power off my Plaud device?](https://support.plaud.ai/hc/en-us/articles/50153458289177-Can-I-power-off-my-Plaud-device) · [Main Components](https://support.plaud.ai/hc/en-us/articles/50942826721689-Main-Components)
- Plaud documents the port as charging-only. `usbDisk` is a state of the emulator that blocks recording starts and file listing. Its display mode is a model assumption. [Transfer files](https://support.plaud.ai/hc/en-us/articles/50947269502105-Transfer-files)

## Status contract

The following `hardware` object shows an awake display 1,250 ms into a recording.

```json
{
  "hardware": {
    "display": { "awake": true, "mode": "recording", "elapsedMs": 1250 },
    "indicator": "waveform",
    "hapticCount": 1,
    "highlights": 0
  }
}
```

| `display.mode` | `indicator` | Condition |
| --- | --- | --- |
| `off` | `whiteBlink` | The display has timed out during capture. The value describes a blinking cue and has no blink phase. |
| `off` | `off` | The display has timed out outside capture, including while paused. |
| `paused` | `orangePause` | The awake display shows a paused recording. |
| `recording` | `purpleMarker` or `waveform` | The awake display shows a running recording. The marker lasts up to 1,000 ms after the latest highlight. A recording state change clears it. |
| `usbDisk` | `usbDisk` | USB disk mode is active and there is no active recording. |
| `setup` | `off` | The device is unbound, with neither an active recording nor USB disk mode. |
| `charging` | `greenBolt` | The bound device reports charging, with neither an active recording nor USB disk mode. The model uses the existing charging flag. |
| `idle` | `off` | The display is awake and none of the preceding conditions apply. |

`display.elapsedMs` reports captured recording time, including while the display is off. It freezes on pause, continues on resume, and is zero when no recording is active. This field is an emulator readout.

The display starts awake and times out after 5,000 ms. A wake starts a new 5,000 ms window. The window restarts on first binding, a Record button press, an accepted highlight, a recording state transition, a charging or USB disk change, restart, or reset. The timeout, display priority, and marker duration are model rules. Status reads leave the timers, event log, and notification queue untouched. Supply `now` or `nowMs` at model creation to freeze the clock, then call `advance_time` with `milliseconds` to test boundaries. Without a fixed starting time, the existing model clock also follows monotonic wall time.

## Controls and feedback

| Control | Parameters | Behavior |
| --- | --- | --- |
| `press_record` | `{}` | Wakes the display and uses the existing start/stop behavior. |
| `press_highlight` | `{}` | During capture, adds one highlight, wakes the display, and counts one haptic pulse. Otherwise returns `no recording is running`. |
| `wake_display` | `{}` | Wakes the display without changing the recording or the counters. |

`hapticCount` is the cumulative number of modeled pulses since construction or reset. The model counts one pulse for a successful start and two for an explicit stop, whether the request comes from the button or GATT. Plaud documents the pulse counts for button action. Counting the same pulses for GATT is a model assumption. Pause, resume, refused starts, and automatic stops add no pulses.

`highlights` counts accepted short presses for the current or most recent recording. A successful start or reset clears the count. The model exposes the count through status. It has no highlight metadata in recording files or BLE packets. Successful controls use the existing `control` event shape. Recording transitions use the existing recording events and GATT replies.
