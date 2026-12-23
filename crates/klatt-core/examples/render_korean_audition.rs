use std::env;
use std::fs;
use std::path::PathBuf;

use klatt_core::{
    get_singing_preset_by_id, sing_to_wav, synthesize_to_wav, SingToWavOptions, SingingScoreInput,
    SynthesizeToWavOptions,
};

fn main() {
    let out_dir = env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("audition_out"));
    fs::create_dir_all(&out_dir).expect("create output dir");

    let cases: &[(&str, &str, Option<&str>)] = &[
        (
            "01_ko_3way_contrast.wav",
            "가, 카, 까. 달, 탈, 딸. 불, 풀, 뿔.",
            Some("ko"),
        ),
        (
            "02_ko_phonology_greeting.wav",
            "안녕하세요! 한국어 발음과 학교, 국밥, 신라, 같이, 좋아 테스트입니다.",
            Some("ko"),
        ),
        (
            "03_ko_zh_en_codeswitch.wav",
            "안녕하세요, 今天是 Friday! 반갑습니다.",
            Some("auto"),
        ),
    ];

    for (filename, text, lang) in cases {
        let res = synthesize_to_wav(
            text,
            Some(&SynthesizeToWavOptions {
                lang: lang.map(|s| s.to_string()),
                ..Default::default()
            }),
        )
        .unwrap_or_else(|e| panic!("failed {filename}: {e}"));
        let path = out_dir.join(filename);
        fs::write(&path, &res.wav).expect("write wav");
        let peak = res.pcm.iter().fold(0.0_f32, |acc, &x| acc.max(x.abs()));
        let rms = (res
            .pcm
            .iter()
            .map(|&x| (x as f64) * (x as f64))
            .sum::<f64>()
            / res.pcm.len().max(1) as f64)
            .sqrt();
        println!(
            "{}: dur={:.2}s, sr={}, rms={:.4}, peak={:.4}, syls={}",
            filename,
            res.ground_truth.duration,
            res.sample_rate,
            rms,
            peak,
            res.ground_truth.syllables.len()
        );
    }

    let arirang = get_singing_preset_by_id("ko_arirang").expect("ko_arirang preset");
    let sing_res = sing_to_wav(
        &SingingScoreInput::Dsl(arirang.dsl.to_string()),
        Some(&SingToWavOptions::default()),
    )
    .expect("arirang sing_to_wav");
    let path = out_dir.join("04_ko_arirang_singing.wav");
    fs::write(&path, &sing_res.wav).expect("write arirang wav");
    let peak = sing_res
        .pcm
        .iter()
        .fold(0.0_f32, |acc, &x| acc.max(x.abs()));
    let rms = (sing_res
        .pcm
        .iter()
        .map(|&x| (x as f64) * (x as f64))
        .sum::<f64>()
        / sing_res.pcm.len().max(1) as f64)
        .sqrt();
    println!(
        "04_ko_arirang_singing.wav: dur={:.2}s, sr={}, rms={:.4}, peak={:.4}, notes={}",
        sing_res.ground_truth.duration,
        sing_res.sample_rate,
        rms,
        peak,
        sing_res.ground_truth.syllables.len()
    );
}
