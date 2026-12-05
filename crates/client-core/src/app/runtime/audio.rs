//! Pilotage de la chaîne audio : le modèle dit ce qu'elle doit faire
//! ([`AudioPlan`]), ce module la démarre, l'arrête ou lui applique les
//! écarts. Couche fine autour d'[`AudioEngine`]. Elle lui transmet aussi
//! les sons d'interface décidés par le modèle (F58, F115), le test du micro
//! (F127) et la coupure par un admin (F108), et lui donne l'état de la
//! touche de push-to-talk (F102).

use std::sync::Arc;

use disvoice_protocol::{Bitrate, SpeakingState};
use tokio::sync::watch;

use super::bridge::VoiceBridge;
use crate::app::model::AudioPlan;
use crate::audio::{
    AdminMute, AudioEngine, AudioError, AudioSettings, CueKind, DeviceChoice, Devices, KeyState,
    Level, LoneCue, MicTestAction, MicTestPhase, NoiseStatus,
};

/// Ce qui s'est passé lors d'une mise en conformité.
#[derive(Debug)]
pub(super) enum AudioReport {
    /// La chaîne vient de s'arrêter.
    Stopped,
    /// Démarrage ou réglage impossible.
    Failed(AudioError),
    /// Le périphérique demandé ne s'ouvre pas : ceux-ci restent en service.
    DeviceRefused {
        input: DeviceChoice,
        output: DeviceChoice,
        error: AudioError,
    },
}

/// Changement publié par la chaîne en marche.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum AudioEvent {
    /// Début ou fin de parole (F25).
    Speaking(SpeakingState),
    /// Étape du test du micro (F127).
    MicTest(MicTestPhase),
    /// « Avancée » indisponible, ou de nouveau comme choisie (F126).
    Noise(NoiseStatus),
}

/// Périphériques du système, auxquels on revient en cas d'échec.
const SYSTEM_DEFAULT: (DeviceChoice, DeviceChoice) =
    (DeviceChoice::SystemDefault, DeviceChoice::SystemDefault);

/// Chaîne audio en marche.
struct Running {
    engine: AudioEngine,
    bitrate: Bitrate,
    /// Coupure par un admin appliquée à la porte du micro (F108).
    admin_mute: AdminMute,
    speaking: watch::Receiver<SpeakingState>,
    level: watch::Receiver<Level>,
    mic_test: watch::Receiver<MicTestPhase>,
    noise: watch::Receiver<NoiseStatus>,
}

/// Chaîne audio, démarrée seulement quand le modèle le demande.
pub(super) struct AudioDriver {
    devices: Arc<Devices>,
    /// Touche de push-to-talk, écrite par l'écoute du système.
    key: KeyState,
    running: Option<Running>,
    /// Périphériques dont le démarrage a échoué : pas de nouvel essai tant
    /// qu'ils restent demandés.
    refused: Option<(DeviceChoice, DeviceChoice)>,
    /// Son demandé avant le démarrage de la chaîne (arrivée dans un canal),
    /// joué dès qu'elle tourne.
    pending_cue: Option<CueKind>,
    /// Son joué hors du vocal (mention, action d'un admin, bascule), un
    /// seul à la fois (F115, F135, F137).
    lone_cue: LoneCue,
}

impl AudioDriver {
    pub(super) fn new(devices: Arc<Devices>, key: KeyState) -> Self {
        Self {
            devices,
            key,
            running: None,
            refused: None,
            pending_cue: None,
            lone_cue: LoneCue::default(),
        }
    }

    /// Son d'interface (F58, F115, F135 à F137) : joué tout de suite si la
    /// chaîne tourne, après lui avoir donné l'état du micro et du casque
    /// déjà choisi (`settings`) : « Casque rétabli » ne doit pas tomber
    /// sur un casque encore coupé. Sinon, l'arrivée dans un canal (et le
    /// départ) attend son démarrage, et tout autre son est joué seul sur la
    /// sortie choisie.
    pub(super) fn cue(&mut self, kind: CueKind, settings: &AudioSettings) {
        match (self.running.as_mut(), kind) {
            (Some(running), _) => {
                if settings.mute != running.engine.settings().mute
                    && let Err(error) = running.engine.set_mute(settings.mute)
                {
                    tracing::debug!("micro et casque : {error}");
                }
                play_cue(&running.engine, kind);
            }
            (None, CueKind::Joined | CueKind::Left) => self.pending_cue = Some(kind),
            (
                None,
                CueKind::Mention
                | CueKind::MovedIn
                | CueKind::MovedOut
                | CueKind::AdminMuted
                | CueKind::AdminUnmuted
                | CueKind::Removed
                | CueKind::Kicked
                | CueKind::Banned
                | CueKind::ShareStarted
                | CueKind::ShareStoppedByAdmin
                | CueKind::Promoted
                | CueKind::Demoted
                | CueKind::MicMuted
                | CueKind::MicUnmuted
                | CueKind::Deafened
                | CueKind::Undeafened,
            ) => {
                // Un son joue déjà : celui-ci est abandonné.
                self.lone_cue.play(
                    Arc::clone(&self.devices),
                    settings.output.clone(),
                    settings.cue_volume,
                    kind,
                );
            }
        }
    }

    /// Périphériques, pour les énumérer (F22).
    pub(super) fn devices(&self) -> &Arc<Devices> {
        &self.devices
    }

    /// Met la chaîne en conformité avec le plan.
    pub(super) async fn reconcile(
        &mut self,
        plan: Option<AudioPlan>,
        bridge: &mut VoiceBridge,
    ) -> Option<AudioReport> {
        match (plan, self.running.is_some()) {
            (None, true) => self.finish(bridge),
            (None, false) => {
                self.refused = None;
                self.pending_cue = None;
                None
            }
            (Some(plan), false) => self.start(plan, bridge).await,
            (Some(plan), true) => self.update(plan, bridge).await,
        }
    }

    /// Arrête la chaîne, s'il y en a une.
    pub(super) async fn stop(&mut self, bridge: &mut VoiceBridge) -> Option<AudioReport> {
        let running = self.running.take()?;
        bridge.detach();
        running.engine.stop().await;
        Some(AudioReport::Stopped)
    }

    /// Plus besoin de la chaîne (vocal quitté) : plus rien ne part tout de
    /// suite, mais la sortie reste ouverte le temps que le son de départ
    /// soit joué en entier (F58). Sans attendre : le moteur continue de
    /// suivre l'interface pendant ce temps.
    fn finish(&mut self, bridge: &mut VoiceBridge) -> Option<AudioReport> {
        let running = self.running.take()?;
        bridge.detach();
        tokio::spawn(running.engine.finish());
        Some(AudioReport::Stopped)
    }

    /// Prochain début ou fin de parole (F25), prochaine étape du test du
    /// micro (F127) ou changement d'état de la réduction de bruit (F126) ;
    /// n'aboutit jamais à l'arrêt.
    pub(super) async fn next_event(&mut self) -> AudioEvent {
        let Some(Running {
            speaking,
            mic_test,
            noise,
            ..
        }) = self.running.as_mut()
        else {
            return std::future::pending().await;
        };
        tokio::select! {
            Ok(()) = speaking.changed() => AudioEvent::Speaking(*speaking.borrow_and_update()),
            Ok(()) = mic_test.changed() => AudioEvent::MicTest(*mic_test.borrow_and_update()),
            Ok(()) = noise.changed() => AudioEvent::Noise(*noise.borrow_and_update()),
            else => std::future::pending().await,
        }
    }

    /// Commence ou arrête le test du micro (F127) ; sans chaîne en marche,
    /// rien à tester.
    pub(super) fn mic_test(&self, action: MicTestAction) {
        if let Some(running) = self.running.as_ref()
            && let Err(error) = running.engine.drive_mic_test(action)
        {
            tracing::debug!("test du micro : {error}");
        }
    }

    /// Niveau actuel du micro (F20).
    pub(super) fn level(&self) -> Option<Level> {
        self.running.as_ref().map(|running| *running.level.borrow())
    }

    async fn start(&mut self, plan: AudioPlan, bridge: &mut VoiceBridge) -> Option<AudioReport> {
        let wanted = (plan.settings.input.clone(), plan.settings.output.clone());
        let cue = self.pending_cue.take();
        if self.refused.as_ref() == Some(&wanted) {
            return None;
        }
        let devices = Arc::clone(&self.devices);
        match AudioEngine::start_on(plan.settings, plan.bitrate, devices, self.key.clone()).await {
            Ok((engine, link)) => {
                if let Some(kind) = cue {
                    play_cue(&engine, kind);
                }
                apply_admin(&engine, plan.admin_mute);
                bridge.attach(link);
                self.refused = None;
                self.running = Some(Running {
                    speaking: engine.speaking(),
                    level: engine.level(),
                    mic_test: engine.mic_test(),
                    noise: engine.noise_status(),
                    engine,
                    bitrate: plan.bitrate,
                    admin_mute: plan.admin_mute,
                });
                None
            }
            Err(error) if wanted != SYSTEM_DEFAULT => {
                // Périphérique choisi absent : retour à ceux du système.
                Some(AudioReport::DeviceRefused {
                    input: DeviceChoice::SystemDefault,
                    output: DeviceChoice::SystemDefault,
                    error,
                })
            }
            Err(error) => {
                self.refused = Some(wanted);
                Some(AudioReport::Failed(error))
            }
        }
    }

    async fn update(&mut self, plan: AudioPlan, bridge: &mut VoiceBridge) -> Option<AudioReport> {
        let running = self.running.as_mut()?;
        let applied = apply_values(&mut running.engine, &plan.settings).and_then(|()| {
            if plan.bitrate != running.bitrate {
                running.engine.set_bitrate(plan.bitrate)?;
                running.bitrate = plan.bitrate;
            }
            if plan.admin_mute != running.admin_mute {
                running.engine.set_admin_mute(plan.admin_mute)?;
                running.admin_mute = plan.admin_mute;
            }
            Ok(())
        });
        if let Err(error) = applied {
            // Thread de traitement arrêté : la chaîne est abandonnée, elle
            // redémarrera au prochain tour.
            self.stop(bridge).await;
            return Some(AudioReport::Failed(error));
        }
        apply_devices(&mut running.engine, &plan.settings).await
    }
}

/// Un son perdu (thread de traitement arrêté) est sans conséquence.
fn play_cue(engine: &AudioEngine, kind: CueKind) {
    if let Err(error) = engine.play_cue(kind) {
        tracing::debug!("son d'interface : {error}");
    }
}

/// Coupure par un admin dès le démarrage (F108) ; sans elle, rien à
/// faire : la porte part libre. Un son perdu ou un ordre perdu (thread de
/// traitement arrêté) est rattrapé au tour suivant, qui arrête la chaîne.
fn apply_admin(engine: &AudioEngine, admin: AdminMute) {
    if admin == AdminMute::Muted
        && let Err(error) = engine.set_admin_mute(admin)
    {
        tracing::debug!("coupure par un admin : {error}");
    }
}

/// Réglages instantanés : gain, seuil, traitements, mode d'activation,
/// micro et casque, volumes (dont celui du partage), sons d'interface.
fn apply_values(engine: &mut AudioEngine, wanted: &AudioSettings) -> Result<(), AudioError> {
    let current = engine.settings().clone();
    if wanted.gain != current.gain {
        engine.set_gain(wanted.gain)?;
    }
    if wanted.threshold != current.threshold {
        engine.set_threshold(wanted.threshold)?;
    }
    if wanted.noise_reduction != current.noise_reduction {
        engine.set_noise_reduction(wanted.noise_reduction)?;
    }
    if wanted.activation != current.activation {
        engine.set_activation(wanted.activation)?;
    }
    if wanted.echo_cancellation != current.echo_cancellation {
        engine.set_echo_cancellation(wanted.echo_cancellation)?;
    }
    if wanted.mute != current.mute {
        engine.set_mute(wanted.mute)?;
    }
    if wanted.user_volumes != current.user_volumes {
        engine.set_user_volumes(wanted.user_volumes.clone())?;
    }
    if wanted.cues != current.cues {
        engine.set_cues(wanted.cues)?;
    }
    if wanted.cue_volume != current.cue_volume {
        engine.set_cue_volume(wanted.cue_volume)?;
    }
    if wanted.share_volume != current.share_volume {
        engine.set_share_volume(wanted.share_volume)?;
    }
    Ok(())
}

/// Changement de périphérique (F22) ; en cas d'échec, l'ancien reste.
async fn apply_devices(engine: &mut AudioEngine, wanted: &AudioSettings) -> Option<AudioReport> {
    let refused = |engine: &AudioEngine, error| {
        let settings = engine.settings();
        Some(AudioReport::DeviceRefused {
            input: settings.input.clone(),
            output: settings.output.clone(),
            error,
        })
    };
    if wanted.input != engine.settings().input
        && let Err(error) = engine.set_input_device(wanted.input.clone()).await
    {
        return refused(engine, error);
    }
    if wanted.output != engine.settings().output
        && let Err(error) = engine.set_output_device(wanted.output.clone()).await
    {
        return refused(engine, error);
    }
    None
}
