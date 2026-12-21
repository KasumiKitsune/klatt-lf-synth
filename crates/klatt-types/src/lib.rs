pub mod export;
pub mod ground_truth;
pub mod plan;
pub mod prng;
pub mod voices;

pub use export::*;
pub use ground_truth::*;
pub use plan::*;
pub use prng::*;
pub use voices::*;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_voices_and_prng_and_wav() {
        assert_eq!(SUPPORTED_VOICES.len(), 6);
        let prof = resolve_voice_profile(PhoneticsVoice::FemaleBright);
        assert_eq!(prof.gender, VoiceGender::Female);
        assert!((prof.f0_scale - 1.13).abs() < 1e-9);

        let mut prng = create_prng(1337);
        let r0 = prng.next_f64();
        assert!(r0 > 0.0 && r0 < 1.0);

        let wav = encode_wav(
            &[0.0, 0.5, -0.5],
            WavEncodeOptions {
                sample_rate: Some(24000),
                bit_depth: Some(16),
                dither: Some(false),
            },
        )
        .unwrap();
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(wav.len(), 44 + 6);
    }
}
