use crate::mpv::loader::{MpvContext, MpvError};

pub const MIN_VOLUME: f64 = 0.0;
pub const MAX_VOLUME: f64 = 200.0;
pub const SCALETEMPO_FILTER: &str = "scaletempo2=max-speed=16";
pub const VOICE_PAN_FILTER: &str = "pan=stereo|FL=0.5*FC+0.7*FL+0.4*BL|FR=0.5*FC+0.7*FR+0.4*BR";
pub const VOICE_DYNAUDNORM_FILTER: &str = "dynaudnorm=f=150:g=15:p=0.92";
pub const SILENCE_DETECT_FILTER: &str = "silencedetect=n=-35dB:d=0.35";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AudioFilterConfig {
    pub voice_clarity: bool,
    pub silence_detect: bool,
    pub channels: i64,
}

impl Default for AudioFilterConfig {
    fn default() -> Self {
        Self {
            voice_clarity: false,
            silence_detect: false,
            channels: 2,
        }
    }
}

/// Compose the mpv `af` filter chain while unconditionally preserving `scaletempo2=max-speed=16`.
///
/// - When `voice_clarity` is enabled and `channels > 2` (5.1/7.1 MKV), inserts stereo
///   center-channel dialogue boost (`pan=stereo|...`).
/// - When `voice_clarity` is enabled, inserts `dynaudnorm=f=150:g=15:p=0.92`.
/// - When `silence_detect` is enabled, inserts `silencedetect=n=-35dB:d=0.35`.
/// - Always appends `scaletempo2=max-speed=16` so pitch-corrected 8x playback stays intact.
pub fn build_audio_filter_chain(config: AudioFilterConfig) -> String {
    let mut parts: Vec<String> = Vec::with_capacity(3);

    if config.voice_clarity && config.channels > 2 {
        parts.push(VOICE_PAN_FILTER.to_string());
    }

    let mut lavfi_nodes: Vec<&'static str> = Vec::with_capacity(2);
    if config.voice_clarity {
        lavfi_nodes.push(VOICE_DYNAUDNORM_FILTER);
    }
    if config.silence_detect {
        lavfi_nodes.push(SILENCE_DETECT_FILTER);
    }
    if !lavfi_nodes.is_empty() {
        parts.push(format!("lavfi=[{}]", lavfi_nodes.join(",")));
    }

    parts.push(SCALETEMPO_FILTER.to_string());
    parts.join(",")
}

/// Apply the composed audio filter chain to a live `MpvContext` and return the applied string.
pub fn apply_audio_filter_chain(
    ctx: &MpvContext,
    config: AudioFilterConfig,
) -> Result<String, MpvError> {
    let chain = build_audio_filter_chain(config);
    ctx.set_property_string("af", &chain)?;
    Ok(chain)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_chain_keeps_scaletempo2_only() {
        let chain = build_audio_filter_chain(AudioFilterConfig {
            voice_clarity: false,
            silence_detect: false,
            channels: 2,
        });
        assert_eq!(chain, "scaletempo2=max-speed=16");
    }

    #[test]
    fn voice_clarity_stereo_adds_dynaudnorm_and_preserves_scaletempo2() {
        let chain = build_audio_filter_chain(AudioFilterConfig {
            voice_clarity: true,
            silence_detect: false,
            channels: 2,
        });
        assert!(!chain.contains("pan=stereo"));
        assert!(chain.contains("lavfi=[dynaudnorm=f=150:g=15:p=0.92]"));
        assert!(chain.ends_with("scaletempo2=max-speed=16"));
    }

    #[test]
    fn voice_clarity_surround_adds_center_pan_dynaudnorm_and_scaletempo2() {
        let chain = build_audio_filter_chain(AudioFilterConfig {
            voice_clarity: true,
            silence_detect: false,
            channels: 6,
        });
        assert!(chain.contains(VOICE_PAN_FILTER));
        assert!(chain.contains("lavfi=[dynaudnorm=f=150:g=15:p=0.92]"));
        assert!(chain.ends_with("scaletempo2=max-speed=16"));
    }

    #[test]
    fn toggling_voice_clarity_on_and_off_with_silence_detect_always_preserves_scaletempo2() {
        let on_chain = build_audio_filter_chain(AudioFilterConfig {
            voice_clarity: true,
            silence_detect: true,
            channels: 6,
        });
        assert!(on_chain.contains(VOICE_PAN_FILTER));
        assert!(on_chain.contains(VOICE_DYNAUDNORM_FILTER));
        assert!(on_chain.contains(SILENCE_DETECT_FILTER));
        assert!(on_chain.contains(SCALETEMPO_FILTER));

        let off_chain = build_audio_filter_chain(AudioFilterConfig {
            voice_clarity: false,
            silence_detect: true,
            channels: 6,
        });
        assert!(!off_chain.contains("pan=stereo"));
        assert!(!off_chain.contains("dynaudnorm"));
        assert!(off_chain.contains(SILENCE_DETECT_FILTER));
        assert!(off_chain.contains(SCALETEMPO_FILTER));

        let all_off = build_audio_filter_chain(AudioFilterConfig {
            voice_clarity: false,
            silence_detect: false,
            channels: 6,
        });
        assert_eq!(all_off, SCALETEMPO_FILTER);
    }
}
