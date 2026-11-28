//! Pilotage de la chaîne audio : le modèle dit ce qu'elle doit faire
//! ([`AudioPlan`]), ce module la démarre, l'arrête ou lui applique les
//! écarts. Couche fine autour d'[`AudioEngine`]. Elle lui transmet aussi
//! les sons d'interface décidés par le modèle (F58).

use std::sync::Arc;

use disvoice_protocol::{Bitrate, SpeakingState};
use tokio::sync::watch;

use super::bridge::VoiceBridge;
use crate::app::model::AudioPlan;
use crate::audio::{AudioEngine, AudioError, AudioSettings, CueKind, DeviceChoice, Devices, Level};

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

/// Périphériques du système, auxquels on revient en cas d'échec.
const SYSTEM_DEFAULT: (DeviceChoice, DeviceChoice) =
    (DeviceChoice::SystemDefault, DeviceChoice::SystemDefault);

/// Chaîne audio en marche.
struct Running {
    engine: AudioEngine,
    bitrate: Bitrate,
    speaking: watch::Receiver<SpeakingState>,
    level: watch::Receiver<Level>,
}

/// Chaîne audio, démarrée seulement quand le modèle le demande.
pub(super) struct AudioDriver {
    devices: Arc<Devices>,
    running: Option<Running>,
    /// Périphériques dont le démarrage a échoué : pas de nouvel essai tant
    /// qu'ils restent demandés.
    refused: Option<(DeviceChoice, DeviceChoice)>,
    /// Son demandé avant le démarrage de la chaîne (arrivée dans un canal),
    /// joué dès qu'elle tourne.
    pending_cue: Option<CueKind>,
}

impl AudioDriver {
    pub(super) fn new(devices: Arc<Devices>) -> Self {
        Self {
            devices,
            running: None,
            refused: None,
            pending_cue: None,
        }
    }

    /// Son d'interface (F58) : joué tout de suite si la chaîne tourne,
    /// sinon dès son démarrage.
    pub(super) fn cue(&mut self, kind: CueKind) {
        match self.running.as_ref() {
            Some(running) => play_cue(&running.engine, kind),
            None => self.pending_cue = Some(kind),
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

    /// Prochain début ou fin de parole (F25) ; n'aboutit jamais à l'arrêt.
    pub(super) async fn next_speaking(&mut self) -> SpeakingState {
        if let Some(running) = self.running.as_mut()
            && running.speaking.changed().await.is_ok()
        {
            return *running.speaking.borrow_and_update();
        }
        std::future::pending().await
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
        match AudioEngine::start_on(plan.settings, plan.bitrate, Arc::clone(&self.devices)).await {
            Ok((engine, link)) => {
                if let Some(kind) = cue {
                    play_cue(&engine, kind);
                }
                bridge.attach(link);
                self.refused = None;
                self.running = Some(Running {
                    speaking: engine.speaking(),
                    level: engine.level(),
                    engine,
                    bitrate: plan.bitrate,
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

/// Réglages instantanés : gain, seuil, traitements, micro et casque,
/// volumes, sons d'interface.
fn apply_values(engine: &mut AudioEngine, wanted: &AudioSettings) -> Result<(), AudioError> {
    let current = engine.settings().clone();
    if wanted.gain != current.gain {
        engine.set_gain(wanted.gain)?;
    }
    if wanted.threshold != current.threshold {
        engine.set_threshold(wanted.threshold)?;
    }
    if wanted.noise_suppression != current.noise_suppression {
        engine.set_noise_suppression(wanted.noise_suppression)?;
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
