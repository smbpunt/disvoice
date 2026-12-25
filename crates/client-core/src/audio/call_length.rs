//! Length of the calls that the system makes to our audio callbacks.
//!
//! By default macOS calls every 512 samples, which never falls in step with
//! our 20 ms frames: the jitter buffer takes that drift for an irregular
//! network and makes the voice wait. We ask it there for 10 ms at the
//! microphone and 5 ms at the speaker, both or neither ([`super::streams`]).
//! The other systems keep their own setting.

use std::ops::RangeInclusive;

use cpal::BufferSize;

use super::AudioError;

/// Calls per second asked for the microphone: one per 10 ms block.
const MICROPHONE_CALLS: u32 = 100;

/// Calls per second asked for the speaker: 5 ms, all of it delay.
const SPEAKER_CALLS: u32 = 200;

/// What macOS uses when nothing is asked, in frames.
const MACOS_USUAL: u32 = 512;

/// Length asked when a device is opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CallLength {
    /// Whatever the device has now: nothing is asked, so that a stream open
    /// elsewhere on it is not disturbed.
    Unchanged,
    /// The one of the system.
    System,
    /// In step with our frames.
    Short,
}

/// Way of the voice through a device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Way {
    Microphone,
    Speaker,
}

/// Settings to try in turn on a device at `sample_rate` Hz that announces
/// `range`, in frames; `None` when the length of the calls is not ours to
/// choose. Nothing to try: the device does not take calls of this length.
pub(super) fn settings(
    length: CallLength,
    way: Way,
    sample_rate: u32,
    range: Option<RangeInclusive<u32>>,
) -> Vec<BufferSize> {
    let fixed = |frames| {
        let taken = range.as_ref().is_some_and(|range| range.contains(&frames));
        taken.then_some(BufferSize::Fixed(frames))
    };
    match length {
        CallLength::Unchanged => vec![BufferSize::Default],
        CallLength::Short => {
            let calls = match way {
                Way::Microphone => MICROPHONE_CALLS,
                Way::Speaker => SPEAKER_CALLS,
            };
            fixed(sample_rate / calls).into_iter().collect()
        }
        // macOS keeps on a device the last length asked by the program, even
        // once its streams are closed: asking nothing would not undo it.
        CallLength::System => fixed(MACOS_USUAL)
            .into_iter()
            .chain([BufferSize::Default])
            .collect(),
    }
}

/// Opens with the first of these settings that the device accepts.
pub(super) fn first_accepted<T>(
    settings: Vec<BufferSize>,
    open: impl Fn(BufferSize) -> Result<T, AudioError>,
) -> Result<T, AudioError> {
    let mut refused = AudioError::Device("no usable call length".into());
    for setting in settings {
        match open(setting) {
            Ok(opened) => return Ok(opened),
            Err(error) => refused = error,
        }
    }
    Err(refused)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANNOUNCED: RangeInclusive<u32> = 15..=4_096;

    #[test]
    fn short_calls_last_10_ms_at_the_microphone_and_5_ms_at_the_speaker() {
        for (rate, microphone, speaker) in [
            (48_000, 480, 240),
            (44_100, 441, 220),
            (24_000, 240, 120),
            (16_000, 160, 80),
        ] {
            let ask = |way| settings(CallLength::Short, way, rate, Some(ANNOUNCED));
            assert_eq!(ask(Way::Microphone), [BufferSize::Fixed(microphone)]);
            assert_eq!(ask(Way::Speaker), [BufferSize::Fixed(speaker)]);
        }
    }

    #[test]
    fn short_calls_out_of_the_announced_range_are_not_asked() {
        let ask = |way, range| settings(CallLength::Short, way, 48_000, range);
        assert!(ask(Way::Speaker, Some(256..=4_096)).is_empty());
        assert!(ask(Way::Microphone, Some(15..=479)).is_empty());
        assert!(ask(Way::Microphone, None).is_empty());
    }

    /// Windows and Linux: nothing is ever asked. macOS: its usual length is
    /// asked again, and if even that is refused, nothing is.
    #[test]
    fn the_setting_of_the_system_is_always_available() {
        for way in [Way::Microphone, Way::Speaker] {
            let ask = |range| settings(CallLength::System, way, 48_000, range);
            assert_eq!(ask(None), [BufferSize::Default]);
            assert_eq!(
                ask(Some(ANNOUNCED)),
                [BufferSize::Fixed(512), BufferSize::Default]
            );
            assert_eq!(ask(Some(15..=256)), [BufferSize::Default]);
            let unchanged = settings(CallLength::Unchanged, way, 48_000, Some(ANNOUNCED));
            assert_eq!(unchanged, [BufferSize::Default]);
        }
    }

    #[test]
    fn a_device_that_refuses_any_length_opens_with_nothing_asked() {
        let only = |accepted| {
            move |setting| match setting == accepted {
                true => Ok(setting),
                false => Err(AudioError::Device(format!("{setting:?} refused"))),
            }
        };
        let ask = || settings(CallLength::System, Way::Speaker, 48_000, Some(ANNOUNCED));
        let opened = first_accepted(ask(), only(BufferSize::Fixed(512)));
        assert_eq!(opened.ok(), Some(BufferSize::Fixed(512)));
        let opened = first_accepted(ask(), only(BufferSize::Default));
        assert_eq!(opened.ok(), Some(BufferSize::Default));
        assert!(first_accepted(ask(), only(BufferSize::Fixed(1))).is_err());
        assert!(first_accepted(Vec::new(), only(BufferSize::Default)).is_err());
    }
}
