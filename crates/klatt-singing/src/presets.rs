//! Curated globally public-domain multilingual singing score presets (`presets`).
//!
//! Includes 10 expressive, copyright-safe public-domain works across 4 language groups:
//! - Mandarin (`zh`): 3 presets (`zh_molihua`, `zh_songbie`, `zh_manjianghong`)
//! - Japanese (`ja`): 3 presets (`ja_sakura`, `ja_kojo_no_tsuki`, `ja_haru_no_ogawa`)
//! - English (`en`): 3 presets (`en_amazing_grace`, `en_scarborough_fair`, `en_auld_lang_syne`)
//! - Cantonese / Universal IPA (`ipa` / `yue`): 1 preset (`yue_jyut_gwong_gwong`)

use klatt_types::PhoneticsVoice;

use crate::types::{
    MandarinSingingToneMode, SingingLanguage, SingingPresetCategory, SingingPresetGroup,
    SingingPresetItem, SingingStyle,
};

pub const MANDARIN_SINGING_PRESETS: &[SingingPresetItem] = &[
    SingingPresetItem {
        id: "zh_molihua",
        lang: SingingLanguage::Zh,
        title: "茉莉花",
        subtitle: "江南民歌 · 完整单段五声徵调式",
        category: SingingPresetCategory::Folk,
        voice: PhoneticsVoice::Female,
        style: SingingStyle::Ballad,
        bpm: 82.0,
        key: Some("D"),
        tone_mode: Some(MandarinSingingToneMode::Ornamental),
        highlights: &["依字行腔润腔", "倚音与滑音拖腔", "@rit 渐慢收尾"],
        description: "Complete single-stanza Jiangnan pentatonic folk melody showcasing ornamental grace scoops, portamento melismas (~), head-voice high D5 bloom, and a gentle @rit 82->64 cadence. / 完整单段江南五声徵调式民歌，展示依字行腔、前倚音与滑音拖腔、D5 头声轻扬及 @rit 渐慢柔声收尾。",
        lyrics_preview: "好一朵美丽的茉莉花，芬芳美丽满枝桠，又香又白人人夸，让我来将你摘下，送给别人家",
        dsl: "@bpm 82 @lang zh @voice female @style ballad @tonemode ornamental @key D4\n\
3/1[dyn=0.70,breathiness=0.14] 好  3/0.5[dyn=0.72] 一  5/0.5[dyn=0.76] 朵  6/0.5[dyn=0.80] 美  1'/0.5~[dyn=0.82] -  1'/0.5[dyn=0.80] 丽  6/0.5[dyn=0.74] 的  |  5/1[dyn=0.76] 茉  5/0.5[dyn=0.74] 莉  6/0.5~[dyn=0.78] -  5/1.5[dyn=0.72] 花  0/0.5 换气\n\
3/1[dyn=0.78] 好  3/0.5[dyn=0.80] 一  5/0.5[dyn=0.84] 朵  (5)6/0.5[dyn=0.86] 美  1'/0.5~[dyn=0.88] -  1'/0.5[dyn=0.86] 丽  6/0.5[dyn=0.80] 的  |  5/1[dyn=0.82] 茉  5/0.5[dyn=0.80] 莉  6/0.5~[dyn=0.84] -  5/1.5[dyn=0.78] 花  0/0.5 换气\n\
5/1[dyn=0.82] 芬  5/1[dyn=0.84] 芳  5/1[dyn=0.86] 美  3/0.5[dyn=0.80] 丽  5/0.5~[dyn=0.84] -  |  (5)6/1[dyn=0.88] 满  6/1[dyn=0.86] 枝  5/1.5[dyn=0.80] 桠  0/0.5 换气\n\
3/1[dyn=0.80] 又  2/0.5[dyn=0.76] 香  3/0.5~[dyn=0.80] -  5/1[dyn=0.84] 又  3/0.5[dyn=0.80] 白  2/0.5~[dyn=0.76] -  |  1/1[dyn=0.74] 人  1/0.5[dyn=0.76] 人  2/0.5~[dyn=0.80] -  1/1.5[dyn=0.74] 夸  0/0.5 换气\n\
3/0.5[dyn=0.82] 让  2/0.5~[dyn=0.80] -  1/0.5[dyn=0.78] 我  3/0.5~[dyn=0.82] -  2/1.5[dyn=0.84] 来  3/0.5[dyn=0.86] 将  |  5/1[dyn=0.90] 你  (5)6/0.5[dyn=0.92] 摘  1'/0.5~[dyn=0.95,register=head] -  5/1.5[dyn=0.84] 下  0/0.5 换气\n\
2/1[dyn=0.76] 送  3/0.5[dyn=0.78] 给  5/0.5~[dyn=0.80] -  2/0.5[dyn=0.74] 别  3/0.5[dyn=0.76] -  1/0.5[dyn=0.70] 人  6,/0.5~[dyn=0.66] -  |  5,/1.5[dyn=0.64,breathiness=0.16] 家  0/0.5 换气\n\
@rit 82->64 /8\n\
6,/1[dyn=0.68] 茉  1/1[dyn=0.72] 莉  |  2/1.5[dyn=0.76] 花  3/0.5[dyn=0.74] 呀  1/0.5[dyn=0.70] 茉  2/0.5~[dyn=0.72] -  1/0.5[dyn=0.66] 莉  6,/0.5~[dyn=0.62] -  |  5,/2.5^[dyn=0.56,breathiness=0.24] 花",
    },
    SingingPresetItem {
        id: "zh_songbie",
        lang: SingingLanguage::Zh,
        title: "送别",
        subtitle: "李叔同词 · 经典学堂乐歌完整第一段",
        category: SingingPresetCategory::Ballad,
        voice: PhoneticsVoice::Male,
        style: SingingStyle::BreathyBallad,
        bpm: 74.0,
        key: Some("Eb"),
        tone_mode: Some(MandarinSingingToneMode::Ornamental),
        highlights: &["男中音气声叙事", "混声高潮推起", "叹息尾音与 @rit"],
        description: "Complete first stanza of Li Shutong's classic farewell ballad (1915, public domain) featuring intimate breathy baritone phrasing, chest-to-mix climax on 天之涯/地之角, sigh releases (^), and a tender @rit 74->56 fadeout. / 李叔同经典学堂乐歌完整第一段，展示男中音气声叙事、副歌混声推起、长音叹息收尾与 @rit 渐慢余韵。",
        lyrics_preview: "长亭外，古道边，芳草碧连天，晚风拂柳笛声残，夕阳山外山，天之涯，地之角，知交半零落",
        dsl: "@bpm 74 @lang zh @voice male @style breathy_ballad @tonemode ornamental @key Eb3\n\
5/1[dyn=0.66,breathiness=0.22] 长  3/0.5[dyn=0.68] 亭  5/0.5~[dyn=0.72] -  1'/2[dyn=0.76] 外  |  6/1[dyn=0.74] 古  1'/1[dyn=0.78] 道  5/1.5[dyn=0.70,breathiness=0.18] 边  0/0.5 换气\n\
5/1[dyn=0.70] 芳  1/0.5[dyn=0.66] 草  2/0.5~[dyn=0.70] -  3/1[dyn=0.74] 碧  2/0.5[dyn=0.70] 连  1/0.5~[dyn=0.68] -  |  2/3^[dyn=0.66,breathiness=0.24] 天  0/1 换气\n\
5/1[dyn=0.72] 晚  3/0.5[dyn=0.74] 风  5/0.5~[dyn=0.78] -  1'/1.5[dyn=0.82] 拂  7/0.5[dyn=0.78] 柳  |  6/1[dyn=0.80] 笛  1'/1[dyn=0.82] 声  5/1.5[dyn=0.74] 残  0/0.5 换气\n\
5/1[dyn=0.72] 夕  2/0.5[dyn=0.68] 阳  3/0.5~[dyn=0.72] -  4/1.5[dyn=0.76] 山  7,/0.5[dyn=0.66] 外  |  1/3^[dyn=0.64,breathiness=0.24] 山  0/1 换气\n\
(5)6/1[dyn=0.84] 天  1'/1[dyn=0.88] 之  1'/2[dyn=0.92,register=mix] 涯  |  7/1[dyn=0.86] 地  6/0.5[dyn=0.84] 之  7/0.5~[dyn=0.88] -  1'/1.5[dyn=0.90,register=mix] 角  0/0.5 换气\n\
6/0.5[dyn=0.84] 知  7/0.5~[dyn=0.86] -  1'/0.5[dyn=0.88] 交  6/0.5~[dyn=0.82] -  6/0.5[dyn=0.78] 半  5/0.5~[dyn=0.76] -  3/0.5[dyn=0.72] 零  1/0.5~[dyn=0.68] -  |  2/3^[dyn=0.66,breathiness=0.24] 落  0/1 换气\n\
5/1[dyn=0.74] 一  3/0.5[dyn=0.76] 壶  5/0.5~[dyn=0.80] -  1'/1.5[dyn=0.84] 浊  7/0.5[dyn=0.80] 酒  |  6/1[dyn=0.80] 尽  1'/1[dyn=0.82] 余  5/1.5[dyn=0.74] 欢  0/0.5 换气\n\
@rit 74->56 /8\n\
5/1[dyn=0.70,breathiness=0.22] 今  2/0.5[dyn=0.66] 宵  3/0.5~[dyn=0.70] -  4/1.5[dyn=0.72] 别  7,/0.5[dyn=0.62,breathiness=0.26] 梦  |  1/3.5^[dyn=0.54,breathiness=0.32] 寒",
    },
    SingingPresetItem {
        id: "zh_manjianghong",
        lang: SingingLanguage::Zh,
        title: "满江红·怒发冲冠",
        subtitle: "岳飞词 · 传统古曲豪迈强混",
        category: SingingPresetCategory::Classical,
        voice: PhoneticsVoice::MaleBright,
        style: SingingStyle::RockBelt,
        bpm: 84.0,
        key: Some("G"),
        tone_mode: Some(MandarinSingingToneMode::Neutral),
        highlights: &["rock_belt 强混嘶吼", "register=belt 胸混高音", "falloff 豪迈甩腔"],
        description: "Heroic traditional setting of Yue Fei's Song-dynasty Ci (upper stanza, public domain) showcasing bright tenor rock_belt register, pressed tension (+0.22..+0.26), vocal growl grit, dramatic falloff endings, and @rit 84->58 finale. / 岳飞《满江红》上阕传统古曲豪迈演绎，展示男高音 rock_belt 强混、声带张力与轻微嘶吼质感、豪放甩腔与重音渐慢收束。",
        lyrics_preview: "怒发冲冠，凭栏处、潇潇雨歇，抬望眼、仰天长啸，壮怀激烈，莫等闲、白了少年头，空悲切",
        dsl: "@bpm 84 @lang zh @voice male_bright @style rock_belt @tonemode neutral @key G3\n\
3/1[dyn=0.88,register=belt,tension=0.22,growl=0.18] 怒  5/1[dyn=0.92,register=belt,tension=0.24,growl=0.22] 发  5,/0.5[dyn=0.94,register=belt,tension=0.24,growl=0.20] 冲  6,/0.5~ -  |  1/1[dyn=0.92,register=belt,tension=0.22,growl=0.18] 冠\n\
2/1[dyn=0.78] 凭  3/0.5[dyn=0.80] 栏  2/0.5~ -  1/1.5[dyn=0.74,falloff] 处  0/0.5 换气\n\
6,/1[dyn=0.72,tension=-0.06] 潇  5,/0.5[dyn=0.70] 潇  6,/0.5~ -  1/0.5[dyn=0.76] 雨  2/0.5~ -  3/0.5 -  5/0.5 -  |  2/3[dyn=0.78,falloff] 歇  0/1 换气\n\
(2)3/1[dyn=0.86,register=belt,tension=0.18] 抬  1/0.5[dyn=0.84] 望  3/0.5~ -  5/1.5[dyn=0.90,register=belt,tension=0.22] 眼  0/0.5 换气\n\
(6)1'/0.5[dyn=0.98,register=belt,tension=0.26,growl=0.24] 仰  5/0.5[dyn=0.92,register=belt,tension=0.22,growl=0.18] 天  6/0.5[dyn=0.95,register=belt,tension=0.24,growl=0.22] 长  3/0.5~ -  2/1.5[dyn=0.92,register=belt,tension=0.20,falloff] 啸  0/0.5 换气\n\
1/0.75[dyn=0.92,register=belt,tension=0.24,growl=0.22] 壮  3/0.25[dyn=0.90,register=belt,tension=0.22] 怀  2/0.5[dyn=0.94,register=belt,tension=0.24,growl=0.20] 激  1/0.25~ -  6,/0.25 -  5,/1.5[dyn=0.88,register=belt,tension=0.18,falloff] 烈  0/0.5 换气\n\
5/1[dyn=0.82] 三  5/0.5[dyn=0.82] 十  6/0.5~ -  3/1[dyn=0.84] 功  3/0.5[dyn=0.82] 名  1/0.5~ -  |  2/1.5[dyn=0.78] 尘  3/0.5[dyn=0.80] 与  2/1.5[dyn=0.76,falloff] 土  0/0.5 换气\n\
(2)3/1.5[dyn=0.86,register=belt,tension=0.16] 八  5/0.5[dyn=0.88] 千  1'/1[dyn=0.95,register=belt,tension=0.24,growl=0.20] 里  6/0.5[dyn=0.88] 路  5/0.5~ -  |  3/1[dyn=0.82] 云  2/0.5[dyn=0.80] 和  3/0.25~ -  2/0.25 -  1/1.5[dyn=0.78,falloff] 月  0/0.5 换气\n\
5,/1[dyn=0.94,register=belt,tension=0.24,growl=0.22] 莫  1/0.5[dyn=0.92,register=belt,tension=0.22,growl=0.18] 等  2/0.5[dyn=0.92,register=belt,tension=0.22] 闲  3/1[dyn=0.88,register=belt,tension=0.18] 白  5/1[dyn=0.90,register=belt,tension=0.20] 了  |  (6)1'/1.5[dyn=0.96,register=belt,tension=0.25,growl=0.22] 少  2/0.5[dyn=0.86] 年  3/1.5[dyn=0.88,register=belt,tension=0.18,falloff] 头  0/0.5 换气\n\
@rit 84->58 /4\n\
2/1[dyn=0.92,register=belt,tension=0.24,growl=0.20] 空  1/0.5[dyn=0.90,register=belt,tension=0.22] 悲  6,/0.5~ -  5,/2.5[dyn=0.94,register=belt,tension=0.26,growl=0.18,falloff] 切",
    },
];

pub const JAPANESE_SINGING_PRESETS: &[SingingPresetItem] = &[
    SingingPresetItem {
        id: "ja_sakura",
        lang: SingingLanguage::Ja,
        title: "さくらさくら",
        subtitle: "日本古謡 · 都節音階完整全曲",
        category: SingingPresetCategory::Classical,
        voice: PhoneticsVoice::Female,
        style: SingingStyle::Classical,
        bpm: 74.0,
        key: Some("Am"),
        tone_mode: None,
        highlights: &["都節五音音階", "しゃくり与倚音潤腔", "@rit 渐慢收束"],
        description: "Complete traditional Edo-period Miyako-bushi pentatonic song showcasing delicate shakuri scoops, grace notes, crisp alveolar taps [ɾ], dynamic phrasing arcs, and a graceful @rit 74->56 closing. / 完整日本江户古谣都节音阶名曲，展示细腻しゃくり润腔、前倚音、敏捷舌尖闪音 [ɾ] 与 @rit 渐慢收束。",
        lyrics_preview: "さくら さくら やよいの そらは みわたす かぎり かすみか くもか においぞ いずる いざや いざや みにゆかん",
        dsl: "@bpm 74 @lang ja @voice female @style classical\n\
A4/1[dyn=0.68] さ  A4/1[dyn=0.70] く  B4/2[dyn=0.72,shakuri] ら  |  A4/1[dyn=0.70] さ  A4/1[dyn=0.72] く  (A4)B4/1.5[dyn=0.74] ら  0/0.5 br\n\
A4/1[dyn=0.72] や  B4/1[dyn=0.75] よ  C5/1[dyn=0.78,shakuri] い  B4/1[dyn=0.74] の  |  A4/1[dyn=0.72] そ  B4/0.5[dyn=0.74] ら  A4/0.5~[dyn=0.70] -  F4/1.5[dyn=0.68] わ  0/0.5 br\n\
E4/1[dyn=0.68] み  C4/1[dyn=0.66] わ  E4/1[dyn=0.70] た  F4/1[dyn=0.72] す  |  E4/1[dyn=0.70] か  (F4)E4/0.5[dyn=0.72] ぎ  C4/0.5~[dyn=0.68] -  B3/1.5[dyn=0.65] り  0/0.5 br\n\
A4/1[dyn=0.80] か  B4/1[dyn=0.84] す  C5/1[dyn=0.86,shakuri] み  B4/1[dyn=0.84] か  |  A4/1[dyn=0.82] く  (C5)B4/0.5[dyn=0.85] も  A4/0.5~[dyn=0.80] -  F4/1.5[dyn=0.76] か  0/0.5 br\n\
E4/1[dyn=0.74] に  C4/1[dyn=0.72] お  E4/1[dyn=0.75] い  F4/1[dyn=0.76] ぞ  |  E4/1[dyn=0.72] い  (F4)E4/0.5[dyn=0.74] ず  C4/0.5~[dyn=0.70] -  B3/1.5[dyn=0.66] る  0/0.5 br\n\
A4/1[dyn=0.78] い  A4/1[dyn=0.80] ざ  B4/2[dyn=0.82,shakuri] や  |  A4/1[dyn=0.76] い  A4/1[dyn=0.78] ざ  (A4)B4/1.5[dyn=0.80] や  0/0.5 br\n\
@rit 74->56 /6\n\
E4/1[dyn=0.72] み  F4/1[dyn=0.74] に  (C5)B4/0.5[dyn=0.76,shakuri] ゆ  A4/0.5~[dyn=0.72] -  F4/1[dyn=0.66] か  |  E4/2^[dyn=0.58] ん",
    },
    SingingPresetItem {
        id: "ja_kojo_no_tsuki",
        lang: SingingLanguage::Ja,
        title: "荒城の月",
        subtitle: "滝廉太郎曲・土井晩翠詞 · 歌劇風男中音",
        category: SingingPresetCategory::Classical,
        voice: PhoneticsVoice::Male,
        style: SingingStyle::Opera,
        bpm: 68.0,
        key: Some("Bm"),
        tone_mode: None,
        highlights: &["opera 歌唱共振峰簇", "こぶし・しゃくり演歌装飾", "漢字 + モーラ自動分割"],
        description: "Dramatic Meiji-era art song (Taki Rentaro / Doi Bansui, public domain) in baritone opera style featuring the Singer's Formant Cluster, expressive shakuri and kobushi ornaments, Kanji '+' mora splitting, and a haunting @rit 68->44 sigh-falloff ending. / 泷廉太郎与土井晚翠明治经典艺术歌曲，以男中音歌剧唱法演绎，融合歌唱共振峰簇、しゃくり/こぶし装饰音、汉字 + 拍点拆分与苍凉渐慢收束。",
        lyrics_preview: "春高楼の花の宴、めぐる盃影さして、千代の松が枝分けいでし、昔の光今いずこ",
        dsl: "@bpm 68 @lang ja @voice male @style opera @leadsilence 0.1 @tailsilence 0.35\n\
F#3/0.5 春  F#3/0.5 +  B3/0.5 こ  C#4/0.5 う  D4/0.5[dyn=0.88] ろ  C#4/0.5 う  B3/1[dyn=0.86] の  |  G3/0.5[shakuri,dyn=0.90] 花  G3/0.5 +  F#3/0.5 の  E#3/0.5[kobushi,dyn=0.92,tension=0.14] え  F#3/1[dyn=0.86] ん  0/0.5  0/0.5 br\n\
F#3/0.5 め  F#3/0.5 ぐ  B3/0.5 る  C#4/0.5 さ  D4/0.5[dyn=0.90,register=mix] か  C#4/0.5 ず  B3/1[dyn=0.86] き  |  G3/0.5 か  E3/0.5 げ  F#3/0.75[shakuri] さ  F#3/0.25 し  B2/1[dyn=0.78,tension=-0.08] て  0/0.5  0/0.5 br\n\
D3/0.5[dyn=0.76] ち  D3/0.5 よ  C#3/0.5 の  B2/0.5 ま  G3/0.75[shakuri,dyn=0.88] つ  G3/0.25 が  F#3/1[kobushi,dyn=0.86] え  |  E3/0.5 わ  F#3/0.5 け  G3/0.75[dyn=0.86] い  G3/0.25 で  F#3/1[dyn=0.84] し  0/0.5  0/0.5 br\n\
F#3/0.5[dyn=0.86] む  F#3/0.5 か  B3/0.5[shakuri,dyn=0.90] し  C#4/0.5 の  (E4)D4/0.5[dyn=0.92,register=mix,tension=0.14] ひ  C#4/0.5[kobushi,dyn=0.90] か  B3/1[dyn=0.86] り  |  @rit 68->44 /4  G3/0.5[dyn=0.80] 今  E3/0.5 +  F#3/0.75[shakuri,dyn=0.76] い  F#3/0.25 ず  B2/2^[falloff,dyn=0.68,breathiness=0.22,tension=-0.12] こ",
    },
    SingingPresetItem {
        id: "ja_haru_no_ogawa",
        lang: SingingLanguage::Ja,
        title: "春の小川",
        subtitle: "岡野貞一曲・高野辰之詞 · 軽快アニソン風",
        category: SingingPresetCategory::Pop,
        voice: PhoneticsVoice::FemaleBright,
        style: SingingStyle::Anime,
        bpm: 116.0,
        key: Some("D"),
        tone_mode: None,
        highlights: &["anime 清亮明快唱法", "連続弾音 さらさら", "漢字 + モーラ自動展開"],
        description: "Upbeat springtime shoka (1912, original public-domain lyrics) in bright anime soprano style demonstrating brisk 116 BPM P-Center beat lock, rapid alveolar taps (さらさら), Kanji '+' mora continuation, and velar assimilation of ん before げ (れんげ). / 1912 年原版公版歌词春日唱歌，以清亮明快的 anime 唱法呈现连续闪音、汉字 + 拍点自动展开与拨音软腭同化。",
        lyrics_preview: "春の小川は さらさら流る 岸のすみれや れんげの花に 匂いめでたく 色うつくしく 咲けよ咲けよと ささやく如く",
        dsl: "@bpm 116 @lang ja @voice female_bright @style anime @leadsilence 0 @tailsilence 0.25\n\
F#4/1[dyn=0.82] 春  A4/1[dyn=0.88] +  (A4)B4/1[dyn=0.92] の  A4/1~[dyn=0.84] -  |  F#4/1[dyn=0.84] お  A4/1[dyn=0.90] が  (C#5)D5/1[dyn=0.96] わ  D5/1[dyn=0.90] わ\n\
B4/1[dyn=0.92] さ  B4/1[dyn=0.86] ら  A4/1[dyn=0.88] さ  F#4/1[dyn=0.82] ら  |  D4/1[dyn=0.80] な  E4/1[dyn=0.84] が  F#4/1.5[dyn=0.86] る  0/0.5 br\n\
F#4/1[dyn=0.82] き  A4/1[dyn=0.88] し  (A4)B4/1[dyn=0.92] の  A4/1~[dyn=0.84] -  |  F#4/1[dyn=0.84] す  A4/1[dyn=0.90] み  (C#5)D5/1[dyn=0.95] れ  D5/1[dyn=0.88] や\n\
B4/1[dyn=0.90] れ  B4/1[dyn=0.84] ん  A4/1[dyn=0.88] げ  F#4/1[dyn=0.82] の  |  E4/1[dyn=0.82] 花  F#4/1[dyn=0.86] +  D4/1.5[dyn=0.80] に  0/0.5 br\n\
E4/1[dyn=0.80] に  F#4/1[dyn=0.84] お  E4/1[dyn=0.82] い  A4/1~[dyn=0.88] -  |  B4/1[dyn=0.90] め  B4/1[dyn=0.88] で  A4/1[dyn=0.92] た  (A4)B4/1[dyn=0.95] く\n\
(C#5)D5/1[dyn=0.98] い  D5/1[dyn=0.94] ろ  C#5/1[dyn=0.90] う  B4/1[dyn=0.88] つ  |  A4/1[dyn=0.86] く  A4/1[dyn=0.84] し  F#4/1.5[dyn=0.82] く  0/0.5 br\n\
F#4/1[dyn=0.86] さ  A4/1[dyn=0.90] け  (A4)B4/1[dyn=0.94] よ  A4/1~[dyn=0.86] -  |  F#4/1[dyn=0.88] さ  A4/1[dyn=0.92] け  (C#5)D5/1[dyn=0.98] よ  D5/1[dyn=0.90] と\n\
B4/1[dyn=0.88] さ  B4/1[dyn=0.84] さ  A4/1[dyn=0.82] や  F#4/1[dyn=0.78] く  |  @rit 116->90 /4  E4/1[dyn=0.78] ご  F#4/1[dyn=0.80] と  D4/2[dyn=0.74] く",
    },
];

pub const ENGLISH_SINGING_PRESETS: &[SingingPresetItem] = &[
    SingingPresetItem {
        id: "en_amazing_grace",
        lang: SingingLanguage::En,
        title: "Amazing Grace",
        subtitle: "John Newton (1779) · New Britain in F Major",
        category: SingingPresetCategory::Ballad,
        voice: PhoneticsVoice::FemaleWarm,
        style: SingingStyle::Ballad,
        bpm: 80.0,
        key: Some("F"),
        tone_mode: None,
        highlights: &["3-Syllable + Chain", "C5 Mix-Register Climax", "Grace Notes & @rit"],
        description: "Expressive F-major rendition of the classic pentatonic hymn in warm mezzo voice, featuring 3-syllable '+' continuation (Amazing + +), grace-note appoggiaturas, portamento melismas, a soaring C5 mix climax, and a reverent @rit 80->62 ending. / F 大调温润女中音演绎经典五声赞美民谣，展示三音节 + 续接、前倚音、C5 混声高潮与渐慢叹息收尾。",
        lyrics_preview: "Amazing grace, how sweet the sound, that saved a wretch like me; I once was lost, but now am found, was blind, but now I see",
        dsl: "@bpm 80 @lang en @voice female_warm @style ballad\n\
C4/1[dyn=0.68,tension=-0.06] Amazing  F4/2[dyn=0.72] +  A4/0.5~[dyn=0.74] +  F4/0.5~[dyn=0.70] -  |  (G4)A4/2[dyn=0.78] grace  G4/1[dyn=0.74] how  |  F4/2[dyn=0.76] sweet  D4/1[dyn=0.72] the  |  C4/1.5^[dyn=0.68,tension=-0.08] sound  0/0.5 br  C4/1[dyn=0.74] that\n\
F4/2[dyn=0.80] saved  A4/0.5~[dyn=0.82] a  F4/0.5~[dyn=0.78] -  |  (G4)A4/2[dyn=0.85] wretch  G4/1[dyn=0.82] like  |  C5/4.5[dyn=0.88,tension=0.08,register=mix] me  0/0.5 br  A4/1[dyn=0.86] I\n\
C5/1.5[dyn=0.94,tension=0.14,register=mix] once  A4/0.5~[dyn=0.90,tension=0.10,register=mix] -  C5/0.5[dyn=0.92,tension=0.12,register=mix] was  A4/0.5~[dyn=0.88,tension=0.08,register=mix] -  |  F4/2[dyn=0.86,tension=0.06] lost  C4/1[dyn=0.80] but  |  (C4)D4/1.5[dyn=0.84] now  F4/0.5~[dyn=0.86] -  F4/0.5[dyn=0.84] am  D4/0.5~[dyn=0.80] -  |  C4/1.5^[dyn=0.78] found  0/0.5 br  C4/1[dyn=0.76] was\n\
F4/2[dyn=0.82] blind  A4/0.5~[dyn=0.80] but  F4/0.5~[dyn=0.76] -  |  @rit 80->62 /7 (G4)A4/2[dyn=0.78] now  G4/1[dyn=0.72,tension=-0.06] I  |  F4/4^[dyn=0.66,tension=-0.10] see",
    },
    SingingPresetItem {
        id: "en_scarborough_fair",
        lang: SingingLanguage::En,
        title: "Scarborough Fair",
        subtitle: "Traditional English Dorian Ballad · Breathy Folk",
        category: SingingPresetCategory::Folk,
        voice: PhoneticsVoice::Female,
        style: SingingStyle::BreathyBallad,
        bpm: 88.0,
        key: Some("Edor"),
        tone_mode: None,
        highlights: &["E Dorian Modal Color", "Breathy Head Voice E5", "Inline /IPA/ + Multi-Syllable"],
        description: "Ethereal E-Dorian folk ballad (100% traditional public-domain stanza) showcasing breathy_ballad texture, airy D5-E5 head register, multi-syllable '+' splitting (Scarborough, rosemary, Remember), inline /tʰaɪm/ pronunciation, and a hushed @rit 88->62 ending. / 空灵 E 多利亚调式传统英格兰民谣，展示气声头声 E5、多音节自动拆分、内联 /IPA/ 纠音与轻柔渐慢收束。",
        lyrics_preview: "Are you going to Scarborough Fair? Parsley, sage, rosemary and thyme; Remember me to one who lives there, she once was a true love of mine",
        dsl: "@bpm 88 @lang en @voice female @style breathy_ballad @leadsilence 0.15 @tailsilence 0.45\n\
E4/2[dyn=0.72,breathiness=0.34,tension=-0.16] Are  E4/1[dyn=0.74,breathiness=0.34,tension=-0.16] you  |  B4/1[dyn=0.78,breathiness=0.32,tension=-0.16] going  B4/1[dyn=0.76,breathiness=0.32,tension=-0.16] +  B4/1[dyn=0.74,breathiness=0.34,tension=-0.16] to  |  F#4/1.5[dyn=0.76,breathiness=0.34,tension=-0.16] Scarborough  G4/0.5~[dyn=0.74,breathiness=0.34,tension=-0.16] +  F#4/1~[dyn=0.72,breathiness=0.36,tension=-0.16] +  |  E4/3^[dyn=0.68,breathiness=0.38,tension=-0.18] Fair  0/0.5  0/0.5 br\n\
B4/1[dyn=0.74,breathiness=0.32,tension=-0.16] Parsley  D5/1~[dyn=0.78,breathiness=0.34,tension=-0.16,register=head] +  |  E5/2[dyn=0.82,breathiness=0.36,tension=-0.16,register=head] sage  D5/1~[dyn=0.78,breathiness=0.35,tension=-0.16,register=head] rosemary  |  B4/1[dyn=0.75,breathiness=0.34,tension=-0.16,register=head] +  C#5/1~[dyn=0.78,breathiness=0.34,tension=-0.16,register=head] +  A4/1[dyn=0.72,breathiness=0.36,tension=-0.16] and  |  B4/4^[dyn=0.70,breathiness=0.38,tension=-0.18] /tʰaɪm/  0/0.5  0/0.5 br\n\
E5/1[dyn=0.78,breathiness=0.36,tension=-0.16,register=head] Remember  E5/2[dyn=0.82,breathiness=0.35,tension=-0.16,register=head] +  E5/1[dyn=0.78,breathiness=0.36,tension=-0.16,register=head] +  |  D5/2~[dyn=0.76,breathiness=0.35,tension=-0.16,register=head] me  B4/1[dyn=0.74,breathiness=0.34,tension=-0.16] to  |  B4/1[dyn=0.75,breathiness=0.33,tension=-0.16] one  A4/1[dyn=0.72,breathiness=0.34,tension=-0.16] who  G4/1[dyn=0.70,breathiness=0.35,tension=-0.16] lives  |  F#4/1[dyn=0.70,breathiness=0.36,tension=-0.16] there  D4/3~^[dyn=0.64,breathiness=0.38,tension=-0.18] -  0/1.5  0/0.5 br\n\
E4/2[dyn=0.70,breathiness=0.34,tension=-0.16] She  B4/1~[dyn=0.76,breathiness=0.32,tension=-0.16] once  |  A4/2[dyn=0.74,breathiness=0.34,tension=-0.16] was  G4/1[dyn=0.70,breathiness=0.36,tension=-0.16] a  |  @rit 88->62 /6  F#4/1[dyn=0.68,breathiness=0.36,tension=-0.17] true  E4/1~[dyn=0.66,breathiness=0.38,tension=-0.18] love  D4/1[dyn=0.62,breathiness=0.40,tension=-0.19] of  |  E4/4.5~^[dyn=0.56,breathiness=0.42,tension=-0.20] mine",
    },
    SingingPresetItem {
        id: "en_auld_lang_syne",
        lang: SingingLanguage::En,
        title: "Auld Lang Syne (Verse & Chorus)",
        subtitle: "Robert Burns (1788) · Bass-Baritone Choir Style",
        category: SingingPresetCategory::Folk,
        voice: PhoneticsVoice::MaleDeep,
        style: SingingStyle::Choir,
        bpm: 82.0,
        key: Some("C"),
        tone_mode: None,
        highlights: &["Bass-Baritone G2-C4", "Choir Style + Full Chorus", "Inline /IPA/ Syllables"],
        description: "Full verse + chorus rendition of Robert Burns's Scottish anthem (1788, public domain) in resonant male_deep choir style, spanning G2-C4 with pure low-register close vowels, inline /IPA/ syllables, dynamic chorus lift, and a solemn @rit 82->60 close. / 男低音合唱质感演绎罗伯特·彭斯经典苏格兰民谣完整主歌与副歌，展示 G2-C4 浑厚胸声、内联 /IPA/ 音节与副歌庄重渐慢收尾。",
        lyrics_preview: "Should auld acquaintance be forgot, and never brought to mind? For auld lang syne, my dear, we'll take a cup o' kindness yet",
        dsl: "@bpm 82 @lang en @voice male_deep @style choir\n\
G2/1[dyn=0.70,tension=-0.08] Should  |  C3/1.5[dyn=0.72,tension=-0.06] auld  C3/0.5[dyn=0.68,tension=-0.06] /ə/  C3/1[dyn=0.72,tension=-0.04] /ˈkweɪn/  E3/1[dyn=0.72,tension=-0.06] /təns/\n\
D3/1.5[dyn=0.72,tension=-0.06] be  C3/0.5[dyn=0.70,tension=-0.06] forgot  D3/1~[dyn=0.74,tension=-0.04] +  E3/1[dyn=0.72,tension=-0.06] and\n\
C3/1.5[dyn=0.72,tension=-0.06] never  C3/0.5[dyn=0.70,tension=-0.06] +  E3/1[dyn=0.74,tension=-0.04] brought  G3/1~[dyn=0.76,tension=-0.02] to  |  A3/2.5[dyn=0.78,tension=-0.02] mind  0/0.5 br  A3/1[dyn=0.74,tension=-0.04] Should\n\
G3/1.5~[dyn=0.76,tension=-0.04] auld  E3/0.5[dyn=0.70,tension=-0.06] /ə/  E3/1[dyn=0.74,tension=-0.04] /ˈkweɪn/  C3/1[dyn=0.72,tension=-0.06] /təns/\n\
D3/1.5[dyn=0.72,tension=-0.06] be  C3/0.5[dyn=0.70,tension=-0.06] forgot  D3/1~[dyn=0.74,tension=-0.04] +  E3/1[dyn=0.72,tension=-0.06] and\n\
C3/1.5[dyn=0.72,tension=-0.06] days  A2/0.5[dyn=0.70,tension=-0.08] of  A2/1[dyn=0.72,tension=-0.08] auld  G2/1[dyn=0.70,tension=-0.08] lang  |  C3/2.5[dyn=0.74,tension=-0.08] syne  0/0.5 br\n\
A3/1[dyn=0.86,tension=0.04] For  |  G3/1.5~[dyn=0.90,tension=0.06] auld  E3/0.5[dyn=0.88,tension=0.04] -  E3/1~[dyn=0.90,tension=0.06] lang  C3/1[dyn=0.86,tension=0.02] -\n\
D3/1.5[dyn=0.88,tension=0.04] syne  C3/0.5[dyn=0.84,tension=0.00] my  D3/1[dyn=0.86,tension=0.02] dear  A3/1~[dyn=0.88,tension=0.05] for\n\
G3/1.5~[dyn=0.90,tension=0.06] auld  E3/0.5[dyn=0.88,tension=0.04] -  E3/1~[dyn=0.90,tension=0.06] lang  G3/1[dyn=0.90,tension=0.06] -  |  A3/2.5[dyn=0.92,tension=0.08] syne  0/0.5 br  C4/1[dyn=0.92,tension=0.08] we'll\n\
G3/1.5~[dyn=0.90,tension=0.06] take  E3/0.5[dyn=0.86,tension=0.02] a  E3/1[dyn=0.90,tension=0.06] cup  C3/1[dyn=0.86,tension=0.02] /ə/\n\
D3/1.5[dyn=0.88,tension=0.04] kindness  C3/0.5[dyn=0.84,tension=0.00] +  D3/1[dyn=0.86,tension=0.02] yet  @rit 82->60 /5  E3/1[dyn=0.84,tension=0.00] for\n\
C3/1.5~[dyn=0.82,tension=-0.04] auld  A2/0.5[dyn=0.78,tension=-0.06] -  A2/1~[dyn=0.78,tension=-0.06] lang  G2/1[dyn=0.74,tension=-0.08] -  |  C3/4[dyn=0.80,tension=-0.08] syne",
    },
];

pub const CANTONESE_SINGING_PRESETS: &[SingingPresetItem] = &[
    SingingPresetItem {
        id: "yue_jyut_gwong_gwong",
        lang: SingingLanguage::Ipa,
        title: "月光光（粤语 IPA）",
        subtitle: "岭南传统童谣 · 通用 IPA 入声与九声六调示范",
        category: SingingPresetCategory::Folk,
        voice: PhoneticsVoice::FemaleWarm,
        style: SingingStyle::Ballad,
        bpm: 82.0,
        key: Some("D"),
        tone_mode: None,
        highlights: &["@lang ipa 粤语歌唱", "入声唯闭韵尾 -t̚/-k̚", "圆唇前元音 [yː, œː]"],
        description: "Traditional Lingnan Cantonese lullaby sung via @lang ipa, showcasing checked unreleased entering-tone codas (-t̚, -k̚), front rounded vowels [yː, œː], labiovelar [kʷ], velar nasal onset [ŋ], grace-note phrasing, and a lullaby @rit 82->62 fadeout. / 岭南百年传统粤语童谣，通过通用 @lang ipa 引擎精准演绎入声唯闭韵尾（-t̚/-k̚）、圆唇前元音 [yː, œː]、圆唇软腭音 [kʷ] 与摇篮曲式渐慢收尾。",
        lyrics_preview: "月光光，照地堂，年卅晚，摘槟榔，槟榔香，摘子姜，子姜辣，买蒲达……月光光，照地堂",
        dsl: "@lang ipa @voice female_warm @style ballad @bpm 82 @key D4\n\
3/1[dyn=0.62] jyːt̚˨ 5/0.5[dyn=0.68] kʷɔːŋ˥˥ 6/0.5[dyn=0.72] kʷɔːŋ˥˥ 5/1.5[dyn=0.66] ~ 0/0.5 br |\n\
5/1[dyn=0.70] tsiːu˧˧ 3/0.5[dyn=0.65] tei˨˨ 2/1[dyn=0.62] tʰɔːŋ˨˩ 1/1[dyn=0.56] ~ 0/0.5 br |\n\
1/0.5[dyn=0.66] niːn˨˩ 5/1[dyn=0.74] saː˥˥ (2)3/1[dyn=0.76] maːn˨˧ 5/1[dyn=0.72] ~ 0/0.5 br |\n\
2/0.5[dyn=0.68] tsaːk̚˨ 5/1[dyn=0.74] pɐn˥˥ 3/1[dyn=0.70] lɔːŋ˨˩ 2/1[dyn=0.64] ~ 0/0.5 br |\n\
5/0.5[dyn=0.72] pɐn˥˥ 2/0.5[dyn=0.68] lɔːŋ˨˩ 6/1.5[dyn=0.80] hœːŋ˥˥ 5/1[dyn=0.74] ~ 0/0.5 br |\n\
3/0.5[dyn=0.72] tsaːk̚˨ (3)5/0.5[dyn=0.78] tsiː˧˥ 6/1.5[dyn=0.82] kœːŋ˥˥ 5/1[dyn=0.74] ~ 0/0.5 br |\n\
(3)5/0.5[dyn=0.78] tsiː˧˥ 6/1.5[dyn=0.85] kœːŋ˥˥ 3/1.5[dyn=0.76] laːt̚˨ 0/0.5 br |\n\
(2)3/1[dyn=0.72] maːi˨˧ 1/1[dyn=0.66] pʰou˨˩ 2/1.5[dyn=0.70] taːt̚˨ 0/0.5 br |\n\
1/0.5[dyn=0.66] pʰou˨˩ 2/1[dyn=0.70] taːt̚˨ (3)5/1.5[dyn=0.78] fuː˧˥ 6/0.5[dyn=0.72] ~ 0/0.5 br |\n\
3/0.5[dyn=0.72] maːi˨˧ 6/1.5[dyn=0.80] tsyː˥˥ (2)3/1.5[dyn=0.72] tʰou˨˧ 0/0.5 br |\n\
6/0.5[dyn=0.78] tsyː˥˥ (2)3/1[dyn=0.72] tʰou˨˧ 2/1[dyn=0.68] fei˨˩ 1/1[dyn=0.62] ~ 0/0.5 br |\n\
3/0.5[dyn=0.70] maːi˨˧ 2/1[dyn=0.66] ŋɐu˨˩ 1/1.5[dyn=0.62] pʰei˨˩ 6,/0.5[dyn=0.56] ~ |\n\
0/0.5 br 1/0.5[dyn=0.64] ŋɐu˨˩ 1/1[dyn=0.68] pʰei˨˩ 2/1.5[dyn=0.72] pɔːk̚˨ 0/0.5 br |\n\
(2)3/1[dyn=0.74] maːi˨˧ 2/1[dyn=0.70] lɪŋ˨˩ 5/1.5[dyn=0.78] kɔːk̚˧ 0/0.5 br |\n\
2/0.5[dyn=0.72] lɪŋ˨˩ 5/1[dyn=0.80] kɔːk̚˧ 6/1.5[dyn=0.86] tsiːm˥˥ 5/0.5[dyn=0.78] ~ 0/0.5 br |\n\
(2)3/0.5[dyn=0.76] maːi˨˧ (3)5/1[dyn=0.82] maː˨˧ 6/1.5[dyn=0.84] piːn˥˥ 5/0.5[dyn=0.74] ~ 0/0.5 br |\n\
3/1[dyn=0.62] jyːt̚˨ 5/0.5[dyn=0.66] kʷɔːŋ˥˥ 6/0.5[dyn=0.68] kʷɔːŋ˥˥ 5/2[dyn=0.60] ~ |\n\
5/1[dyn=0.64] tsiːu˧˧ 3/0.5[dyn=0.58] tei˨˨ 2/1[dyn=0.55] tʰɔːŋ˨˩ 1/1[dyn=0.50] ~ 0/0.5 br |\n\
@rit 82->62/8\n\
3/1[dyn=0.54] jyːt̚˨ 5/0.5[dyn=0.56] kʷɔːŋ˥˥ 6/1[dyn=0.58] kʷɔːŋ˥˥ 5/1.5[dyn=0.52] ~ |\n\
5/1[dyn=0.52] tsiːu˧˧ 3/0.5[dyn=0.48] tei˨˨ 2/1[dyn=0.44,breathiness=0.28] tʰɔːŋ˨˩^ 1/1.5[dyn=0.38,breathiness=0.38] ~^ |",
    },
];

pub const KOREAN_SINGING_PRESETS: &[SingingPresetItem] = &[
    SingingPresetItem {
        id: "ko_arirang",
        lang: SingingLanguage::Ko,
        title: "아리랑 (Arirang)",
        subtitle: "Korean Traditional Folk Song · Gyeonggi Arirang (G Major, 3/4)",
        category: SingingPresetCategory::Folk,
        voice: PhoneticsVoice::Female,
        style: SingingStyle::Classical,
        bpm: 84.0,
        key: Some("G Major"),
        tone_mode: None,
        highlights: &[
            "Hangul Jamo decomposition",
            "Cross-note liaison (넘어 -> 너머)",
            "Melisma vowel sustain (-) & resonant batchim tail",
        ],
        description: "Opening refrain of Gyeonggi Arirang demonstrating Korean pre-onset initials, full-beat sustained vowels, melisma sustain, cross-note liaison, and resonant batchim tails.",
        lyrics_preview: "아리랑 아리랑 아라리요 / 아리랑 고개로 넘어간다",
        dsl: "@bpm 84 @lang ko @voice female @style classical\n\
G4/1.5 아 | A4/0.5 리 | B4/1 랑 |\n\
G4/1.5 아 | A4/0.5 리 | B4/0.5 랑 D5/0.5 - |\n\
E5/1.5 아 | D5/0.5 라 | B4/0.5 리 | A4/0.5 요 G4/1.0 - |\n\
0/0.5 br |\n\
G4/1.5 아 | A4/0.5 리 | B4/1 랑 |\n\
D5/1.5 고 | B4/0.5 개 | A4/1 로 |\n\
G4/1.0 넘 | E4/0.5 어 | D4/1.5 간 | G4/1.5 다",
    },
];

pub const SINGING_PRESETS: &[SingingPresetItem] = &[
    MANDARIN_SINGING_PRESETS[0],
    MANDARIN_SINGING_PRESETS[1],
    MANDARIN_SINGING_PRESETS[2],
    JAPANESE_SINGING_PRESETS[0],
    JAPANESE_SINGING_PRESETS[1],
    JAPANESE_SINGING_PRESETS[2],
    ENGLISH_SINGING_PRESETS[0],
    ENGLISH_SINGING_PRESETS[1],
    ENGLISH_SINGING_PRESETS[2],
    KOREAN_SINGING_PRESETS[0],
    CANTONESE_SINGING_PRESETS[0],
];

pub const SINGING_PRESET_GROUPS: &[SingingPresetGroup] = &[
    SingingPresetGroup {
        lang: SingingLanguage::Zh,
        group: "普通话民歌与古典诗词",
        description: "江南五声民歌、学堂乐歌气声叙事与宋词豪迈强混示范",
        items: MANDARIN_SINGING_PRESETS,
    },
    SingingPresetGroup {
        lang: SingingLanguage::Ja,
        group: "日本語唱歌・古謡",
        description: "都節音階、歌劇風こぶし・しゃくり装飾、明快アニソン風と漢字モーラ分割実演",
        items: JAPANESE_SINGING_PRESETS,
    },
    SingingPresetGroup {
        lang: SingingLanguage::En,
        group: "English Folk & Traditional Ballads",
        description: "Multi-syllable \"+\" continuation, Dorian breathy head voice, bass-baritone choir, and inline /IPA/",
        items: ENGLISH_SINGING_PRESETS,
    },
    SingingPresetGroup {
        lang: SingingLanguage::Ko,
        group: "한국 전통 민요 (Korean Folk)",
        description: "한글 자모 분해, 음표 간 연음(넘어→너머), 장식음(-) 모음 유지 및 받침 꼬리 공명 시연",
        items: KOREAN_SINGING_PRESETS,
    },
    SingingPresetGroup {
        lang: SingingLanguage::Ipa,
        group: "粤语与通用 IPA 歌唱",
        description: "通过 @lang ipa 引擎演示粤语入声唯闭韵尾、圆唇前元音与摇篮曲润腔",
        items: CANTONESE_SINGING_PRESETS,
    },
];

const EMPTY_SINGING_PRESETS: &[SingingPresetItem] = &[];

/// Return all curated singing preset groups (`zh`, `ja`, `en`, `ipa`/`yue`).
pub const fn singing_presets() -> &'static [SingingPresetGroup] {
    SINGING_PRESET_GROUPS
}

/// Retrieve curated singing presets filtered by language (`Some("zh" | "ja" | "en" | "yue" | "ipa")`),
/// or pass `None` / `Some("all")` to return all 10 public-domain presets.
pub fn get_singing_presets(lang: Option<&str>) -> &'static [SingingPresetItem] {
    let Some(raw) = lang else {
        return SINGING_PRESETS;
    };
    let key = raw.trim().to_ascii_lowercase();
    if key.is_empty() || key == "all" || key == "auto" || key == "*" {
        return SINGING_PRESETS;
    }
    match key.as_str() {
        "zh" | "zh-cn" | "zh-hans" | "zh-hant" | "cmn" | "chinese" | "mandarin" => {
            MANDARIN_SINGING_PRESETS
        }
        "ja" | "ja-jp" | "jp" | "jpn" | "japanese" => JAPANESE_SINGING_PRESETS,
        "en" | "en-us" | "en-gb" | "eng" | "english" => ENGLISH_SINGING_PRESETS,
        "ko" | "ko-kr" | "kor" | "korean" | "kr" | "한국어" | "韩语" | "朝鲜语" => {
            KOREAN_SINGING_PRESETS
        }
        "yue" | "zh-yue" | "zh-hk" | "cantonese" | "ipa" | "xsampa" => CANTONESE_SINGING_PRESETS,
        _ => EMPTY_SINGING_PRESETS,
    }
}

/// Look up a single curated singing preset by its stable `id` (e.g. `"zh_molihua"`).
pub fn get_singing_preset_by_id(id: &str) -> Option<&'static SingingPresetItem> {
    let key = id.trim();
    if key.is_empty() {
        return None;
    }
    SINGING_PRESETS.iter().find(|p| p.id == key)
}
