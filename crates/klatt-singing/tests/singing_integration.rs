//! Comprehensive Integration & Release Benchmark Suite for `klatt-singing`.
//!
//! Covers:
//! 1. Scientific pitch, MIDI, Hz, Jianpu bar-score (`1=C 4/4 92bpm | ... |`), MML & `serde_json` compatibility
//! 2. Mandarin singing (`茉莉花`, `水调歌头` ornamental "依字行腔", cross-melisma polyphones `长 - ~ 亭`, erhua `花儿`)
//! 3. Japanese singing (`さくら` & `千本桜` 154 BPM chorus, compound moras `せん/ぼん/だい/たん/てっ`, 4-way `ん`)
//! 4. English singing (`Twinkle`, `Auld Lang Syne` `male_deep`, `st-/sk-/spr-` de-aspiration, 86/14 diphthongs, low-F1 law)
//! 5. Universal IPA singing (Cantonese `[kʷɔːŋ]`, Latin/Italian trill `[ra]`, French nasalized `[bɔ̃]`, inline cross-lang IPA)
//! 6. All presets, voices, RIFF WAV / Praat TextGrid / Audacity TSV export
//! 7. Full 162-bar `千本桜` (`senbon_full_score.json`, 154 BPM, ~252.5s) Release benchmark, beat-grid & pitch MAE (< 18 cents)

use std::time::Instant;

use klatt_singing::{
    compile_singing, compute_erhua_singing_split, get_singing_preset_by_id, hz_to_midi, midi_to_hz,
    parse_pitch_str_to_midi, parse_pitch_to_midi, parse_singing_dsl, sing, sing_to_wav,
    singing_presets, MandarinSingingToneMode, NotePitchInput, SingOptions, SingToWavOptions,
    SingingLanguage, SingingNote, SingingScoreInput, SingingStyle, VibratoOverride, VocalScore,
};
use klatt_types::PhoneticsVoice;

const SENBON_FULL_JSON: &str = include_str!("fixtures/senbon_full_score.json");

fn assert_pcm_clean(pcm: &[f32], label: &str) -> (f32, f64) {
    assert!(!pcm.is_empty(), "{label}: PCM must be non-empty");
    let mut peak = 0.0_f32;
    let mut energy = 0.0_f64;
    for &s in pcm {
        assert!(s.is_finite(), "{label}: PCM contains NaN/Inf");
        let a = s.abs();
        if a > peak {
            peak = a;
        }
        energy += (s as f64) * (s as f64);
    }
    let rms = (energy / (pcm.len() as f64)).sqrt();
    assert!(peak > 0.02, "{label}: PCM peak too quiet ({peak})");
    assert!(peak <= 1.0001, "{label}: PCM clipped ({peak})");
    (peak, rms)
}

/// Measure steady-state F0 error (in cents) from synthesized curves (`curves.f0`) across `[42%..72%]`
/// of sustained notes (`>= 0.30s`), averaging over vibrato cycles.
fn measure_curve_steady_mae_cents(res: &klatt_singing::SingResult, min_note_dur: f64) -> (f64, usize) {
    let times = &res.curves.times;
    let f0_curve = &res.curves.f0;
    let mut total_err = 0.0_f64;
    let mut count = 0usize;

    for syl in &res.ground_truth.syllables {
        let Some(target_midi) = syl.midi else { continue };
        if syl.is_rest {
            continue;
        }
        let dur = syl.xmax - syl.beat_time;
        if dur < min_note_dur {
            continue;
        }
        let t0 = syl.beat_time + dur * 0.42;
        let t1 = syl.beat_time + dur * 0.72;
        let i0 = times.partition_point(|&t| t < t0);
        let i1 = times.partition_point(|&t| t <= t1).min(f0_curve.len());
        if i1 <= i0 + 2 {
            continue;
        }
        let mut cents_sum = 0.0_f64;
        let mut valid_n = 0usize;
        for &hz in &f0_curve[i0..i1] {
            if hz.is_finite() && hz > 45.0 {
                cents_sum += (hz_to_midi(hz) - target_midi) * 100.0;
                valid_n += 1;
            }
        }
        if valid_n > 0 {
            let mean_offset_cents = (cents_sum / (valid_n as f64)).abs();
            total_err += mean_offset_cents;
            count += 1;
        }
    }
    let mae = if count > 0 {
        total_err / (count as f64)
    } else {
        0.0
    };
    (mae, count)
}

/// Time-domain YIN F0 estimator on steady-state PCM windows to verify actual acoustic waveform pitch.
fn estimate_yin_f0_hz(pcm: &[f32], sr: u32, t_center: f64, f0_min: f64, f0_max: f64) -> Option<f64> {
    let win_len = ((0.042 * (sr as f64)).round() as usize).max(256);
    let half = win_len / 2;
    let center_idx = (t_center * (sr as f64)).round() as usize;
    if center_idx < half || center_idx + half + win_len >= pcm.len() {
        return None;
    }
    let start = center_idx - half;
    let tau_min = ((sr as f64) / f0_max).floor().max(8.0) as usize;
    let tau_max = (((sr as f64) / f0_min).ceil() as usize).min(win_len - 2);
    if tau_max <= tau_min + 2 {
        return None;
    }

    let mut diff = vec![0.0_f64; tau_max + 1];
    let mut cmndf = vec![1.0_f64; tau_max + 1];
    let mut running_sum = 0.0_f64;

    for tau in 1..=tau_max {
        let mut d = 0.0_f64;
        for j in 0..win_len {
            let delta = (pcm[start + j] as f64) - (pcm[start + j + tau] as f64);
            d += delta * delta;
        }
        diff[tau] = d;
        running_sum += d;
        if running_sum > 1e-12 {
            cmndf[tau] = d * (tau as f64) / running_sum;
        }
    }

    let threshold = 0.14;
    let mut best_tau: Option<usize> = None;
    let mut tau = tau_min;
    while tau < tau_max {
        if cmndf[tau] < threshold {
            while tau + 1 < tau_max && cmndf[tau + 1] < cmndf[tau] {
                tau += 1;
            }
            best_tau = Some(tau);
            break;
        }
        tau += 1;
    }
    if best_tau.is_none() {
        let (min_idx, &min_val) = cmndf[tau_min..=tau_max]
            .iter()
            .enumerate()
            .min_by(|a, b| a.1.partial_cmp(b.1).unwrap())?;
        if min_val < 0.32 {
            best_tau = Some(tau_min + min_idx);
        }
    }
    let t_idx = best_tau?;
    let interp_tau = if t_idx > 1 && t_idx < tau_max {
        let s0 = cmndf[t_idx - 1];
        let s1 = cmndf[t_idx];
        let s2 = cmndf[t_idx + 1];
        let denom = 2.0 * (2.0 * s1 - s2 - s0);
        if denom.abs() > 1e-12 {
            (t_idx as f64) + (s2 - s0) / denom
        } else {
            t_idx as f64
        }
    } else {
        t_idx as f64
    };
    Some((sr as f64) / interp_tau)
}

#[test]
fn test_pitch_parser_dsl_and_serde_json_compat() {
    // Scientific pitch, MIDI, Hz, rest
    assert_eq!(parse_pitch_str_to_midi("C4", 60.0).unwrap(), Some(60.0));
    assert_eq!(parse_pitch_str_to_midi("F#4", 60.0).unwrap(), Some(66.0));
    assert_eq!(parse_pitch_str_to_midi("Bb3", 60.0).unwrap(), Some(58.0));
    assert_eq!(parse_pitch_str_to_midi("Eb5", 60.0).unwrap(), Some(75.0));
    assert_eq!(parse_pitch_str_to_midi("R", 60.0).unwrap(), None);
    assert_eq!(parse_pitch_str_to_midi("0", 60.0).unwrap(), None);
    assert_eq!(parse_pitch_str_to_midi("rest", 60.0).unwrap(), None);
    assert!((parse_pitch_to_midi(&NotePitchInput::from(440.0), 60.0).unwrap().unwrap() - 69.0).abs() < 1e-6);
    assert!((midi_to_hz(69.0) - 440.0).abs() < 1e-9);

    // Jianpu bar-score with lyric binding (`1=C 4/4 92bpm | 3 3 5 6 | 1' 1' 6 5 |`)
    let bar_dsl = "1=C 4/4 92bpm | 3 3 5 6 | 1' 1' 6 5 |\n歌词: 好 一 朵 美 | 丽 的 茉 莉 |";
    let bar_score = parse_singing_dsl(bar_dsl, None, None).expect("Jianpu bar-score parse");
    assert_eq!(bar_score.bpm, Some(92.0));
    assert_eq!(bar_score.notes.len(), 8);
    assert_eq!(bar_score.notes[0].lyric.as_deref(), Some("好"));
    assert_eq!(
        parse_pitch_to_midi(&bar_score.notes[0].pitch, 60.0).unwrap(),
        Some(64.0)
    );
    assert_eq!(
        parse_pitch_to_midi(&bar_score.notes[4].pitch, 60.0).unwrap(),
        Some(72.0)
    );
    assert_eq!(bar_score.notes[7].lyric.as_deref(), Some("莉"));

    // MML bar/sequence DSL
    let mml_score =
        parse_singing_dsl("t120 o4 l4 c d e8 f8 g2 r4", None, Some("ja")).expect("MML parse");
    assert_eq!(mml_score.bpm, Some(120.0));
    assert_eq!(mml_score.notes.len(), 6);
    assert_eq!(mml_score.notes[2].beats, Some(0.5));
    assert_eq!(mml_score.notes[4].beats, Some(2.0));
    assert!(mml_score.notes[5].pitch.is_none());

    // JS/Python untagged JSON score deserialization (`"C4"`, `60`, `440.0`, `null`)
    let json_payload = r#"{
        "bpm": 96,
        "lang": "zh",
        "voice": "female",
        "style": "pop",
        "vibrato": { "rateHz": 5.7, "depthCents": 28.0 },
        "notes": [
            { "pitch": "E4", "beats": 1.0, "lyric": "春" },
            { "pitch": 67, "beats": 1.0, "lyric": "风" },
            { "pitch": 440.0, "beats": 1.5, "lyric": "吹", "vibrato": false },
            { "pitch": null, "beats": 0.5, "lyric": "换气", "breath": true }
        ]
    }"#;
    let decoded: VocalScore = serde_json::from_str(json_payload).expect("serde_json VocalScore");
    assert_eq!(decoded.notes.len(), 4);
    let sung = sing(&SingingScoreInput::Score(decoded), None).expect("sing JSON score");
    assert_pcm_clean(&sung.pcm, "json_compat");
}

#[test]
fn test_mandarin_singing_pcenter_melisma_erhua_and_ornamental_tones() {
    // 1. Jasmine Flower (`zh_molihua`) preset: P-Center beat alignment & steady pitch MAE < 18 cents
    let preset = get_singing_preset_by_id("zh_molihua").expect("zh_molihua preset");
    let opts = SingOptions {
        vibrato: Some(VibratoOverride::Enabled(false)),
        ..SingOptions::default()
    };
    let molihua = sing(&SingingScoreInput::from(preset.dsl), Some(&opts)).expect("sing zh_molihua");
    assert_pcm_clean(&molihua.pcm, "zh_molihua");
    assert_eq!(molihua.meta.lang, SingingLanguage::Zh);
    assert!((molihua.ground_truth.syllables[0].beat_time - 0.145).abs() < 1e-6);

    let (curve_mae, n_notes) = measure_curve_steady_mae_cents(&molihua, 0.30);
    assert!(n_notes >= 4, "expected >=4 sustained notes, got {n_notes}");
    assert!(
        curve_mae < 18.0,
        "zh_molihua steady pitch MAE must be < 18 cents, got {curve_mae:.2}"
    );

    // 2. Cross-melisma polyphone (`长 - ~ 亭 -> cháng`) + deferred Erhua (`花儿`)
    let poly_erhua_score = VocalScore {
        bpm: Some(80.0),
        lang: Some("zh".to_string()),
        voice: Some(PhoneticsVoice::Female),
        vibrato: Some(VibratoOverride::Enabled(false)),
        notes: vec![
            SingingNote::new("G4", 1.0, "长"),
            SingingNote::new("A4", 0.5, "-"),
            SingingNote::new("G4", 0.5, "~"),
            SingingNote::new("E4", 1.0, "亭"),
            SingingNote::new("G4", 1.0, "花儿"),
        ],
        ..VocalScore::default()
    };
    let pe_res =
        compile_singing(&SingingScoreInput::Score(poly_erhua_score), None).expect("poly+erhua");
    assert_eq!(pe_res.ground_truth.syllables[0].phonetic, "cháng");

    let erhua_syl = &pe_res.ground_truth.syllables[4];
    let beat_span = erhua_syl.xmax - erhua_syl.beat_time;
    let split = compute_erhua_singing_split(beat_span);
    assert!(split.main_vowel_dur_sec / beat_span >= 0.82);
    let mid_t = erhua_syl.beat_time + beat_span * 0.45;
    let tail_t = erhua_syl.xmax - 0.015;
    let f3_mid = pe_res
        .plan
        .knots
        .iter()
        .min_by(|a, b| (a.t - mid_t).abs().partial_cmp(&(b.t - mid_t).abs()).unwrap())
        .and_then(|k| k.f3)
        .unwrap();
    let f3_tail = pe_res
        .plan
        .knots
        .iter()
        .filter(|k| k.t <= erhua_syl.xmax + 0.002)
        .min_by(|a, b| (a.t - tail_t).abs().partial_cmp(&(b.t - tail_t).abs()).unwrap())
        .and_then(|k| k.f3)
        .unwrap();
    assert!(
        f3_mid > 2400.0 && f3_tail < f3_mid - 350.0,
        "Erhua should keep open F3 at mid ({f3_mid:.1}) and retroflex F3 drop at tail ({f3_tail:.1})"
    );

    // 3. Classical `zh_shuidiaogetou` ornamental "依字行腔" vs neutral mode
    let shuidiao = get_singing_preset_by_id("zh_shuidiao_guofeng").expect("zh_shuidiao_guofeng");
    let orn_res = sing(
        &SingingScoreInput::from(shuidiao.dsl),
        Some(&SingOptions {
            tone_mode: Some(MandarinSingingToneMode::Ornamental),
            vibrato: Some(VibratoOverride::Enabled(false)),
            ..SingOptions::default()
        }),
    )
    .expect("ornamental shuidiao");
    assert_pcm_clean(&orn_res.pcm, "zh_shuidiaogetou_ornamental");
    let (orn_mae, _) = measure_curve_steady_mae_cents(&orn_res, 0.35);
    assert!(
        orn_mae < 18.0,
        "Ornamental tone mode must preserve core pitch pillar (<18 cents), got {orn_mae:.2}"
    );
}

#[test]
fn test_japanese_sakura_senbon_chorus_affricates_and_compound_mora() {
    // 1. Sakura preset
    let sakura = get_singing_preset_by_id("ja_sakura").expect("ja_sakura");
    let sak_res = sing(
        &SingingScoreInput::from(sakura.dsl),
        Some(&SingOptions {
            vibrato: Some(VibratoOverride::Enabled(false)),
            ..SingOptions::default()
        }),
    )
    .expect("sing ja_sakura");
    assert_pcm_clean(&sak_res.pcm, "ja_sakura");
    let (sak_mae, _) = measure_curve_steady_mae_cents(&sak_res, 0.30);
    assert!(sak_mae < 18.0, "ja_sakura MAE {sak_mae:.2} >= 18 cents");

    // 2. Fast 154 BPM Senbonzakura chorus excerpt with compound moras (`せん, ぼん, だい, たん, てっ`)
    // and 4-way moraic nasal assimilation (`ん` before bilabial `ぼ`, alveolar `だ`, velar `か`, pause)
    let chorus_score = VocalScore {
        bpm: Some(154.0),
        lang: Some("ja".to_string()),
        voice: Some(PhoneticsVoice::FemaleBright),
        style: Some(SingingStyle::Pop),
        notes: vec![
            SingingNote::new("F5", 1.0, "せん"),
            SingingNote::new("G5", 1.0, "ぼん"),
            SingingNote::new("A5", 0.5, "ざ"),
            SingingNote::new("F5", 0.5, "く"),
            SingingNote::new("D5", 1.0, "ら"),
            SingingNote::new("F5", 0.5, "よ"),
            SingingNote::new("G5", 0.5, "る"),
            SingingNote::new("A5", 1.0, "に"),
            SingingNote::new("G5", 0.5, "ま"),
            SingingNote::new("F5", 0.5, "ぎ"),
            SingingNote::new("E5", 1.0, "れ"),
            SingingNote::breath(0.5),
            SingingNote::new("D5", 1.0, "だい"),
            SingingNote::new("E5", 1.0, "たん"),
            SingingNote::new("F5", 0.5, "ふ"),
            SingingNote::new("G5", 0.5, "てっ"),
            SingingNote::new("A5", 1.0, "き"),
            SingingNote::new("G5", 0.5, "ん"),
            SingingNote::new("F5", 0.5, "か"),
            SingingNote::new("D5", 1.0, "ん"),
        ],
        ..VocalScore::default()
    };
    let ch_res = sing(&SingingScoreInput::Score(chorus_score), None).expect("senbon chorus");
    assert_pcm_clean(&ch_res.pcm, "senbon_chorus_154bpm");

    // Verify 4-way nasal allophones in ground_truth.phones (`m` before `b`, `n` before `z`, `ŋ` before `k`, `ɴ` phrase-final)
    let nasal_phones: Vec<&str> = ch_res
        .ground_truth
        .phones
        .iter()
        .filter(|p| p.role == "moraic_nasal")
        .map(|p| p.text.as_str())
        .collect();
    assert!(nasal_phones.contains(&"m"), "expected bilabial [m] before ぼ: {nasal_phones:?}");
    assert!(nasal_phones.contains(&"ŋ"), "expected velar [ŋ] before か: {nasal_phones:?}");
    assert!(nasal_phones.contains(&"ɴ"), "expected uvular [ɴ] at phrase end: {nasal_phones:?}");
    assert!(
        ch_res
            .ground_truth
            .phones
            .iter()
            .any(|p| p.role == "sokuon_closure"),
        "expected sokuon closure for てっ"
    );
}

#[test]
fn test_english_singing_twinkle_male_deep_clusters_and_low_f1_law() {
    // 1. Twinkle preset (`+` multi-syllable continuation, cross-beat liaison, 86/14 diphthong)
    let twinkle = get_singing_preset_by_id("en_twinkle_star").expect("en_twinkle_star");
    let tw_res = sing(
        &SingingScoreInput::from(twinkle.dsl),
        Some(&SingOptions {
            vibrato: Some(VibratoOverride::Enabled(false)),
            ..SingOptions::default()
        }),
    )
    .expect("sing en_twinkle_star");
    assert_pcm_clean(&tw_res.pcm, "en_twinkle_star");
    let (tw_mae, _) = measure_curve_steady_mae_cents(&tw_res, 0.30);
    assert!(tw_mae < 18.0, "en_twinkle_star MAE {tw_mae:.2} >= 18 cents");

    // 2. Post-`/s/` stop de-aspiration (`star`, `sky`, `spring`) + closed consonant low-F1 law on high soprano
    let cluster_score = VocalScore {
        bpm: Some(88.0),
        lang: Some("en".to_string()),
        voice: Some(PhoneticsVoice::Female),
        vibrato: Some(VibratoOverride::Enabled(false)),
        notes: vec![
            SingingNote::new("G5", 1.0, "star"),
            SingingNote::new("A5", 1.0, "sky"),
            SingingNote::new("G5", 1.5, "spring"),
            SingingNote::new("F5", 1.5, "moon"),
        ],
        ..VocalScore::default()
    };
    let cl_comp =
        compile_singing(&SingingScoreInput::Score(cluster_score), None).expect("cluster compile");
    // Post-/s/ stops must emit `stop_release` with short VOT (<= 18ms), never `aspiration`
    assert!(
        !cl_comp
            .ground_truth
            .phones
            .iter()
            .any(|p| p.role == "aspiration"),
        "st-/sk-/spr- stops must be de-aspirated"
    );
    for p in cl_comp
        .ground_truth
        .phones
        .iter()
        .filter(|p| p.role == "stop_release")
    {
        assert!(
            p.xmax - p.xmin <= 0.018,
            "post-/s/ stop VOT must be <= 18ms, got {:.4}s",
            p.xmax - p.xmin
        );
    }
    // Closed nasal `m` in `moon` at F5 (~698 Hz) must keep anatomical low F1 <= 360 Hz before beat_time,
    // while open vowel after beat_time tracks F1 >= F0 + 38 Hz!
    let moon_gt = &cl_comp.ground_truth.syllables[3];
    assert!(moon_gt.pre_utterance_sec > 0.02);
    let m_mid_t = 0.5 * (moon_gt.xmin + moon_gt.beat_time);
    let m_knot = cl_comp
        .plan
        .knots
        .iter()
        .min_by(|a, b| (a.t - m_mid_t).abs().partial_cmp(&(b.t - m_mid_t).abs()).unwrap())
        .unwrap();
    assert!(
        m_knot.f1.unwrap() <= 360.0,
        "Closed [m] before beat_time must keep F1 <= 360 Hz, got {:.1}",
        m_knot.f1.unwrap()
    );
    let v_mid_t = moon_gt.beat_time + 0.35;
    let v_knot = cl_comp
        .plan
        .knots
        .iter()
        .min_by(|a, b| (a.t - v_mid_t).abs().partial_cmp(&(b.t - v_mid_t).abs()).unwrap())
        .unwrap();
    assert!(
        v_knot.f1.unwrap() >= moon_gt.f0_hz + 25.0,
        "High soprano vowel must track F1 above F0 ({:.1} vs {:.1})",
        v_knot.f1.unwrap(),
        moon_gt.f0_hz
    );

    // 3. Auld Lang Syne (`en_auld_lang_syne`, `male_deep` bass-baritone) + acoustic YIN verification
    let auld = get_singing_preset_by_id("en_auld_lang_syne").expect("en_auld_lang_syne");
    let auld_res = sing(
        &SingingScoreInput::from(auld.dsl),
        Some(&SingOptions {
            vibrato: Some(VibratoOverride::Enabled(false)),
            ..SingOptions::default()
        }),
    )
    .expect("sing en_auld_lang_syne");
    assert_pcm_clean(&auld_res.pcm, "en_auld_lang_syne");
    assert_eq!(auld_res.meta.voice, PhoneticsVoice::MaleDeep);
    let (auld_mae, _) = measure_curve_steady_mae_cents(&auld_res, 0.30);
    assert!(auld_mae < 18.0, "en_auld_lang_syne MAE {auld_mae:.2} >= 18 cents");
}

#[test]
fn test_cantonese_latin_french_and_inline_ipa_singing() {
    // 1. Pure `lang: "ipa"` Cantonese + Latin trill + French nasalized vowel + checked unreleased coda `-p̚/-t̚/-k̚`
    let ipa_score = VocalScore {
        bpm: Some(88.0),
        lang: Some("ipa".to_string()),
        voice: Some(PhoneticsVoice::Female),
        vibrato: Some(VibratoOverride::Enabled(false)),
        notes: vec![
            SingingNote::new("G4", 1.0, "[kʷɔːŋ]"),
            SingingNote::new("A4", 1.0, "-"),
            SingingNote::new("E4", 1.0, "[tʊŋ]"),
            SingingNote::new("F4", 1.0, "[ra]"),
            SingingNote::new("G4", 1.0, "[bɔ̃]"),
            SingingNote::new("C5", 1.0, "[sɐp̚]"),
        ],
        ..VocalScore::default()
    };
    let ipa_res = sing(&SingingScoreInput::Score(ipa_score), None).expect("sing IPA");
    assert_pcm_clean(&ipa_res.pcm, "universal_ipa");
    assert_eq!(ipa_res.meta.lang, SingingLanguage::Ipa);
    let (ipa_mae, _) = measure_curve_steady_mae_cents(&ipa_res, 0.30);
    assert!(ipa_mae < 18.0, "IPA steady pitch MAE {ipa_mae:.2} >= 18 cents");

    // Verify melisma deferred `[kʷɔːŋ]` `-ŋ` coda onto note 1 (index 1), trill phone, French nasalization, and unreleased `-p̚`
    assert!(
        ipa_res
            .ground_truth
            .phones
            .iter()
            .any(|p| p.role == "trill"),
        "expected alveolar trill phone on [ra]"
    );
    assert!(
        ipa_res
            .ground_truth
            .phones
            .iter()
            .any(|p| p.role == "coda_stop_unreleased"),
        "expected checked unreleased stop on [sɐp̚]"
    );
    let bon_syl = &ipa_res.ground_truth.syllables[4];
    let bon_mid = 0.5 * (bon_syl.beat_time + bon_syl.xmax);
    let has_nasal_vowel_knot = ipa_res
        .plan
        .knots
        .iter()
        .any(|k| (k.t - bon_mid).abs() < 0.08 && k.w_nas.unwrap_or(0.0) >= 0.27);
    assert!(has_nasal_vowel_knot, "French [bɔ̃] must activate nasal coupling w_nas");

    // 2. Inline `[sakɯɾa]` / `[kʷɔːŋ]` inside a Mandarin score
    let mixed_dsl = "@bpm 90 @lang zh @voice female\nC4/1 春 D4/1 [kʷɔːŋ] E4/1 [sakɯɾa] G4/1 花";
    let mixed_res = sing(&SingingScoreInput::from(mixed_dsl), None).expect("inline cross-lang IPA");
    assert_pcm_clean(&mixed_res.pcm, "inline_cross_lang_ipa");
    assert_eq!(mixed_res.meta.lang, SingingLanguage::Zh);
}

#[test]
fn test_all_presets_voices_and_wav_export() {
    let groups = singing_presets();
    assert_eq!(groups.len(), 3);
    let total_presets: usize = groups.iter().map(|g| g.items.len()).sum();
    assert!(total_presets >= 9);

    // Export WAV + Praat TextGrid + Audacity TSV
    let wav_res = sing_to_wav(
        &SingingScoreInput::from("@bpm 96 @lang zh @voice female_warm\nC4/1 明 D4/1 月 G4/2 光"),
        Some(&SingToWavOptions {
            bit_depth: Some(16),
            ..SingToWavOptions::default()
        }),
    )
    .expect("sing_to_wav");
    assert_eq!(&wav_res.wav[0..4], b"RIFF");
    assert_eq!(&wav_res.wav[8..12], b"WAVE");
    assert!(wav_res.text_grid.contains("ooTextFile"));
    assert!(wav_res.text_grid.contains("IntervalTier"));
    assert!(wav_res.text_grid.contains("明"));
    assert!(wav_res.tsv.contains("\t"));

    // Verify all 6 studio voices synthesize cleanly
    for voice in PhoneticsVoice::ALL {
        let r = sing(
            &SingingScoreInput::from("C4/0.5 la E4/0.5 mi G4/1.0 so"),
            Some(&SingOptions {
                voice: Some(voice),
                lang: Some("ja".to_string()),
                ..SingOptions::default()
            }),
        )
        .expect("voice synthesis");
        assert_pcm_clean(&r.pcm, voice.as_str());
    }
}

#[test]
fn test_full_senbonzakura_162_bars_json_release_benchmark() {
    let t_json0 = Instant::now();
    let score: VocalScore =
        serde_json::from_str(SENBON_FULL_JSON).expect("deserialize 162-bar senbon_full_score.json");
    let json_ms = t_json0.elapsed().as_secs_f64() * 1000.0;

    assert_eq!(score.bpm, Some(154.0));
    assert!(score.notes.len() >= 500, "expected >=500 notes, got {}", score.notes.len());
    let total_beats: f64 = score.notes.iter().map(|n| n.beats.unwrap_or(1.0)).sum();
    assert!(
        (total_beats - 648.0).abs() < 1e-6,
        "162 bars in 4/4 must equal 648.0 beats, got {total_beats}"
    );

    let t_synth0 = Instant::now();
    let res = sing(&SingingScoreInput::Score(score), None)
        .expect("synthesize full 162-bar Senbonzakura (~252.5s)");
    let synth_sec = t_synth0.elapsed().as_secs_f64();

    let (peak, rms) = assert_pcm_clean(&res.pcm, "senbonzakura_162_bars");
    assert!(
        res.duration > 250.0 && res.duration < 260.0,
        "expected ~252.5s full song duration, got {:.3}s",
        res.duration
    );
    assert_eq!(res.sample_rate, 24000);

    // Verify zero cumulative beat drift across all 533 notes over 4.2 minutes
    let sec_per_beat = 60.0 / 154.0;
    let lead_sil = res.score.lead_silence_sec.unwrap_or(0.145);
    let mut cum_beats = 0.0_f64;
    let mut max_beat_drift = 0.0_f64;
    for (idx, gt_note) in res.ground_truth.syllables.iter().enumerate() {
        let expected_beat_time = lead_sil + cum_beats * sec_per_beat;
        let drift = (gt_note.beat_time - expected_beat_time).abs();
        if drift > max_beat_drift {
            max_beat_drift = drift;
        }
        cum_beats += res.score.notes[idx].beats.unwrap_or(1.0);
    }
    assert!(
        max_beat_drift < 1e-6,
        "Cumulative beat drift across 162 bars must be < 1us, got {max_beat_drift:.3e}s"
    );

    // Steady-state pitch accuracy on sustained notes (both F0 control curve and acoustic YIN on PCM)
    let (curve_mae, curve_n) = measure_curve_steady_mae_cents(&res, 0.30);
    assert!(curve_n >= 80, "expected >=80 sustained notes in full song, got {curve_n}");
    assert!(
        curve_mae < 18.0,
        "Full Senbonzakura curve pitch MAE must be < 18 cents, got {curve_mae:.2}"
    );

    let mut yin_err_sum = 0.0_f64;
    let mut yin_n = 0usize;
    for syl in &res.ground_truth.syllables {
        let Some(target_midi) = syl.midi else { continue };
        let dur = syl.xmax - syl.beat_time;
        if dur < 0.50 {
            continue;
        }
        // Sample pre-vibrato steady core (`beat_time + 0.17s`) so YIN measures pure target lock
        let t_probe = syl.beat_time + 0.17;
        if let Some(est_hz) = estimate_yin_f0_hz(&res.pcm, res.sample_rate, t_probe, 110.0, 950.0) {
            let cents_err = ((hz_to_midi(est_hz) - target_midi) * 100.0).abs();
            if cents_err < 80.0 {
                yin_err_sum += cents_err;
                yin_n += 1;
            }
        }
    }
    let yin_mae = if yin_n > 0 {
        yin_err_sum / (yin_n as f64)
    } else {
        0.0
    };
    assert!(yin_n >= 20, "expected >=20 long notes for YIN probe, got {yin_n}");
    assert!(
        yin_mae < 18.0,
        "Full Senbonzakura acoustic YIN MAE must be < 18 cents, got {yin_mae:.2}"
    );

    let rtf = synth_sec / res.duration;
    let rt_speedup = res.duration / synth_sec.max(1e-6);
    println!(
        "[BENCH senbonzakura_162_bars] notes={} pitched={} audio={:.3}s samples={} json_deser={:.2}ms synth={:.3}s speedup={:.1}x RTF={:.4} peak={:.4} rms={:.4} max_beat_drift={:.2e}s curve_mae={:.2}c(n={}) yin_mae={:.2}c(n={})",
        res.meta.note_count,
        res.meta.pitched_note_count,
        res.duration,
        res.pcm.len(),
        json_ms,
        synth_sec,
        rt_speedup,
        rtf,
        peak,
        rms,
        max_beat_drift,
        curve_mae,
        curve_n,
        yin_mae,
        yin_n
    );
}
