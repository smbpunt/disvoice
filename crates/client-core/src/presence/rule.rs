//! The status of the moment (F288 to F290, F292): a pure function of the
//! chosen status, the last reading of the system, voice and the settings.

use disvoice_protocol::Status;

use super::{AutoAway, AwayDelay, IdleReading, SessionState};

/// Whether I am in a voice channel, on any server (F290).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VoicePresence {
    /// In a voice channel: never "Away" automatically.
    InVoice,
    /// In no voice channel.
    OutOfVoice,
}

/// The two automatic "Away" settings (F288).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct AwaySettings {
    /// "Go away automatically".
    pub auto_away: AutoAway,
    /// Idle time before going "Away".
    pub delay: AwayDelay,
}

/// Status of the moment, the one sent in `auth` and by `set_status`:
/// `chosen` itself, except "Online" turned "Away" while the whole system has
/// been idle for at least the delay, or its screen is locked or asleep, out
/// of voice and with the setting checked. The activity cancels only that
/// automatic change: a status chosen by hand is never changed (F290). An
/// unavailable reading never gives "Away" (F292).
pub fn effective(
    chosen: Status,
    reading: IdleReading,
    voice: VoicePresence,
    settings: AwaySettings,
) -> Status {
    let automatic = chosen == Status::Online
        && settings.auto_away == AutoAway::On
        && voice == VoicePresence::OutOfVoice;
    if automatic && is_away(reading, settings.delay) {
        Status::Away
    } else {
        chosen
    }
}

/// Whether the reading means the user is away: a locked or sleeping screen
/// at once (F289), otherwise an idle time of at least the delay.
fn is_away(reading: IdleReading, delay: AwayDelay) -> bool {
    match reading {
        IdleReading::Unavailable => false,
        IdleReading::Available { session, idle } => match session {
            SessionState::Locked | SessionState::DisplayAsleep => true,
            SessionState::Active => idle >= delay.duration(),
        },
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::presence::{FakeIdle, IdleSource};

    const CHOSEN_BY_HAND: [Status; 3] = [Status::Away, Status::DoNotDisturb, Status::Invisible];

    fn active(idle_secs: u64) -> IdleReading {
        IdleReading::Available {
            idle: Duration::from_secs(idle_secs),
            session: SessionState::Active,
        }
    }

    fn with_session(idle_secs: u64, session: SessionState) -> IdleReading {
        IdleReading::Available {
            idle: Duration::from_secs(idle_secs),
            session,
        }
    }

    /// "Online", out of voice, default settings (checked, 15 minutes).
    fn online(reading: IdleReading) -> Status {
        effective(
            Status::Online,
            reading,
            VoicePresence::OutOfVoice,
            AwaySettings::default(),
        )
    }

    /// F288: "Away" at 15 minutes, not one second before.
    #[test]
    fn away_at_fifteen_minutes_not_before() {
        assert_eq!(online(active(14 * 60 + 59)), Status::Online);
        assert_eq!(online(active(15 * 60)), Status::Away);
        let just_below = IdleReading::Available {
            idle: Duration::from_secs(15 * 60) - Duration::from_millis(1),
            session: SessionState::Active,
        };
        assert_eq!(online(just_below), Status::Online);
    }

    /// F288: each proposed delay is applied, to the second.
    #[test]
    fn each_proposed_delay_applies() {
        for delay in AwayDelay::ALL {
            let settings = AwaySettings {
                auto_away: AutoAway::On,
                delay,
            };
            let secs = delay.minutes() * 60;
            let status = |idle| {
                effective(
                    Status::Online,
                    active(idle),
                    VoicePresence::OutOfVoice,
                    settings,
                )
            };
            assert_eq!(status(secs - 1), Status::Online, "{delay:?}");
            assert_eq!(status(secs), Status::Away, "{delay:?}");
        }
    }

    /// F288: the keyboard or the mouse used again brings "Online" back,
    /// through the source as the engine will read it.
    #[test]
    fn activity_brings_online_back() {
        let source = FakeIdle::new(active(20 * 60));
        assert_eq!(online(source.read()), Status::Away);
        source.set(active(0));
        assert_eq!(online(source.read()), Status::Online);
        source.set(with_session(0, SessionState::Locked));
        assert_eq!(online(source.read()), Status::Away);
        source.set(active(1));
        assert_eq!(online(source.read()), Status::Online);
    }

    /// F289: a locked or sleeping screen gives "Away" at once.
    #[test]
    fn locked_or_sleeping_screen_is_away_at_once() {
        assert_eq!(online(with_session(0, SessionState::Locked)), Status::Away);
        assert_eq!(
            online(with_session(0, SessionState::DisplayAsleep)),
            Status::Away
        );
    }

    /// F290: in voice, never "Away", even after 2 hours with a locked screen;
    /// the rule applies again on leaving voice, already idle.
    #[test]
    fn voice_holds_off_away_until_left() {
        for session in [
            SessionState::Active,
            SessionState::Locked,
            SessionState::DisplayAsleep,
        ] {
            let reading = with_session(2 * 3600, session);
            let in_voice = effective(
                Status::Online,
                reading,
                VoicePresence::InVoice,
                AwaySettings::default(),
            );
            assert_eq!(in_voice, Status::Online, "{session:?}");
            assert_eq!(online(reading), Status::Away, "left voice, {session:?}");
        }
    }

    /// F290: a status chosen by hand is never changed, active or idle,
    /// locked, in voice or not, setting checked or not.
    #[test]
    fn a_status_chosen_by_hand_is_never_changed() {
        let readings = [
            active(0),
            active(2 * 3600),
            with_session(0, SessionState::Locked),
            with_session(0, SessionState::DisplayAsleep),
            IdleReading::Unavailable,
        ];
        for chosen in CHOSEN_BY_HAND {
            for reading in readings {
                for voice in [VoicePresence::InVoice, VoicePresence::OutOfVoice] {
                    for auto_away in [AutoAway::On, AutoAway::Off] {
                        let settings = AwaySettings {
                            auto_away,
                            delay: AwayDelay::Minutes5,
                        };
                        assert_eq!(effective(chosen, reading, voice, settings), chosen);
                    }
                }
            }
        }
    }

    /// F288, F289: unchecked, nothing goes "Away", a locked screen included.
    #[test]
    fn unchecked_never_goes_away() {
        let off = AwaySettings {
            auto_away: AutoAway::Off,
            delay: AwayDelay::Minutes5,
        };
        for reading in [
            active(2 * 3600),
            with_session(0, SessionState::Locked),
            with_session(0, SessionState::DisplayAsleep),
        ] {
            let status = effective(Status::Online, reading, VoicePresence::OutOfVoice, off);
            assert_eq!(status, Status::Online, "{reading:?}");
        }
    }

    /// F292: an unavailable source never gives "Away".
    #[test]
    fn unavailable_source_never_goes_away() {
        assert_eq!(online(IdleReading::Unavailable), Status::Online);
        let passing = FakeIdle::default();
        assert!(passing.supported());
        assert_eq!(online(passing.read()), Status::Online);
        let unsupported = FakeIdle::unsupported();
        assert!(!unsupported.supported());
        unsupported.set(with_session(2 * 3600, SessionState::Locked));
        assert_eq!(unsupported.read(), IdleReading::Unavailable);
        assert_eq!(online(unsupported.read()), Status::Online);
    }
}
