//! Opening of the microphone and the speaker, together at the start of the
//! engine, or after a change of one of them.
//!
//! Short calls ([`CallLength::Short`]) only help when both ways have them: if
//! either device does not take them, both keep the setting of the system.

use std::sync::Arc;

use super::AudioError;
use super::call_length::{CallLength, Way};
use super::clock::Clock;
use super::device::{Devices, PlaybackLink};
use super::input_ring::CaptureLink;
use super::settings::DeviceChoice;

/// Devices of the two ways.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Route {
    pub(super) input: DeviceChoice,
    pub(super) output: DeviceChoice,
}

/// Open microphone and speaker.
pub(super) type Pair = (CaptureLink, PlaybackLink);

/// Streams that replace the current ones.
pub(super) enum Replaced {
    Input(CaptureLink),
    Output(PlaybackLink),
    /// The length of the calls changes with the device: both ways reopen.
    Both(Pair),
}

/// Opens both ways of `route`; also gives the length of their calls.
pub(super) fn open(
    devices: &Devices,
    route: &Route,
    clock: &Arc<dyn Clock>,
) -> Result<(Pair, CallLength), AudioError> {
    let both = |calls| {
        Ok((
            open_both(devices, route, Way::Microphone, calls, clock)?,
            calls,
        ))
    };
    if best_length(devices, route) == CallLength::Short {
        match both(CallLength::Short) {
            Ok(opened) => return Ok(opened),
            Err(error) => give_up_short(&error),
        }
    }
    both(CallLength::System)
}

/// Opens what the change of the `changed` device to that of `route` requires,
/// while both ways run with `current` calls, `None` if they differ; also gives
/// the length from now on, in the same way. On error, the streams in place are
/// to be kept.
pub(super) fn replace(
    devices: &Devices,
    route: &Route,
    changed: Way,
    current: Option<CallLength>,
    clock: &Arc<dyn Clock>,
) -> Result<(Replaced, Option<CallLength>), AudioError> {
    let mut current = current;
    let attempt = |calls, current| {
        if current == Some(calls) {
            open_one(devices, route, changed, calls, clock)
        } else {
            open_both(devices, route, changed, calls, clock).map(Replaced::Both)
        }
    };
    if best_length(devices, route) == CallLength::Short {
        match attempt(CallLength::Short, current) {
            Ok(replaced) => return Ok((replaced, Some(CallLength::Short))),
            Err(error) => {
                give_up_short(&error);
                // The device in use may have taken the short calls meanwhile.
                current = None;
            }
        }
    }
    match attempt(CallLength::System, current) {
        Ok(replaced) => return Ok((replaced, Some(CallLength::System))),
        Err(error) if current == Some(CallLength::System) => return Err(error),
        Err(error) => tracing::warn!("microphone and speaker not reopened together: {error}"),
    }
    // The other device may no longer open, unplugged for example: that must
    // not prevent this change.
    let replaced = open_one(devices, route, changed, CallLength::System, clock)?;
    Ok((replaced, None))
}

/// Short calls if both devices announce that they take them.
fn best_length(devices: &Devices, route: &Route) -> CallLength {
    let both = devices.inputs.takes_short_calls(&route.input)
        && devices.outputs.takes_short_calls(&route.output);
    if both {
        CallLength::Short
    } else {
        CallLength::System
    }
}

/// Opens the device of one way.
fn open_one(
    devices: &Devices,
    route: &Route,
    way: Way,
    calls: CallLength,
    clock: &Arc<dyn Clock>,
) -> Result<Replaced, AudioError> {
    match way {
        Way::Microphone => devices
            .inputs
            .open_input(&route.input, Arc::clone(clock), calls)
            .map(Replaced::Input),
        Way::Speaker => devices
            .outputs
            .open_output(&route.output, calls)
            .map(Replaced::Output),
    }
}

/// Opens both ways with the same length, `first` before the other: a new
/// device that does not open leaves the one in use untouched.
fn open_both(
    devices: &Devices,
    route: &Route,
    first: Way,
    calls: CallLength,
    clock: &Arc<dyn Clock>,
) -> Result<Pair, AudioError> {
    let input = || {
        devices
            .inputs
            .open_input(&route.input, Arc::clone(clock), calls)
    };
    let output = || devices.outputs.open_output(&route.output, calls);
    match first {
        Way::Microphone => {
            let input = input()?;
            Ok((input, output()?))
        }
        Way::Speaker => {
            let output = output()?;
            Ok((input()?, output))
        }
    }
}

fn give_up_short(error: &AudioError) {
    tracing::warn!("short audio calls refused, back to the system setting: {error}");
}

#[cfg(test)]
mod tests;
