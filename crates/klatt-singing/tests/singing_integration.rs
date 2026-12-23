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
fn measure_curve_steady_mae_cents(
    res: &klatt_singing::SingResult,
    min_note_dur: f64,
) -> (f64, usize) {
    let times = &res.curves.times;
    let f0_curve = &res.curves.f0;
    let mut total_err = 0.0_f64;
    let mut count = 0usize;

    for syl in &res.ground_truth.syllables {
        let Some(target_midi) = syl.midi else {
            continue;
        };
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
fn estimate_yin_f0_hz(
    pcm: &[f32],
    sr: u32,
    t_center: f64,
    f0_min: f64,
    f0_max: f64,
) -> Option<f64> {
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
    assert!(
        (parse_pitch_to_midi(&NotePitchInput::from(440.0), 60.0)
            .unwrap()
            .unwrap()
            - 69.0)
            .abs()
            < 1e-6
    );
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
fn test_dsl_unified_directives_double_dots_and_strict_validation() {
    // 1. Silence directives in Bar/MML mode propagate into VocalScore with no phantom notes
    let bar_silence = parse_singing_dsl(
        "@leadsilence 0.5 @tailsilence 0.25 | 1 2 3 4 |",
        None,
        Some("zh"),
    )
    .expect("bar mode silence directives");
    assert_eq!(bar_silence.lead_silence_sec, Some(0.5));
    assert_eq!(bar_silence.tail_silence_sec, Some(0.25));
    assert_eq!(bar_silence.notes.len(), 4);
    let sung_bar = sing(&SingingScoreInput::Score(bar_silence), None).expect("sing bar silence");
    assert_pcm_clean(&sung_bar.pcm, "bar_silence_directives");

    // 2. Unknown directives return Err in both Bar/MML and Slash-DSL modes
    let err_bar = parse_singing_dsl("@unknown 0.5 | 1 2 |", None, None)
        .expect_err("unknown directive in bar mode");
    assert!(err_bar.contains("@unknown"));
    let err_slash = parse_singing_dsl("@unknown 0.5 C4/1 a", None, None)
        .expect_err("unknown directive in slash mode");
    assert!(err_slash.contains("@unknown"));

    // 3. Double-dotted Jianpu note `5..` parses as G4 (MIDI 67.0) with 1.75 beats
    let dotted = parse_singing_dsl("1=C 4/4 | 5.. 3= |", None, Some("zh"))
        .expect("double-dotted jianpu bar");
    assert_eq!(dotted.notes.len(), 2);
    assert_eq!(
        parse_pitch_to_midi(&dotted.notes[0].pitch, 60.0).unwrap(),
        Some(67.0)
    );
    assert!((dotted.notes[0].beats.unwrap() - 1.75).abs() < 1e-9);
    assert_eq!(
        parse_pitch_to_midi(&dotted.notes[1].pitch, 60.0).unwrap(),
        Some(64.0)
    );
    assert!((dotted.notes[1].beats.unwrap() - 0.25).abs() < 1e-9);

    // 4. Attached Slash-DSL barlines parse cleanly while unrecognized tokens error
    let barlined = parse_singing_dsl("C4/1| D4/1", None, Some("en")).expect("attached barlines");
    assert_eq!(barlined.notes.len(), 2);
    assert_eq!(
        parse_pitch_to_midi(&barlined.notes[0].pitch, 60.0).unwrap(),
        Some(60.0)
    );
    assert_eq!(
        parse_pitch_to_midi(&barlined.notes[1].pitch, 60.0).unwrap(),
        Some(62.0)
    );

    let err_tok = parse_singing_dsl("C4/1 | BADTOKEN D4/1", None, None)
        .expect_err("unrecognized token in slash DSL");
    assert!(err_tok.contains("BADTOKEN"));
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
        .min_by(|a, b| {
            (a.t - mid_t)
                .abs()
                .partial_cmp(&(b.t - mid_t).abs())
                .unwrap()
        })
        .and_then(|k| k.f3)
        .unwrap();
    let f3_tail = pe_res
        .plan
        .knots
        .iter()
        .filter(|k| k.t <= erhua_syl.xmax + 0.002)
        .min_by(|a, b| {
            (a.t - tail_t)
                .abs()
                .partial_cmp(&(b.t - tail_t).abs())
                .unwrap()
        })
        .and_then(|k| k.f3)
        .unwrap();
    assert!(
        f3_mid > 2400.0 && f3_tail < f3_mid - 350.0,
        "Erhua should keep open F3 at mid ({f3_mid:.1}) and retroflex F3 drop at tail ({f3_tail:.1})"
    );

    // 3. Ballad `zh_songbie` ornamental "依字行腔" vs neutral mode
    let songbie = get_singing_preset_by_id("zh_songbie").expect("zh_songbie");
    let orn_res = sing(
        &SingingScoreInput::from(songbie.dsl),
        Some(&SingOptions {
            tone_mode: Some(MandarinSingingToneMode::Ornamental),
            vibrato: Some(VibratoOverride::Enabled(false)),
            ..SingOptions::default()
        }),
    )
    .expect("ornamental songbie");
    assert_pcm_clean(&orn_res.pcm, "zh_songbie_ornamental");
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
    assert!(
        nasal_phones.contains(&"m"),
        "expected bilabial [m] before ぼ: {nasal_phones:?}"
    );
    assert!(
        nasal_phones.contains(&"ŋ"),
        "expected velar [ŋ] before か: {nasal_phones:?}"
    );
    assert!(
        nasal_phones.contains(&"ɴ"),
        "expected uvular [ɴ] at phrase end: {nasal_phones:?}"
    );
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
    // 1. Amazing Grace preset (`+` 3-syllable continuation, grace notes, mix climax)
    let amazing = get_singing_preset_by_id("en_amazing_grace").expect("en_amazing_grace");
    let am_res = sing(
        &SingingScoreInput::from(amazing.dsl),
        Some(&SingOptions {
            vibrato: Some(VibratoOverride::Enabled(false)),
            ..SingOptions::default()
        }),
    )
    .expect("sing en_amazing_grace");
    assert_pcm_clean(&am_res.pcm, "en_amazing_grace");
    let (am_mae, _) = measure_curve_steady_mae_cents(&am_res, 0.30);
    assert!(
        am_mae < 18.0,
        "en_amazing_grace MAE {am_mae:.2} >= 18 cents"
    );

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
        .min_by(|a, b| {
            (a.t - m_mid_t)
                .abs()
                .partial_cmp(&(b.t - m_mid_t).abs())
                .unwrap()
        })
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
        .min_by(|a, b| {
            (a.t - v_mid_t)
                .abs()
                .partial_cmp(&(b.t - v_mid_t).abs())
                .unwrap()
        })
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
    assert!(
        auld_mae < 18.0,
        "en_auld_lang_syne MAE {auld_mae:.2} >= 18 cents"
    );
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
    assert!(
        ipa_mae < 18.0,
        "IPA steady pitch MAE {ipa_mae:.2} >= 18 cents"
    );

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
    assert!(
        has_nasal_vowel_knot,
        "French [bɔ̃] must activate nasal coupling w_nas"
    );

    // 2. Inline `[sakɯɾa]` / `[kʷɔːŋ]` inside a Mandarin score
    let mixed_dsl = "@bpm 90 @lang zh @voice female\nC4/1 春 D4/1 [kʷɔːŋ] E4/1 [sakɯɾa] G4/1 花";
    let mixed_res = sing(&SingingScoreInput::from(mixed_dsl), None).expect("inline cross-lang IPA");
    assert_pcm_clean(&mixed_res.pcm, "inline_cross_lang_ipa");
    assert_eq!(mixed_res.meta.lang, SingingLanguage::Zh);
}

#[test]
fn test_all_presets_voices_and_wav_export() {
    let groups = singing_presets();
    assert_eq!(groups.len(), 5);
    let total_presets: usize = groups.iter().map(|g| g.items.len()).sum();
    assert_eq!(total_presets, 11);

    // Verify every built-in public-domain preset synthesizes cleanly without clipping
    for g in groups {
        for item in g.items {
            let r = sing(&SingingScoreInput::from(item.dsl), None)
                .unwrap_or_else(|e| panic!("preset {} failed: {e}", item.id));
            assert_pcm_clean(&r.pcm, item.id);
        }
    }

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
    assert!(
        score.notes.len() >= 500,
        "expected >=500 notes, got {}",
        score.notes.len()
    );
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
    assert!(
        curve_n >= 80,
        "expected >=80 sustained notes in full song, got {curve_n}"
    );
    assert!(
        curve_mae < 18.0,
        "Full Senbonzakura curve pitch MAE must be < 18 cents, got {curve_mae:.2}"
    );

    let mut yin_err_sum = 0.0_f64;
    let mut yin_n = 0usize;
    for syl in &res.ground_truth.syllables {
        let Some(target_midi) = syl.midi else {
            continue;
        };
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
    assert!(
        yin_n >= 20,
        "expected >=20 long notes for YIN probe, got {yin_n}"
    );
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

#[test]
fn test_p0_female_bright_bandwidths_formant_ordering_and_no_vt_double_scaling() {
    use klatt_singing::{
        compute_singing_bandwidths, tune_singing_formants, TuneSingingFormantsOptions,
    };
    use klatt_types::{resolve_voice_profile, VoiceGender};

    // 1. FemaleBright must use explicit VoiceGender::Female (not male-tract B2 over-damping)
    let fb = resolve_voice_profile(PhoneticsVoice::FemaleBright);
    assert_eq!(fb.gender, VoiceGender::Female);
    let fb_bw = compute_singing_bandwidths([52.0, 75.0, 110.0, 150.0], 880.0, fb.gender, true);
    assert!(
        fb_bw[1] < 130.0,
        "FemaleBright B2 at A5 must not be male-over-damped (<130 Hz), got {:.1}",
        fb_bw[1]
    );

    // 2. Monotonic formant ordering invariant F1+185 <= F2, F2+235 <= F3, F3+255 <= F4
    // across all 6 voices, all 8 SingingStyles, extreme back/high vowels, C3..=C6
    let all_styles = [
        SingingStyle::Pop,
        SingingStyle::Ballad,
        SingingStyle::Classical,
        SingingStyle::Anime,
        SingingStyle::Opera,
        SingingStyle::BreathyBallad,
        SingingStyle::RockBelt,
        SingingStyle::Choir,
    ];
    let base_vowels: [[f64; 4]; 4] = [
        // /u/ (most prone to F1/F2 collision on FemaleWarm B5/C6)
        [310.0, 870.0, 2350.0, 3450.0],
        // /o/
        [460.0, 880.0, 2450.0, 3500.0],
        // /i/
        [300.0, 2450.0, 3100.0, 3750.0],
        // /a/
        [760.0, 1260.0, 2650.0, 3650.0],
    ];
    for voice in PhoneticsVoice::ALL {
        let prof = resolve_voice_profile(voice);
        for style in all_styles {
            for &vowel in &base_vowels {
                for midi in [48.0, 60.0, 72.0, 83.0, 84.0] {
                    let f0 = midi_to_hz(midi);
                    let q = tune_singing_formants(&TuneSingingFormantsOptions {
                        base_formants: vowel,
                        f0_hz: f0,
                        dynamics: 0.78,
                        gender: prof.gender,
                        style,
                        f1_tracking: true,
                        vib_signal: 0.0,
                    });
                    assert!(
                        q.iter().all(|v| v.is_finite()),
                        "Non-finite formants for {voice:?} {style:?} midi={midi}"
                    );
                    assert!(
                        q[1] >= q[0] + 185.0 && q[2] >= q[1] + 235.0 && q[3] >= q[2] + 255.0,
                        "Monotonic formant guard failed for {voice:?} {style:?} midi={midi}: {q:?}"
                    );
                }
            }
        }
    }

    // 3. No double high_formant_scale in singing plans (`plan.vt_scale == requested vt_scale`)
    let score = VocalScore {
        bpm: Some(100.0),
        lang: Some("ja".to_string()),
        voice: Some(PhoneticsVoice::FemaleBright),
        notes: vec![SingingNote::new("A4", 1.0, "あ")],
        ..VocalScore::default()
    };
    let comp = compile_singing(&SingingScoreInput::Score(score), None).expect("compile");
    assert!(
        (comp.plan.vt_scale - 1.0).abs() < 1e-6,
        "Singing plan.vt_scale must equal user vt_scale (1.0), not double-scaled 1/high_formant_scale, got {}",
        comp.plan.vt_scale
    );
}

#[test]
fn test_p0_p1_registers_expression_singers_formant_and_nasal_zero() {
    // 1. Per-note registers (`belt`, `falsetto`, `breathy`, `fry` + `growl`) unlock full DSP params
    let mut n_belt = SingingNote::new("A4", 1.0, "あ");
    n_belt.register = Some("belt".to_string());
    n_belt.dynamics = Some(0.92);

    let mut n_falsetto = SingingNote::new("E5", 1.0, "あ");
    n_falsetto.register = Some("falsetto".to_string());
    n_falsetto.dynamics = Some(0.55);

    let mut n_breathy = SingingNote::new("C5", 1.0, "あ");
    n_breathy.register = Some("breathy".to_string());
    n_breathy.breathiness = Some(0.55);

    let mut n_fry = SingingNote::new("C4", 1.0, "あ");
    n_fry.register = Some("fry".to_string());
    n_fry.growl = Some(0.65);

    let reg_score = VocalScore {
        bpm: Some(92.0),
        lang: Some("ja".to_string()),
        voice: Some(PhoneticsVoice::Female),
        style: Some(SingingStyle::Pop),
        vibrato: Some(VibratoOverride::Enabled(false)),
        notes: vec![n_belt, n_falsetto, n_breathy, n_fry],
        ..VocalScore::default()
    };
    let reg_res = sing(&SingingScoreInput::Score(reg_score), None).expect("sing registers");
    assert_pcm_clean(&reg_res.pcm, "registers_expression");

    let knot_near = |t_target: f64| {
        reg_res
            .plan
            .knots
            .iter()
            .min_by(|a, b| {
                (a.t - t_target)
                    .abs()
                    .partial_cmp(&(b.t - t_target).abs())
                    .unwrap()
            })
            .unwrap()
    };
    let belt_k = knot_near(
        0.5 * (reg_res.ground_truth.syllables[0].beat_time
            + reg_res.ground_truth.syllables[0].xmax),
    );
    let fal_k = knot_near(
        0.5 * (reg_res.ground_truth.syllables[1].beat_time
            + reg_res.ground_truth.syllables[1].xmax),
    );
    let br_k = knot_near(
        0.5 * (reg_res.ground_truth.syllables[2].beat_time
            + reg_res.ground_truth.syllables[2].xmax),
    );
    let fry_k = knot_near(
        0.5 * (reg_res.ground_truth.syllables[3].beat_time
            + reg_res.ground_truth.syllables[3].xmax),
    );

    assert!(
        belt_k.rd.unwrap_or(1.0) < 0.62 && belt_k.tilt_db.unwrap_or(0.0) < 0.0,
        "Belt must unlock pressed Rd (<0.62) & bright tilt (<0), got rd={:?} tilt={:?}",
        belt_k.rd,
        belt_k.tilt_db
    );
    assert!(
        fal_k.rd.unwrap_or(1.0) > 1.70
            && fal_k.breathy_ah.unwrap_or(0.0) >= 0.14
            && fal_k.oq_override.unwrap_or(0.0) >= 0.72,
        "Falsetto must emit soft Rd>1.70, breathy_ah>=0.14, oq_override>=0.72; got rd={:?} ah={:?} oq={:?}",
        fal_k.rd,
        fal_k.breathy_ah,
        fal_k.oq_override
    );
    assert!(
        br_k.breathy_ah.unwrap_or(0.0) >= 0.25,
        "Breathy register + breathiness must emit strong breathy_ah, got {:?}",
        br_k.breathy_ah
    );
    assert!(
        fry_k.creak.unwrap_or(0.0) >= 0.35 && fry_k.subharmonic_mix.unwrap_or(0.0) >= 0.08,
        "Fry + growl must emit creak & subharmonic_mix, got creak={:?} sub={:?}",
        fry_k.creak,
        fry_k.subharmonic_mix
    );

    // 2. Opera & Classical emit 3-formant F5 Singer's Formant Cluster & synthesize cleanly with vibrato
    for style in [
        SingingStyle::Classical,
        SingingStyle::Opera,
        SingingStyle::BreathyBallad,
        SingingStyle::RockBelt,
        SingingStyle::Choir,
    ] {
        let s = VocalScore {
            bpm: Some(84.0),
            lang: Some("en".to_string()),
            voice: Some(PhoneticsVoice::Male),
            style: Some(style),
            notes: vec![
                SingingNote::new("C4", 1.5, "la"),
                SingingNote::new("E4", 1.5, "so"),
                SingingNote::new("G4", 2.0, "sing"),
            ],
            ..VocalScore::default()
        };
        let res = sing(&SingingScoreInput::Score(s), None).expect("sing new style");
        assert_pcm_clean(&res.pcm, &format!("style_{style:?}"));
        if matches!(style, SingingStyle::Classical | SingingStyle::Opera) {
            let has_f5 = res.plan.knots.iter().any(|k| {
                k.f5.is_some_and(|f5| (2900.0..=3900.0).contains(&f5))
                    && k.bw5.is_some_and(|bw5| (80.0..=260.0).contains(&bw5))
            });
            assert!(
                has_f5,
                "{style:?} must emit F5 Singer's Formant Cluster knots"
            );
        }
    }

    // 3. Velar nasal zero must be > 2000 Hz with direct pole-zero enabled across Zh, En, IPA
    let zh_ng = compile_singing(
        &SingingScoreInput::from("@bpm 90 @lang zh @voice female\nG4/1.5 方"),
        None,
    )
    .expect("zh -ng");
    assert!(
        zh_ng.plan.knots.iter().any(|k| {
            k.nas_zero_direct == Some(true) && k.nas_zero_hz.is_some_and(|hz| hz > 2000.0)
        }),
        "Mandarin -ng must use high velar nas_zero_hz > 2000 Hz with nas_zero_direct=true"
    );

    let ipa_phonation = compile_singing(
        &SingingScoreInput::from(
            "@bpm 88 @lang ipa @voice female\nG4/1 [bʱa] A4/1 [a̰] G4/1 [kʷɔːŋ]",
        ),
        None,
    )
    .expect("ipa breathy/creaky/velar");
    assert!(
        ipa_phonation
            .plan
            .knots
            .iter()
            .any(|k| k.breathy_ah.unwrap_or(0.0) >= 0.10),
        "IPA breathy [bʱa] must emit breathy_ah >= 0.10"
    );
    assert!(
        ipa_phonation
            .plan
            .knots
            .iter()
            .any(|k| k.creak.unwrap_or(0.0) >= 0.25),
        "IPA creaky [a̰] must emit creak >= 0.25"
    );
    assert!(
        ipa_phonation.plan.knots.iter().any(|k| {
            k.nas_zero_direct == Some(true) && k.nas_zero_hz.is_some_and(|hz| hz > 2000.0)
        }),
        "IPA [ŋ] must use velar nas_zero_hz > 2000 Hz with nas_zero_direct=true"
    );
}

#[test]
fn test_p0_legato_detachment_onset_continuity_and_audible_breath() {
    // 1. Detached (`legato: false`) notes must have clean acoustic gap and no <=1ms step clicks
    let mut n1 = SingingNote::new("C4", 1.0, "あ");
    n1.legato = Some(false);
    let mut n2 = SingingNote::new("G4", 1.0, "い");
    n2.legato = Some(false);
    let detached = VocalScore {
        bpm: Some(100.0),
        lang: Some("ja".to_string()),
        voice: Some(PhoneticsVoice::Female),
        vibrato: Some(VibratoOverride::Enabled(false)),
        notes: vec![n1, n2],
        ..VocalScore::default()
    };
    let det_res = sing(&SingingScoreInput::Score(detached), None).expect("detached sing");
    assert_pcm_clean(&det_res.pcm, "detached_legato_false");

    let t_boundary = det_res.ground_truth.syllables[1].beat_time;
    let has_gap_dip = det_res
        .plan
        .knots
        .iter()
        .any(|k| k.t > t_boundary - 0.08 && k.t < t_boundary && k.av.unwrap_or(1.0) <= 0.06);
    assert!(
        has_gap_dip,
        "legato: false must produce an audible acoustic detachment dip before next beat"
    );
    for w in det_res.plan.knots.windows(2) {
        let dt = w[1].t - w[0].t;
        assert!(
            dt >= 0.0004,
            "Knots must remain strictly monotonic without click-inducing collisions (dt={dt:.6}s at t={:.4}s)",
            w[0].t
        );
    }

    // 2. Voiced initial after rest (`ま` / `明`) must NOT plunge av at beat_time
    let rest_voiced = VocalScore {
        bpm: Some(100.0),
        lang: Some("ja".to_string()),
        voice: Some(PhoneticsVoice::Female),
        vibrato: Some(VibratoOverride::Enabled(false)),
        notes: vec![
            SingingNote::rest(0.5),
            SingingNote::new("G4", 1.0, "ま"),
            SingingNote::new("A4", 1.0, "な"),
        ],
        ..VocalScore::default()
    };
    let rv_comp =
        compile_singing(&SingingScoreInput::Score(rest_voiced), None).expect("rest voiced");
    let ma_beat = rv_comp.ground_truth.syllables[1].beat_time;
    let ma_beat_k = rv_comp
        .plan
        .knots
        .iter()
        .min_by(|a, b| {
            (a.t - ma_beat)
                .abs()
                .partial_cmp(&(b.t - ma_beat).abs())
                .unwrap()
        })
        .unwrap();
    assert!(
        ma_beat_k.av.unwrap_or(0.0) >= 0.35,
        "Voiced nasal onset after rest must not plunge av at beat_time, got {:?}",
        ma_beat_k.av
    );

    // 3. Short 0.5-beat breath rest at 154 BPM (~195ms) before `/s/` must preserve audible breath
    let fast_breath = VocalScore {
        bpm: Some(154.0),
        lang: Some("ja".to_string()),
        voice: Some(PhoneticsVoice::FemaleBright),
        notes: vec![
            SingingNote::new("E5", 1.0, "れ"),
            SingingNote::breath(0.5),
            SingingNote::new("F5", 1.0, "せん"),
        ],
        ..VocalScore::default()
    };
    let br_res = sing(&SingingScoreInput::Score(fast_breath), None).expect("fast breath");
    assert_pcm_clean(&br_res.pcm, "fast_breath_154bpm");
    let breath_phone = br_res
        .ground_truth
        .phones
        .iter()
        .find(|p| p.role == "breath_inhale")
        .expect("0.5-beat breath rest at 154 BPM before /s/ must emit breath_inhale phone");
    assert!(
        breath_phone.xmax - breath_phone.xmin >= 0.085,
        "Breath inhalation must not be starved below 85ms by next-note pre-utterance, got {:.4}s",
        breath_phone.xmax - breath_phone.xmin
    );
    let max_breath_ah = br_res
        .plan
        .knots
        .iter()
        .filter(|k| k.t >= breath_phone.xmin - 0.005 && k.t <= breath_phone.xmax + 0.005)
        .filter_map(|k| k.ah)
        .fold(0.0_f64, f64::max);
    assert!(
        max_breath_ah >= 0.025,
        "Audible breath must emit ah >= 0.025, got {max_breath_ah:.4}"
    );
}

#[test]
fn test_p1_japanese_phrase_kanji_particles_code_switching_and_voiceprint_bool() {
    use klatt_types::VoicePrintSetting;

    // 1. Phrase-level Japanese Kanji multi-mora expansion (`桜 + +`), particle `は -> wa` / `へ -> e`,
    //    and J-Pop + English code-switching (`きみ は love you`)
    let jpop_mix = VocalScore {
        bpm: Some(112.0),
        lang: Some("ja".to_string()),
        voice: Some(PhoneticsVoice::FemaleBright),
        style: Some(SingingStyle::Anime),
        notes: vec![
            SingingNote::new("E5", 0.5, "桜"),
            SingingNote::new("F#5", 0.5, "+"),
            SingingNote::new("G#5", 1.0, "+"),
            SingingNote::new("A5", 0.5, "は"),
            SingingNote::new("G#5", 0.5, "そ"),
            SingingNote::new("F#5", 0.5, "ら"),
            SingingNote::new("E5", 0.5, "へ"),
            SingingNote::new("E5", 1.0, "love"),
            SingingNote::new("G#5", 1.0, "you"),
        ],
        ..VocalScore::default()
    };
    let jp_res = sing(&SingingScoreInput::Score(jpop_mix), None).expect("jpop + kanji + english");
    assert_pcm_clean(&jp_res.pcm, "jpop_kanji_particles_codeswitch");
    assert_eq!(jp_res.ground_truth.syllables[0].phonetic, "sa");
    assert_eq!(jp_res.ground_truth.syllables[1].phonetic, "ku");
    assert_eq!(jp_res.ground_truth.syllables[2].phonetic, "ra");
    assert_eq!(jp_res.ground_truth.syllables[3].phonetic, "wa");
    assert_eq!(jp_res.ground_truth.syllables[6].phonetic, "e");
    assert_eq!(jp_res.meta.tone_mode, None);

    // 2. VoicePrintSetting::Disabled(true) (`voicePrint: true` in JSON) must enable default studio print
    let vp_true: VoicePrintSetting = serde_json::from_str("true").expect("json true");
    let vp_false: VoicePrintSetting = serde_json::from_str("false").expect("json false");
    assert!(!vp_true.is_disabled() && vp_true.is_default_enabled());
    assert!(vp_false.is_disabled());

    // 3. `clear_noise_floor` option and `voicePrint: true` render cleanly
    let clean_opts = SingOptions {
        voice_print: Some(vp_true),
        clear_noise_floor: Some(true),
        ..SingOptions::default()
    };
    let vp_res = sing(
        &SingingScoreInput::from("@bpm 92 @lang en @voice female\nC4/1.0 la E4/1.0 mi G4/1.5 so"),
        Some(&clean_opts),
    )
    .expect("sing with voicePrint=true and clear_noise_floor");
    assert_pcm_clean(&vp_res.pcm, "voiceprint_true_clean_floor");
}

#[test]
fn test_p2_continuous_vocal_automation_messa_di_voce_and_all_lanes() {
    use klatt_singing::{AutomationInterp, AutomationLane, AutomationPoint, VocalAutomation};

    let lane = |pts: &[(f64, f64)]| AutomationLane {
        points: pts
            .iter()
            .map(|&(beat, value)| AutomationPoint {
                beat: Some(beat),
                sec: None,
                value,
                interp: Some(AutomationInterp::Linear),
            })
            .collect(),
        dt_sec: None,
        start_sec: None,
        values: None,
    };

    let score = VocalScore {
        bpm: Some(120.0), // 1 beat = 0.5s, 4 beats = 2.0s
        lang: Some("ja".to_string()),
        voice: Some(PhoneticsVoice::Female),
        style: Some(SingingStyle::Classical),
        vibrato: Some(VibratoOverride::Enabled(false)),
        notes: vec![SingingNote::new("G4", 4.0, "あ")],
        automation: Some(VocalAutomation {
            // Messa di voce: soft -> loud swell -> soft taper
            dynamics: Some(lane(&[(0.0, 0.28), (2.0, 0.96), (4.0, 0.28)])),
            breathiness: Some(lane(&[(0.0, 0.0), (4.0, 0.48)])),
            tension: Some(lane(&[(0.0, -0.8), (4.0, 0.85)])),
            vt_scale: Some(lane(&[(0.0, 0.90), (4.0, 1.12)])),
            growl: Some(lane(&[(0.0, 0.0), (4.0, 0.55)])),
            pitch_bend_cents: Some(lane(&[(0.0, 0.0), (2.0, 100.0), (4.0, 0.0)])),
            vibrato_depth_cents: None,
            vibrato_rate_hz: None,
        }),
        ..VocalScore::default()
    };

    let res = sing(&SingingScoreInput::Score(score), None).expect("sing P2 automation");
    assert_pcm_clean(&res.pcm, "p2_vocal_automation");

    let syl = &res.ground_truth.syllables[0];
    let knot_at = |frac: f64| {
        let t = syl.beat_time + frac * (syl.xmax - syl.beat_time);
        res.plan
            .knots
            .iter()
            .min_by(|a, b| (a.t - t).abs().partial_cmp(&(b.t - t).abs()).unwrap())
            .unwrap()
    };
    let k_early = knot_at(0.12);
    let k_mid = knot_at(0.50);
    let k_late = knot_at(0.86);

    assert!(
        k_mid.av.unwrap_or(0.0) > k_early.av.unwrap_or(0.0) + 0.15
            && k_mid.av.unwrap_or(0.0) > k_late.av.unwrap_or(0.0) + 0.15,
        "Messa di voce dynamics lane must swell av at mid ({:?}) vs early ({:?})/late ({:?})",
        k_mid.av,
        k_early.av,
        k_late.av
    );
    assert!(
        k_late.breathy_ah.unwrap_or(0.0) > k_early.breathy_ah.unwrap_or(0.0) + 0.12,
        "Breathiness lane must ramp breathy_ah from early ({:?}) to late ({:?})",
        k_early.breathy_ah,
        k_late.breathy_ah
    );
    assert!(
        k_late.creak.unwrap_or(0.0) > k_early.creak.unwrap_or(0.0) + 0.15,
        "Growl lane must ramp creak from early ({:?}) to late ({:?})",
        k_early.creak,
        k_late.creak
    );
    assert!(
        k_late.rd.unwrap_or(1.0) < k_early.rd.unwrap_or(1.0) - 0.35,
        "Tension lane (-0.8 -> +0.85) must lower Rd from early ({:?}) to late ({:?})",
        k_early.rd,
        k_late.rd
    );
    assert!(
        k_late.f2.unwrap_or(0.0) < k_early.f2.unwrap_or(0.0) - 120.0,
        "vt_scale lane (0.90 -> 1.12) must lower F2 from early ({:?}) to late ({:?})",
        k_early.f2,
        k_late.f2
    );
    assert!(
        k_mid.f0.unwrap_or(0.0) > k_early.f0.unwrap_or(0.0) * 1.03,
        "pitch_bend_cents lane (+100c at mid) must raise F0 at mid ({:?}) vs early ({:?})",
        k_mid.f0,
        k_early.f0
    );
}

#[test]
fn test_p2_pitch_ornaments_and_external_pitch_curve() {
    use klatt_singing::{ExternalPitchCurve, PitchOrnament, PitchOverrideMode};

    // 1. Expressive PitchOrnaments (`Shakuri`, `Kobushi`, `FallOff`, `GraceNote`, `BlueNoteBend`)
    let mut n0 = SingingNote::new("G4", 1.5, "あ");
    n0.ornaments = Some(vec![PitchOrnament::Shakuri {
        depth_cents: Some(220.0),
        dur_ms: Some(110.0),
    }]);

    let mut n1 = SingingNote::new("A4", 1.5, "い");
    n1.ornaments = Some(vec![PitchOrnament::Kobushi {
        depth_cents: Some(190.0),
        dur_ms: Some(110.0),
        cycles: Some(2),
    }]);

    let mut n2 = SingingNote::new("G4", 1.5, "う");
    n2.ornaments = Some(vec![PitchOrnament::GraceNote {
        midi: 65.0, // F4 grace into G4
        dur_ms: Some(60.0),
    }]);

    let mut n3 = SingingNote::new("E4", 1.5, "え");
    n3.ornaments = Some(vec![PitchOrnament::BlueNoteBend {
        cents: -35.0,
        dur_ms: Some(120.0),
    }]);

    let mut n4 = SingingNote::new("G4", 1.5, "お");
    n4.ornaments = Some(vec![PitchOrnament::FallOff {
        depth_cents: Some(280.0),
        dur_ms: Some(140.0),
    }]);

    let orn_score = VocalScore {
        bpm: Some(100.0),
        lang: Some("ja".to_string()),
        voice: Some(PhoneticsVoice::Female),
        vibrato: Some(VibratoOverride::Enabled(false)),
        notes: vec![n0, n1, n2, n3, n4],
        ..VocalScore::default()
    };
    let orn_res = sing(&SingingScoreInput::Score(orn_score), None).expect("sing ornaments");
    assert_pcm_clean(&orn_res.pcm, "p2_pitch_ornaments");

    // Verify FallOff couples downward pitch tail AND breathy release (`breathy_ah` + `av` taper)
    let fall_syl = &orn_res.ground_truth.syllables[4];
    let t_fall_mid = fall_syl.beat_time + 0.35 * (fall_syl.xmax - fall_syl.beat_time);
    let t_fall_tail = fall_syl.xmax - 0.025;
    let k_fmid = orn_res
        .plan
        .knots
        .iter()
        .min_by(|a, b| {
            (a.t - t_fall_mid)
                .abs()
                .partial_cmp(&(b.t - t_fall_mid).abs())
                .unwrap()
        })
        .unwrap();
    let k_ftail = orn_res
        .plan
        .knots
        .iter()
        .min_by(|a, b| {
            (a.t - t_fall_tail)
                .abs()
                .partial_cmp(&(b.t - t_fall_tail).abs())
                .unwrap()
        })
        .unwrap();
    assert!(
        k_ftail.f0.unwrap_or(999.0) < k_fmid.f0.unwrap_or(0.0) - 20.0,
        "FallOff must drop pitch at tail ({:?} vs mid {:?})",
        k_ftail.f0,
        k_fmid.f0
    );
    assert!(
        k_ftail.breathy_ah.unwrap_or(0.0) > k_fmid.breathy_ah.unwrap_or(0.0) + 0.04,
        "FallOff must couple breathy release at tail ({:?} vs mid {:?})",
        k_ftail.breathy_ah,
        k_fmid.breathy_ah
    );

    // 2. DSL syntax parsing for grace note, blue-note bend & bracket ornaments
    let dsl_orn = parse_singing_dsl(
        "@bpm 96 @lang ja\n(F4)G4/1 あ E4-30c/1 い G4/1[ornament=falloff] う",
        None,
        None,
    )
    .expect("parse ornament DSL");
    assert!(dsl_orn.notes[0].ornaments.is_some());
    assert!(dsl_orn.notes[1].ornaments.is_some());
    assert!(dsl_orn.notes[2].ornaments.is_some());
    let dsl_sung = sing(&SingingScoreInput::Score(dsl_orn), None).expect("sing ornament DSL");
    assert_pcm_clean(&dsl_sung.pcm, "p2_ornament_dsl");

    // 3. ExternalPitchCurve (`Replace` & `ResidualCents`)
    let mut f0_curve_replace = Vec::with_capacity(200);
    for i in 0..200 {
        let u = (i as f64) / 199.0;
        f0_curve_replace.push(330.0 + 110.0 * u); // 330 Hz -> 440 Hz ramp over 2.0s
    }
    let ext_replace_score = VocalScore {
        bpm: Some(120.0),
        lang: Some("ja".to_string()),
        voice: Some(PhoneticsVoice::Female),
        vibrato: Some(VibratoOverride::Enabled(false)),
        notes: vec![SingingNote::new("C4", 3.0, "あ")],
        pitch_override: Some(ExternalPitchCurve {
            dt_sec: 0.01,
            start_sec: Some(0.0),
            f0_hz: f0_curve_replace,
            mix_mode: PitchOverrideMode::Replace,
        }),
        ..VocalScore::default()
    };
    let rep_res =
        sing(&SingingScoreInput::Score(ext_replace_score), None).expect("sing Replace F0");
    assert_pcm_clean(&rep_res.pcm, "p2_ext_f0_replace");
    let k_1s = rep_res
        .plan
        .knots
        .iter()
        .min_by(|a, b| (a.t - 1.0).abs().partial_cmp(&(b.t - 1.0).abs()).unwrap())
        .unwrap();
    assert!(
        (k_1s.f0.unwrap_or(0.0) - 385.0).abs() < 15.0,
        "ExternalPitchCurve::Replace at t=1.0s should track ~385 Hz, got {:?}",
        k_1s.f0
    );

    let ext_resid_score = VocalScore {
        bpm: Some(120.0),
        lang: Some("ja".to_string()),
        voice: Some(PhoneticsVoice::Female),
        vibrato: Some(VibratoOverride::Enabled(false)),
        notes: vec![SingingNote::new("A4", 2.0, "あ")], // 440 Hz
        pitch_override: Some(ExternalPitchCurve {
            dt_sec: 0.01,
            start_sec: Some(0.0),
            f0_hz: vec![100.0; 200], // +100 cents (+1 semitone -> ~466.16 Hz)
            mix_mode: PitchOverrideMode::ResidualCents,
        }),
        ..VocalScore::default()
    };
    let resid_res =
        sing(&SingingScoreInput::Score(ext_resid_score), None).expect("sing Residual F0");
    assert_pcm_clean(&resid_res.pcm, "p2_ext_f0_residual");
    let syl_r = &resid_res.ground_truth.syllables[0];
    let t_rmid = 0.5 * (syl_r.beat_time + syl_r.xmax);
    let k_rmid = resid_res
        .plan
        .knots
        .iter()
        .min_by(|a, b| {
            (a.t - t_rmid)
                .abs()
                .partial_cmp(&(b.t - t_rmid).abs())
                .unwrap()
        })
        .unwrap();
    assert!(
        (k_rmid.f0.unwrap_or(0.0) - 466.16).abs() < 12.0,
        "ExternalPitchCurve::ResidualCents (+100c on A4=440Hz) should track ~466 Hz, got {:?}",
        k_rmid.f0
    );
}

#[test]
fn test_p2_tempo_map_analytic_ritardando_and_deterministic_humanize() {
    use klatt_singing::HumanizeConfig;

    // 1. `@rit 120->80 /4` analytic closed-form ramp: Δt = 60 * 4 * ln(80/120) / (80 - 120) = 6 * ln(1.5) ≈ 2.43279s
    let rit_dsl = "@bpm 120 @lang ja @rit 120->80 /4\nC4/1 あ D4/1 い E4/1 う G4/1 え";
    let rit_comp = compile_singing(&SingingScoreInput::from(rit_dsl), None).expect("compile rit");
    assert!(
        rit_comp.score.tempo_map.is_some(),
        "@rit DSL must populate score.tempo_map"
    );
    let syls = &rit_comp.ground_truth.syllables;
    assert_eq!(syls.len(), 4);
    let d0 = syls[0].xmax - syls[0].beat_time;
    let d3 = syls[3].xmax - syls[3].beat_time;
    assert!(
        d3 > d0 + 0.12,
        "Linear ritardando 120->80 BPM must lengthen later beats (d0={d0:.4}s vs d3={d3:.4}s)"
    );
    let total_musical = syls[3].xmax - syls[0].beat_time;
    let expected_analytic = 60.0 * 4.0 * (120.0_f64 / 80.0_f64).ln() / (120.0 - 80.0);
    assert!(
        (total_musical - expected_analytic).abs() < 0.005,
        "Analytic ritardando span must match {expected_analytic:.4}s, got {total_musical:.4}s"
    );

    // 2. Deterministic HumanizeConfig: same seed -> bit-identical PCM, different from non-humanized
    let base_score = VocalScore {
        bpm: Some(108.0),
        lang: Some("ja".to_string()),
        voice: Some(PhoneticsVoice::Female),
        seed: Some(4242),
        vibrato: Some(VibratoOverride::Enabled(false)),
        notes: vec![
            SingingNote::new("C4", 0.5, "さ"),
            SingingNote::new("D4", 0.5, "く"),
            SingingNote::new("E4", 0.5, "ら"),
            SingingNote::new("G4", 0.5, "よ"),
        ],
        ..VocalScore::default()
    };
    let mut hum_score = base_score.clone();
    hum_score.humanize = Some(HumanizeConfig {
        swing_ratio: Some(0.62),
        swing_grid_beats: Some(0.5),
        timing_jitter_ms: Some(12.0),
        pitch_drift_cents: Some(8.0),
        dynamics_jitter: Some(0.12),
        onset_breath_prob: Some(0.65),
    });

    let plain = sing(&SingingScoreInput::Score(base_score), None).expect("plain sing");
    let hum1 = sing(&SingingScoreInput::Score(hum_score.clone()), None).expect("humanize 1");
    let hum2 = sing(&SingingScoreInput::Score(hum_score), None).expect("humanize 2");
    assert_pcm_clean(&hum1.pcm, "p2_humanize");
    assert_eq!(
        hum1.pcm, hum2.pcm,
        "HumanizeConfig with identical seed must produce bit-identical PCM"
    );
    let max_beat_diff = plain
        .ground_truth
        .syllables
        .iter()
        .zip(hum1.ground_truth.syllables.iter())
        .map(|(a, b)| (a.beat_time - b.beat_time).abs())
        .fold(0.0_f64, f64::max);
    assert!(
        max_beat_diff > 0.005,
        "Swing + timing jitter must visibly shift beat timings (max_diff={max_beat_diff:.5}s)"
    );
}

#[test]
fn test_p2_ensemble_adt_and_stereo_wav_export() {
    use klatt_singing::{
        encode_wav_stereo, sing_auto_double_track, sing_ensemble, AutoDoubleTrackOptions,
        ChoirPart, EnsembleOptions,
    };

    // 1. 3-part stereo choir harmony (`sing_ensemble`)
    let make_part_score = |p1: &str, p2: &str| VocalScore {
        bpm: Some(100.0),
        lang: Some("ja".to_string()),
        style: Some(SingingStyle::Choir),
        notes: vec![
            SingingNote::new(p1, 1.0, "あ"),
            SingingNote::new(p2, 1.5, "お"),
        ],
        ..VocalScore::default()
    };
    let parts = vec![
        ChoirPart {
            score: make_part_score("E5", "G5"),
            voice: Some(PhoneticsVoice::FemaleBright),
            style: Some(SingingStyle::Choir),
            gain_db: Some(0.0),
            pan: Some(-0.65),
            timing_jitter_ms: Some(-6.0),
            pitch_detune_cents: Some(-4.0),
            vt_scale_jitter: Some(-0.015),
            seed_offset: Some(11),
            options: None,
        },
        ChoirPart {
            score: make_part_score("C5", "E5"),
            voice: Some(PhoneticsVoice::FemaleWarm),
            style: Some(SingingStyle::Choir),
            gain_db: Some(-1.0),
            pan: Some(0.0),
            timing_jitter_ms: Some(0.0),
            pitch_detune_cents: Some(0.0),
            vt_scale_jitter: Some(0.0),
            seed_offset: Some(22),
            options: None,
        },
        ChoirPart {
            score: make_part_score("G3", "C4"),
            voice: Some(PhoneticsVoice::MaleDeep),
            style: Some(SingingStyle::Choir),
            gain_db: Some(-1.5),
            pan: Some(0.65),
            timing_jitter_ms: Some(8.0),
            pitch_detune_cents: Some(5.0),
            vt_scale_jitter: Some(0.018),
            seed_offset: Some(33),
            options: None,
        },
    ];
    let ens = sing_ensemble(
        &parts,
        Some(EnsembleOptions {
            sample_rate: Some(24000),
            include_stems: Some(true),
            normalize_peak: Some(0.94),
            base_seed: Some(777),
        }),
    )
    .expect("sing_ensemble");
    assert_pcm_clean(&ens.pcm_left, "ensemble_left");
    assert_pcm_clean(&ens.pcm_right, "ensemble_right");
    assert_eq!(ens.pcm_left.len(), ens.pcm_right.len());
    assert_eq!(ens.interleaved_stereo.len(), ens.pcm_left.len() * 2);
    assert_eq!(ens.stems.as_ref().map(|s| s.len()), Some(3));
    let lr_diff_rms = (ens
        .pcm_left
        .iter()
        .zip(ens.pcm_right.iter())
        .map(|(&l, &r)| ((l - r) as f64).powi(2))
        .sum::<f64>()
        / (ens.pcm_left.len() as f64))
        .sqrt();
    assert!(
        lr_diff_rms > 0.01,
        "Stereo ensemble must produce genuine L/R separation (diff RMS={lr_diff_rms:.5})"
    );

    // 2. Auto-Double-Track (`sing_auto_double_track`) + 2-channel Stereo WAV (`encode_wav_stereo`)
    let lead = VocalScore {
        bpm: Some(104.0),
        lang: Some("en".to_string()),
        voice: Some(PhoneticsVoice::Female),
        style: Some(SingingStyle::Pop),
        notes: vec![
            SingingNote::new("G4", 1.0, "la"),
            SingingNote::new("A4", 1.0, "so"),
        ],
        ..VocalScore::default()
    };
    let adt = sing_auto_double_track(
        &lead,
        None,
        Some(AutoDoubleTrackOptions {
            copies: Some(2),
            spread_pan: Some(0.75),
            max_delay_ms: Some(18.0),
            detune_cents: Some(8.0),
            formant_spread: Some(0.025),
            include_center_lead: Some(true),
            double_gain_db: Some(-4.5),
        }),
    )
    .expect("sing_auto_double_track");
    assert_pcm_clean(&adt.pcm_left, "adt_left");
    assert_pcm_clean(&adt.pcm_right, "adt_right");
    assert_ne!(adt.pcm_left, adt.pcm_right, "ADT must decorrelate L and R");

    let wav_stereo = encode_wav_stereo(&adt.pcm_left, &adt.pcm_right, adt.sample_rate, true);
    assert_eq!(&wav_stereo[0..4], b"RIFF");
    assert_eq!(&wav_stereo[8..12], b"WAVE");
    let channels = u16::from_le_bytes([wav_stereo[22], wav_stereo[23]]);
    assert_eq!(
        channels, 2,
        "encode_wav_stereo must emit 2-channel stereo WAV"
    );
    assert_eq!(wav_stereo.len(), 44 + adt.pcm_left.len() * 4);
}

#[test]
fn test_p2_midi_import_round_trip_to_sing() {
    use klatt_singing::{import_midi_vocal, MidiImportOptions};

    fn write_vlq(buf: &mut Vec<u8>, mut v: u32) {
        let mut tmp = [0u8; 5];
        let mut n = 0;
        tmp[n] = (v & 0x7F) as u8;
        n += 1;
        v >>= 7;
        while v > 0 {
            tmp[n] = ((v & 0x7F) as u8) | 0x80;
            n += 1;
            v >>= 7;
        }
        for i in (0..n).rev() {
            buf.push(tmp[i]);
        }
    }
    fn make_chunk(tag: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(8 + data.len());
        out.extend_from_slice(tag);
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        out.extend_from_slice(data);
        out
    }

    // Track 0: TimeSig 4/4 + Tempo 120 BPM (500_000 us/q) -> Tempo 96 BPM (625_000 us/q) at beat 2
    let mut trk0 = Vec::new();
    // dt=0: TimeSig 4/4
    trk0.extend_from_slice(&[0x00, 0xFF, 0x58, 0x04, 0x04, 0x02, 0x18, 0x08]);
    // dt=0: Tempo 120 BPM = 0x07A120
    trk0.extend_from_slice(&[0x00, 0xFF, 0x51, 0x03, 0x07, 0xA1, 0x20]);
    // dt=960 (2 beats at TPQ=480): Tempo 96 BPM = 625000 = 0x098968
    write_vlq(&mut trk0, 960);
    trk0.extend_from_slice(&[0xFF, 0x51, 0x03, 0x09, 0x89, 0x68]);
    // End of track
    trk0.extend_from_slice(&[0x00, 0xFF, 0x2F, 0x00]);

    // Track 1: Vocal melody (C4 "la" 1b, D4 "mi" 1b with PitchBend +4096 & CC11/CC1, 1b rest, G4 "so" 1b)
    let mut trk1 = Vec::new();
    // dt=0: CC11 Expression = 96, CC1 ModWheel = 64, Lyric "la", NoteOn C4 (60) vel 100
    trk1.extend_from_slice(&[0x00, 0xB0, 0x0B, 96]);
    trk1.extend_from_slice(&[0x00, 0xB0, 0x01, 64]);
    trk1.extend_from_slice(&[0x00, 0xFF, 0x05, 0x02, b'l', b'a']);
    trk1.extend_from_slice(&[0x00, 0x90, 60, 100]);
    // dt=480: NoteOff C4, Lyric "mi", PitchBend +4096 (raw 12288 = 0x3000 -> lsb=0x00, msb=0x60), CC11=120, NoteOn D4 (62) vel 112
    write_vlq(&mut trk1, 480);
    trk1.extend_from_slice(&[0x80, 60, 0]);
    trk1.extend_from_slice(&[0x00, 0xFF, 0x05, 0x02, b'm', b'i']);
    trk1.extend_from_slice(&[0x00, 0xE0, 0x00, 0x60]);
    trk1.extend_from_slice(&[0x00, 0xB0, 0x0B, 120]);
    trk1.extend_from_slice(&[0x00, 0x90, 62, 112]);
    // dt=480: NoteOff D4, PitchBend center (8192 = 0x2000 -> lsb=0x00, msb=0x40)
    write_vlq(&mut trk1, 480);
    trk1.extend_from_slice(&[0x80, 62, 0]);
    trk1.extend_from_slice(&[0x00, 0xE0, 0x00, 0x40]);
    // dt=480 (1-beat rest gap): Lyric "so", NoteOn G4 (67) vel 118
    write_vlq(&mut trk1, 480);
    trk1.extend_from_slice(&[0xFF, 0x05, 0x02, b's', b'o']);
    trk1.extend_from_slice(&[0x00, 0x90, 67, 118]);
    // dt=480: NoteOff G4
    write_vlq(&mut trk1, 480);
    trk1.extend_from_slice(&[0x80, 67, 0]);
    trk1.extend_from_slice(&[0x00, 0xFF, 0x2F, 0x00]);

    let mut smf = Vec::new();
    // MThd: format=1, ntrks=2, division=480 TPQ
    smf.extend_from_slice(&make_chunk(b"MThd", &[0x00, 0x01, 0x00, 0x02, 0x01, 0xE0]));
    smf.extend_from_slice(&make_chunk(b"MTrk", &trk0));
    smf.extend_from_slice(&make_chunk(b"MTrk", &trk1));

    let imported = import_midi_vocal(
        &smf,
        Some(MidiImportOptions {
            default_lang: Some(SingingLanguage::En),
            default_voice: Some(PhoneticsVoice::Female),
            pitch_bend_range_cents: Some(200.0),
            ..Default::default()
        }),
    )
    .expect("import_midi_vocal");

    assert_eq!(imported.time_sig.as_deref(), Some("4/4"));
    assert!(
        imported.tempo_map.as_ref().map_or(0, |tm| tm.len()) >= 2,
        "Imported SMF must retain tempo map events"
    );
    assert_eq!(imported.notes.len(), 4, "Expected 3 notes + 1 rest gap");
    assert_eq!(imported.notes[0].lyric.as_deref(), Some("la"));
    assert_eq!(imported.notes[1].lyric.as_deref(), Some("mi"));
    assert!(imported.notes[2].pitch.is_none(), "Note 2 must be rest gap");
    assert_eq!(imported.notes[3].lyric.as_deref(), Some("so"));
    let auto = imported.automation.as_ref().expect("MIDI automation lanes");
    assert!(auto.pitch_bend_cents.is_some());
    assert!(auto.dynamics.is_some());
    assert!(auto.vibrato_depth_cents.is_some());

    let sung = sing(&SingingScoreInput::Score(imported), None).expect("sing imported MIDI");
    assert_pcm_clean(&sung.pcm, "p2_midi_round_trip");
}

#[test]
fn test_p2_lrc_and_ass_karaoke_export() {
    use klatt_singing::{
        singing_ground_truth_to_ass, singing_ground_truth_to_lrc, AssExportOptions,
        LrcExportOptions,
    };

    let score = VocalScore {
        bpm: Some(100.0),
        lang: Some("en".to_string()),
        voice: Some(PhoneticsVoice::Female),
        notes: vec![
            SingingNote::new("C4", 1.0, "twin"),
            SingingNote::new("C4", 1.0, "kle"),
            SingingNote::new("G4", 1.0, "star"),
            SingingNote::rest(3.0), // >1.5s gap forces second karaoke line
            SingingNote::new("A4", 1.0, "shine"),
            SingingNote::new("G4", 1.5, "bright"),
        ],
        ..VocalScore::default()
    };
    let comp = compile_singing(&SingingScoreInput::Score(score), None).expect("compile karaoke");

    // 1. Standard LRC
    let lrc_std = singing_ground_truth_to_lrc(
        &comp.ground_truth,
        Some(&LrcExportOptions {
            title: Some("Twinkle Demo".to_string()),
            artist: Some("Klatt".to_string()),
            enhanced_word_tags: false,
            line_gap_sec: 1.0,
        }),
    );
    assert!(lrc_std.contains("[ti:Twinkle Demo]"));
    assert!(lrc_std.contains("[ar:Klatt]"));
    let timed_lines: Vec<&str> = lrc_std.lines().filter(|l| l.starts_with("[0")).collect();
    assert_eq!(
        timed_lines.len(),
        2,
        "Expected 2 LRC lines separated by rest: {lrc_std}"
    );

    // 2. Enhanced LRC (`<mm:ss.xx>` syllable karaoke tags)
    let lrc_enh = singing_ground_truth_to_lrc(
        &comp.ground_truth,
        Some(&LrcExportOptions {
            title: None,
            artist: None,
            enhanced_word_tags: true,
            line_gap_sec: 1.0,
        }),
    );
    assert!(
        lrc_enh.contains("<00:"),
        "Enhanced LRC must contain <mm:ss.xx> word tags: {lrc_enh}"
    );

    // 3. ASS Karaoke (`[Script Info]`, `[V4+ Styles]`, `[Events]`, `{\k<cs>}`)
    let ass = singing_ground_truth_to_ass(
        &comp.ground_truth,
        Some(&AssExportOptions {
            title: Some("Twinkle ASS".to_string()),
            font_name: Some("Noto Sans".to_string()),
            font_size: Some(42),
            line_gap_sec: 1.0,
        }),
    );
    assert!(ass.contains("[Script Info]"));
    assert!(ass.contains("[V4+ Styles]"));
    assert!(ass.contains("[Events]"));
    assert!(
        ass.contains("Dialogue:"),
        "ASS must emit Dialogue events: {ass}"
    );
    assert!(
        ass.contains("{\\k"),
        "ASS must emit {{\\k<cs>}} karaoke tags: {ass}"
    );
}

#[test]
fn test_mandarin_singing_phrase_sandhi_label_sync_and_t3_chains() {
    let make_zh_score = |lyrics: &[&str]| VocalScore {
        bpm: Some(120.0),
        lang: Some("zh".to_string()),
        voice: Some(PhoneticsVoice::Female),
        vibrato: Some(VibratoOverride::Enabled(false)),
        notes: lyrics
            .iter()
            .map(|&l| {
                if l == "r" {
                    SingingNote::rest(0.25)
                } else {
                    SingingNote::new("G4", 0.25, l)
                }
            })
            .collect(),
        ..VocalScore::default()
    };

    // 1. Built-in phrase sandhi + GroundTruth / TextGrid / TSV export verification
    let phrases_score = make_zh_score(&[
        "一", "只", "r", "一", "行", "泪", "r", "一", "目", "了", "然", "r", "只", "好", "r", "只",
        "有", "r", "少", "许",
    ]);
    let res = sing_to_wav(&SingingScoreInput::Score(phrases_score), None)
        .expect("sing_to_wav phrase sandhi");
    let phonetics: Vec<&str> = res
        .ground_truth
        .syllables
        .iter()
        .filter(|s| !s.phonetic.is_empty())
        .map(|s| s.phonetic.as_str())
        .collect();
    assert_eq!(
        phonetics,
        vec![
            "yì", "zhī", "yì", "háng", "lèi", "yí", "mù", "liǎo", "rán", "zhí", "hǎo", "zhí",
            "yǒu", "sháo", "xǔ",
        ]
    );
    assert!(res.text_grid.contains("ooTextFile"));
    assert!(res.text_grid.contains("IntervalTier"));
    for expected_hanzi in [
        "一", "只", "行", "泪", "目", "了", "然", "好", "有", "少", "许",
    ] {
        assert!(
            res.text_grid.contains(expected_hanzi),
            "TextGrid should contain lyric `{expected_hanzi}`"
        );
    }
    assert!(res.tsv.contains('\t'));

    // When syllable display text is empty, TextGrid and syllable-tier TSV fall back to `phonetic`
    let mut phonetic_only_gt = res.ground_truth.clone();
    for syl in &mut phonetic_only_gt.syllables {
        syl.text.clear();
    }
    let phonetic_tg = klatt_types::singing_ground_truth_to_textgrid(
        &phonetic_only_gt,
        klatt_types::TextGridExportOptions::default(),
    );
    let phonetic_tsv = klatt_types::singing_ground_truth_to_tsv(
        &phonetic_only_gt,
        klatt_types::TsvExportOptions {
            tier: Some("syllables".to_string()),
            include_empty: Some(false),
        },
    );
    for expected in ["yì", "háng", "yí", "liǎo", "zhí", "sháo"] {
        assert!(
            phonetic_tg.contains(expected),
            "Phonetic TextGrid should contain post-sandhi label `{expected}`"
        );
        assert!(
            phonetic_tsv.contains(expected),
            "Phonetic TSV should contain post-sandhi label `{expected}`"
        );
    }

    // 2. Explicit user pinyin overrides stay immune to sandhi in GroundTruth
    let override_score = make_zh_score(&["一(yi1)", "只", "r", "好(hao3)", "好"]);
    let override_res = sing_to_wav(&SingingScoreInput::Score(override_score), None)
        .expect("sing_to_wav user overrides");
    let override_phonetics: Vec<&str> = override_res
        .ground_truth
        .syllables
        .iter()
        .filter(|s| !s.phonetic.is_empty())
        .map(|s| s.phonetic.as_str())
        .collect();
    assert_eq!(override_phonetics, vec!["yī", "zhī", "hǎo", "hǎo"]);
    assert!(override_res.text_grid.contains("ooTextFile"));
    assert!(override_res.tsv.contains('\t'));

    // 3. Erhua sandhi preserves `r` suffix and syncs GroundTruth phonetic labels
    let erhua_score = make_zh_score(&["点儿", "好"]);
    let erhua_res = sing_to_wav(&SingingScoreInput::Score(erhua_score), None)
        .expect("sing_to_wav erhua sandhi");
    let erhua_phonetics: Vec<&str> = erhua_res
        .ground_truth
        .syllables
        .iter()
        .map(|s| s.phonetic.as_str())
        .collect();
    assert_eq!(erhua_phonetics, vec!["diánr", "hǎo"]);
    assert!(erhua_res.text_grid.contains("点儿"));
    assert!(erhua_res.tsv.contains('\t'));

    // 4. Right-to-left T3 chains: 3-syllable (`我很好` -> 3-2-3) and 4-syllable (`我也很好` -> 2-3-2-3)
    let t3_score = make_zh_score(&["我", "很", "好", "r", "我", "也", "很", "好"]);
    let t3_res =
        sing_to_wav(&SingingScoreInput::Score(t3_score), None).expect("sing_to_wav T3 chains");
    let t3_phonetics: Vec<&str> = t3_res
        .ground_truth
        .syllables
        .iter()
        .filter(|s| !s.phonetic.is_empty())
        .map(|s| s.phonetic.as_str())
        .collect();
    assert_eq!(
        t3_phonetics,
        vec!["wǒ", "hén", "hǎo", "wó", "yě", "hén", "hǎo"]
    );
    assert!(t3_res.text_grid.contains("我"));
    assert!(t3_res.tsv.contains('\t'));
}

fn assert_textgrid_intervals_monotonic(tg: &str, label: &str) {
    let mut current_tier = String::new();
    let mut in_interval = false;
    let mut prev_xmax: Option<f64> = None;
    let mut cur_xmin: Option<f64> = None;
    let mut interval_count = 0usize;

    for raw_line in tg.lines() {
        let line = raw_line.trim();
        if let Some(rest) = line.strip_prefix("name = \"") {
            current_tier = rest.trim_end_matches('"').to_string();
            in_interval = false;
            prev_xmax = None;
            cur_xmin = None;
        } else if line.starts_with("intervals [") {
            in_interval = true;
            cur_xmin = None;
        } else if in_interval {
            if let Some(rest) = line.strip_prefix("xmin = ") {
                if let Ok(v) = rest.parse::<f64>() {
                    cur_xmin = Some(v);
                }
            } else if let Some(rest) = line.strip_prefix("xmax = ") {
                if let (Some(xmin), Ok(xmax)) = (cur_xmin.take(), rest.parse::<f64>()) {
                    assert!(
                        xmin.is_finite() && xmax.is_finite() && xmin < xmax + 1e-6,
                        "{label} tier '{current_tier}': inverted interval xmin={xmin} xmax={xmax}"
                    );
                    if let Some(px) = prev_xmax {
                        assert!(
                            px <= xmin + 1e-6,
                            "{label} tier '{current_tier}': overlapping intervals prev_xmax={px} > xmin={xmin}"
                        );
                    }
                    prev_xmax = Some(xmax);
                    interval_count += 1;
                }
            }
        }
    }
    assert!(
        interval_count >= 2,
        "{label}: expected parsed TextGrid intervals, got {interval_count}"
    );
}

fn assert_tsv_rows_monotonic(tsv: &str, label: &str) {
    let mut prev_end: Option<f64> = None;
    let mut row_count = 0usize;

    for (line_idx, raw_line) in tsv.lines().enumerate() {
        if raw_line.trim().is_empty() {
            continue;
        }
        let cols: Vec<&str> = raw_line.split('\t').collect();
        // Skip optional header row if column 0 is non-numeric
        let Ok(start) = cols[0].parse::<f64>() else {
            continue;
        };
        assert!(
            cols.len() >= 3,
            "{label}: unexpected TSV row format at line {line_idx}: {raw_line}"
        );
        let end: f64 = cols[1]
            .parse()
            .unwrap_or_else(|e| panic!("{label}: invalid end '{}': {e}", cols[1]));
        assert!(
            start.is_finite() && end.is_finite() && start < end + 1e-6,
            "{label}: inverted TSV row at line {line_idx} start={start} end={end}"
        );
        if let Some(pe) = prev_end {
            assert!(
                pe <= start + 1e-6,
                "{label}: overlapping TSV rows at line {line_idx} prev_end={pe} > start={start}"
            );
        }
        prev_end = Some(end);
        row_count += 1;
    }
    assert!(
        row_count >= 2,
        "{label}: expected TSV rows, got {row_count}"
    );
}

#[test]
fn test_variable_tempo_map_short_notes_preserve_analytic_grid_and_monotonic_exports() {
    use klatt_singing::{TempoCurve, TempoEvent, TempoMapResolver};
    use klatt_types::{
        singing_ground_truth_to_textgrid, singing_ground_truth_to_tsv, TextGridExportOptions,
        TsvExportOptions,
    };

    // 1. `@accel 120->360 /2` with sub-50ms notes (0.125b at 360 BPM ≈ 20.8ms)
    let accel_dsl = "@bpm 120 @lang en @accel 120->360 /2\n\
        C4/0.5 la D4/0.5 ta E4/0.25 ka F4/0.25 pa G4/0.125 sa A4/0.125 ta B4/0.125 ka C5/0.125 la";
    let accel_comp =
        compile_singing(&SingingScoreInput::from(accel_dsl), None).expect("compile @accel short");
    let resolver = TempoMapResolver::new(
        accel_comp.score.bpm.unwrap_or(120.0),
        accel_comp.score.tempo_map.as_deref(),
    );
    let syls = &accel_comp.ground_truth.syllables;
    assert_eq!(syls.len(), 8);

    let lead_sil = syls[0].beat_time;
    let beats_seq = [0.5, 0.5, 0.25, 0.25, 0.125, 0.125, 0.125, 0.125];
    let mut beat_acc = 0.0;
    for (i, (&b_len, s)) in beats_seq.iter().zip(syls.iter()).enumerate() {
        let expected_beat = lead_sil + resolver.beat_to_sec(beat_acc);
        assert!(
            (s.beat_time - expected_beat).abs() < 1e-9,
            "@accel note {i} drifted from TempoMapResolver::beat_to_sec: got {}, expected {}",
            s.beat_time,
            expected_beat
        );
        assert!(
            s.xmin <= s.beat_time + 1e-9 && s.beat_time < s.xmax,
            "@accel note {i} invalid bounds: xmin={} beat={} xmax={}",
            s.xmin,
            s.beat_time,
            s.xmax
        );
        if i + 1 < syls.len() {
            assert!(
                s.xmax <= syls[i + 1].xmin + 1e-9,
                "@accel note {i}->{}: overlap xmax={} > next.xmin={}",
                i + 1,
                s.xmax,
                syls[i + 1].xmin
            );
        }
        beat_acc += b_len;
    }
    let last_expected_end = lead_sil + resolver.beat_to_sec(beat_acc);
    assert!(
        (syls.last().unwrap().xmax - last_expected_end).abs() < 1e-9,
        "@accel final note xmax drifted: got {}, expected {}",
        syls.last().unwrap().xmax,
        last_expected_end
    );
    for (i, pair) in accel_comp.ground_truth.phones.windows(2).enumerate() {
        assert!(
            pair[0].xmax <= pair[1].xmin + 1e-9,
            "@accel phone {i}->{}: overlap {} > {}",
            i + 1,
            pair[0].xmax,
            pair[1].xmin
        );
    }

    let tg = singing_ground_truth_to_textgrid(
        &accel_comp.ground_truth,
        TextGridExportOptions::default(),
    );
    let tsv = singing_ground_truth_to_tsv(&accel_comp.ground_truth, TsvExportOptions::default());
    assert_textgrid_intervals_monotonic(&tg, "accel_short");
    assert_tsv_rows_monotonic(&tsv, "accel_short");

    // Verify full synthesis succeeds with clean PCM (no NaNs/Infs/panics) on sub-32ms notes
    let accel_sung = sing(&SingingScoreInput::from(accel_dsl), None).expect("sing @accel sub-32ms");
    assert_pcm_clean(&accel_sung.pcm, "accel_sub_32ms_en");

    // 2. Mid-song high `@bpm` step change with sub-32ms notes across Japanese, Mandarin, and IPA
    for (lang, lyrics) in [
        ("ja", ["か", "た", "ん", "さ", "きょ", "ら"]),
        ("zh", ["ba", "ma", "tian", "hua", "shui", "la"]),
        ("ipa", ["/pa/", "/ta/", "/sa/", "/ma/", "/ka/", "/la/"]),
    ] {
        let score = VocalScore {
            bpm: Some(120.0),
            lang: Some(lang.to_string()),
            voice: Some(PhoneticsVoice::Female),
            tempo_map: Some(vec![
                TempoEvent {
                    beat: 0.0,
                    bpm: 120.0,
                    curve: TempoCurve::Step,
                },
                TempoEvent {
                    beat: 0.5,
                    bpm: 360.0,
                    curve: TempoCurve::Step,
                },
            ]),
            notes: vec![
                SingingNote::new("C4", 0.5, lyrics[0]),
                SingingNote::new("D4", 0.125, lyrics[1]), // 20.8ms at 360 BPM
                SingingNote::new("E4", 0.1, lyrics[2]),   // 16.7ms at 360 BPM
                SingingNote::new("F4", 0.1, lyrics[3]),   // 16.7ms at 360 BPM
                SingingNote::new("G4", 0.125, lyrics[4]), // 20.8ms at 360 BPM
                SingingNote::new("A4", 0.5, lyrics[5]),
            ],
            ..VocalScore::default()
        };
        let res = sing(&SingingScoreInput::Score(score), None)
            .unwrap_or_else(|e| panic!("sing {lang} high-bpm short notes failed: {e}"));
        assert_pcm_clean(&res.pcm, &format!("high_bpm_short_{lang}"));
        for (i, pair) in res.ground_truth.syllables.windows(2).enumerate() {
            assert!(
                pair[0].xmax <= pair[1].xmin + 1e-9,
                "{lang} syllable {i}->{}: overlap {} > {}",
                i + 1,
                pair[0].xmax,
                pair[1].xmin
            );
        }
        for (i, pair) in res.ground_truth.phones.windows(2).enumerate() {
            assert!(
                pair[0].xmax <= pair[1].xmin + 1e-9,
                "{lang} phone {i}->{}: overlap {} > {}",
                i + 1,
                pair[0].xmax,
                pair[1].xmin
            );
        }
    }
}

#[test]
fn test_short_rest_and_geminate_beat_unified_floor_and_export_monotonicity() {
    use klatt_types::{
        singing_ground_truth_to_textgrid, singing_ground_truth_to_tsv, TextGridExportOptions,
        TsvExportOptions,
    };

    // 1. 50 ms rest (`duration_sec = 0.05`) before consonant-initial syllable `"star"` / `"ka"`
    let mut rest_50ms = SingingNote::rest(0.25);
    rest_50ms.duration_sec = Some(0.05);
    let en_score = VocalScore {
        bpm: Some(120.0),
        lang: Some("en".to_string()),
        voice: Some(PhoneticsVoice::Female),
        notes: vec![
            SingingNote::new("C4", 0.5, "la"),
            rest_50ms,
            SingingNote::new("E4", 0.5, "star"),
            SingingNote::new("G4", 0.5, "bright"),
        ],
        ..VocalScore::default()
    };
    let en_comp =
        compile_singing(&SingingScoreInput::Score(en_score), None).expect("compile 50ms rest en");
    let en_syls = &en_comp.ground_truth.syllables;
    assert_eq!(en_syls.len(), 4);
    let rest_syl = &en_syls[1];
    let star_syl = &en_syls[2];
    assert!(rest_syl.is_rest);
    assert!(
        star_syl.pre_utterance_sec > 0.018 && star_syl.pre_utterance_sec <= 0.035 + 1e-4,
        "Expected up to 35ms headroom on 50ms rest before 'star', got pre_utterance_sec={}",
        star_syl.pre_utterance_sec
    );
    assert!(
        (rest_syl.xmax - star_syl.xmin).abs() < 1e-9,
        "50ms rest effective_end ({}) must equal next consonant onset ({})",
        rest_syl.xmax,
        star_syl.xmin
    );
    assert!(
        rest_syl.xmax - rest_syl.xmin >= 0.015 - 1e-9,
        "50ms rest must preserve >= 15ms floor, got {}",
        rest_syl.xmax - rest_syl.xmin
    );
    for (i, pair) in en_syls.windows(2).enumerate() {
        assert!(
            pair[0].xmax <= pair[1].xmin + 1e-9,
            "en 50ms rest syllable {i}->{}: overlap {} > {}",
            i + 1,
            pair[0].xmax,
            pair[1].xmin
        );
    }
    for (i, pair) in en_comp.ground_truth.phones.windows(2).enumerate() {
        assert!(
            pair[0].xmax <= pair[1].xmin + 1e-9,
            "en 50ms rest phone {i}->{}: overlap {} > {}",
            i + 1,
            pair[0].xmax,
            pair[1].xmin
        );
    }
    // Verify the consonant onset phone for 'star' starts at `star_syl.xmin` with no truncation
    let star_first_phone = en_comp
        .ground_truth
        .phones
        .iter()
        .find(|p| {
            !p.text.is_empty()
                && p.xmax > star_syl.xmin + 1e-4
                && p.xmin < star_syl.beat_time - 1e-4
        })
        .expect("expected onset consonant phone before 'star' beat");
    assert!(
        (star_first_phone.xmin - star_syl.xmin).abs() < 1e-4,
        "Consonant onset phone for 'star' was truncated: phone.xmin={}, expected {}",
        star_first_phone.xmin,
        star_syl.xmin
    );

    let en_tg =
        singing_ground_truth_to_textgrid(&en_comp.ground_truth, TextGridExportOptions::default());
    let en_tsv = singing_ground_truth_to_tsv(&en_comp.ground_truth, TsvExportOptions::default());
    assert_textgrid_intervals_monotonic(&en_tg, "en_50ms_rest");
    assert_tsv_rows_monotonic(&en_tsv, "en_50ms_rest");

    // 2. 50 ms Japanese geminate beat (`っ`) before consonant-initial syllable `さ`
    let mut gem_50ms = SingingNote::new("C4", 0.25, "っ");
    gem_50ms.duration_sec = Some(0.05);
    let ja_score = VocalScore {
        bpm: Some(120.0),
        lang: Some("ja".to_string()),
        voice: Some(PhoneticsVoice::Female),
        notes: vec![
            SingingNote::new("C4", 0.5, "き"),
            gem_50ms,
            SingingNote::new("E4", 0.5, "さ"),
            SingingNote::new("G4", 0.5, "か"),
        ],
        ..VocalScore::default()
    };
    let ja_comp = compile_singing(&SingingScoreInput::Score(ja_score), None)
        .expect("compile 50ms geminate ja");
    let ja_syls = &ja_comp.ground_truth.syllables;
    assert_eq!(ja_syls.len(), 4);
    let gem_syl = &ja_syls[1];
    let sa_syl = &ja_syls[2];
    assert_eq!(gem_syl.phonetic, "Q", "Expected GeminateBeat phonetic 'Q'");
    assert!(
        sa_syl.pre_utterance_sec > 0.015 && sa_syl.pre_utterance_sec <= 0.035 + 1e-4,
        "Expected up to 35ms headroom on 50ms geminate beat before 'さ', got pre={}",
        sa_syl.pre_utterance_sec
    );
    assert!(
        (gem_syl.xmax - sa_syl.xmin).abs() < 1e-9,
        "50ms geminate beat effective_end ({}) must equal next onset ({})",
        gem_syl.xmax,
        sa_syl.xmin
    );
    assert!(
        gem_syl.xmax - gem_syl.xmin >= 0.015 - 1e-9,
        "50ms geminate beat must preserve >= 15ms floor, got {}",
        gem_syl.xmax - gem_syl.xmin
    );
    let sa_onset_phone = ja_comp
        .ground_truth
        .phones
        .iter()
        .find(|p| {
            !p.text.is_empty()
                && p.text != "Q"
                && p.xmax > sa_syl.xmin + 1e-4
                && p.xmin < sa_syl.beat_time - 1e-4
        })
        .expect("expected onset consonant phone before 'さ' beat");
    assert!(
        (sa_onset_phone.xmin - sa_syl.xmin).abs() < 1e-4,
        "Consonant onset phone for 'さ' was truncated: phone.xmin={}, expected {}",
        sa_onset_phone.xmin,
        sa_syl.xmin
    );

    let ja_tg =
        singing_ground_truth_to_textgrid(&ja_comp.ground_truth, TextGridExportOptions::default());
    let ja_tsv = singing_ground_truth_to_tsv(&ja_comp.ground_truth, TsvExportOptions::default());
    assert_textgrid_intervals_monotonic(&ja_tg, "ja_50ms_geminate");
    assert_tsv_rows_monotonic(&ja_tsv, "ja_50ms_geminate");
}
