import type {
  AutoDoubleTrackOptions,
  EnsembleOptions,
  PhoneticsPrinciples,
  PhoneticsVoice,
  PitchOrnament,
  SingingStyle,
} from 'klatt-lf-synth';
import type { AutomationLaneKey } from '../types/studio';

export interface MineralTrackColor {
  name: string;
  main: string;
  fill: string;
  rim: string;
  ghost: string;
}

export const MINERAL_PALETTE: readonly MineralTrackColor[] = [
  { name: '晴空靛蓝', main: '#255C99', fill: '#E8F0F8', rim: '#B4CAE2', ghost: 'rgba(37, 92, 153, 0.16)' },
  { name: '珊瑚绯', main: '#C26152', fill: '#F8EAE8', rim: '#E2BBB5', ghost: 'rgba(194, 97, 82, 0.16)' },
  { name: '琥珀赭', main: '#B07628', fill: '#F6EFE3', rim: '#DFCA9F', ghost: 'rgba(176, 118, 40, 0.16)' },
  { name: '鸢尾紫', main: '#6D5B97', fill: '#EEECF5', rim: '#C9C0DD', ghost: 'rgba(109, 91, 151, 0.16)' },
  { name: '若草绿', main: '#427A5D', fill: '#E8F2ED', rim: '#B6D3C4', ghost: 'rgba(66, 122, 93, 0.16)' },
  { name: '青瓷', main: '#2E7A80', fill: '#E6F1F2', rim: '#B2D2D5', ghost: 'rgba(46, 122, 128, 0.16)' },
  { name: '梅鼠', main: '#995971', fill: '#F3EAEF', rim: '#D7BAC8', ghost: 'rgba(153, 89, 113, 0.16)' },
  { name: '铅灰蓝', main: '#546B82', fill: '#EBEEF2', rim: '#BFCAD5', ghost: 'rgba(84, 107, 130, 0.16)' },
];

export const getTrackColor = (index: number): MineralTrackColor =>
  MINERAL_PALETTE[((index % MINERAL_PALETTE.length) + MINERAL_PALETTE.length) % MINERAL_PALETTE.length];

export const DEFAULT_PRINCIPLES: PhoneticsPrinciples = {
  openPhaseBreath: true,
  fastLandmarks: true,
  piriformNotch: true,
  unvoicedPostMix: true,
  eddyFlutter: true,
  allPassPhase: true,
  studioVoicePrint: true,
};

export const PRINCIPLES_META: Array<{
  key: keyof PhoneticsPrinciples;
  label: string;
  desc: string;
}> = [
  { key: 'openPhaseBreath', label: '开相气声调制', desc: '在 LF 声门开相期间同步调制吸入气声噪声，增强自然呼吸融合。' },
  { key: 'fastLandmarks', label: '快速声学界标', desc: '提高塞音除阻与音段切换处的包络瞬态精度。' },
  { key: 'piriformNotch', label: '梨状窝反共振', desc: '在约 4.5–5.2 kHz 模拟下咽梨状窝陷波，削弱尖刺金属感。' },
  { key: 'unvoicedPostMix', label: '清音后置混音', desc: '将擦音/爆破噪声在级联声道后独立混合，防止高频过闷。' },
  { key: 'eddyFlutter', label: '喉部微颤扰动', desc: '叠加低幅度 1/f 声带周期微颤，避免纯机械稳态嗡鸣。' },
  { key: 'allPassPhase', label: '全通相位弥散', desc: '施加轻度全通相位色散，改善耳机回放峰值因数与听感顺滑度。' },
  { key: 'studioVoicePrint', label: '棚录基底声纹', desc: '默认启用内置 6 组棚录声门残差与 64 阶腔体着色滤波器。' },
];

export const VOICE_LABELS: Record<PhoneticsVoice, { zh: string; en: string; timbre: string }> = {
  female: { zh: '标准女声', en: 'Female', timbre: '清亮均衡' },
  female_warm: { zh: '温润女声', en: 'Female Warm', timbre: '柔和抒情' },
  female_bright: { zh: '明亮女声', en: 'Female Bright', timbre: '通透流行' },
  male: { zh: '标准男声', en: 'Male', timbre: '沉稳自然' },
  male_bright: { zh: '清朗男声', en: 'Male Bright', timbre: '少年/男高' },
  male_deep: { zh: '低沉男声', en: 'Male Deep', timbre: '浑厚男低' },
};

export const SINGING_STYLES: Array<{ value: SingingStyle; label: string; api: string; hint: string }> = [
  { value: 'pop', label: '流行', api: 'pop', hint: '均衡咬字与适中颤音' },
  { value: 'ballad', label: '抒情', api: 'ballad', hint: '连贯滑音与温柔强弱' },
  { value: 'breathy_ballad', label: '气声抒情', api: 'breathy_ballad', hint: '柔和松弛、空气感强' },
  { value: 'anime', label: '动漫', api: 'anime', hint: '明亮靠前、起音利落' },
  { value: 'rock_belt', label: '摇滚强混', api: 'rock_belt', hint: '胸混压紧、张力突出' },
  { value: 'classical', label: '古典美声', api: 'classical', hint: '圆润声道与均匀颤音' },
  { value: 'opera', label: '歌剧花腔', api: 'opera', hint: '开启歌手共振峰群，高音可达 A5' },
  { value: 'choir', label: '合唱声部', api: 'choir', hint: '柔化尖锐度，便于多声部融合' },
];

export const REGISTERS: Array<{ value: string; label: string }> = [
  { value: '', label: '自动声区' },
  { value: 'chest', label: '胸声 chest' },
  { value: 'mix', label: '混声 mix' },
  { value: 'belt', label: '强混 belt' },
  { value: 'head', label: '头声 head' },
  { value: 'falsetto', label: '假声 falsetto' },
];

export const KEY_OPTIONS = [
  'C3', 'Db3', 'D3', 'Eb3', 'E3', 'F3', 'F#3', 'G3', 'Ab3', 'A3', 'Bb3', 'B3',
  'C4', 'Db4', 'D4', 'Eb4', 'E4', 'F4', 'F#4', 'G4', 'Ab4', 'A4', 'Bb4', 'B4',
];

export const ORNAMENT_META: Array<{
  kind: PitchOrnament['kind'];
  label: string;
  short: string;
  dsl: string;
  defaults: PitchOrnament;
}> = [
  { kind: 'shakuri', label: '上滑起音 (しゃくり)', short: '滑入', dsl: 'shakuri', defaults: { kind: 'shakuri', depthCents: 180, durMs: 85 } },
  { kind: 'scoop', label: '抒情轻滑 (Scoop)', short: '轻滑', dsl: 'scoop', defaults: { kind: 'scoop', depthCents: 120, durMs: 70 } },
  { kind: 'kobushi', label: '民族转音 (こぶし)', short: '转音', dsl: 'kobushi', defaults: { kind: 'kobushi', depthCents: 160, durMs: 140, cycles: 2 } },
  { kind: 'fallOff', label: '尾音坠落 (Fall-Off)', short: '坠尾', dsl: 'falloff', defaults: { kind: 'fallOff', depthCents: 220, durMs: 130 } },
  { kind: 'doit', label: '尾音上挑 (Doit)', short: '上挑', dsl: 'doit', defaults: { kind: 'doit', depthCents: 200, durMs: 110 } },
  { kind: 'graceNote', label: '前倚音 (Grace)', short: '倚音', dsl: '(pitch)', defaults: { kind: 'graceNote', midi: 66, durMs: 55 } },
  { kind: 'blueNoteBend', label: '蓝调弯音 (Bend)', short: '弯音', dsl: 'bend', defaults: { kind: 'blueNoteBend', cents: -30, durMs: 90 } },
];

export interface AutomationLaneMeta {
  key: AutomationLaneKey;
  label: string;
  min: number;
  max: number;
  defaultValue: number;
  step: number;
  unit: string;
  bipolar: boolean;
  lowHint?: string;
  highHint?: string;
  color: string;
  desc: string;
}

export const AUTOMATION_LANES: readonly AutomationLaneMeta[] = [
  { key: 'dynamics', label: '力度包络', min: 0.05, max: 1.2, defaultValue: 0.85, step: 0.01, unit: '', bipolar: false, color: '#255C99', desc: '连续控制音量与强弱起伏（Messa di voce）。' },
  { key: 'breathiness', label: '气声柔度', min: 0, max: 1, defaultValue: 0.1, step: 0.01, unit: '', bipolar: false, color: '#3A7CA5', desc: '0 为清晰模态声，1 为明显气声/耳语。' },
  { key: 'tension', label: '声带发紧', min: -1, max: 1, defaultValue: 0, step: 0.01, unit: '', bipolar: true, lowHint: '松弛柔和', highHint: '发紧强混', color: '#B85A4A', desc: '注意与全局 rdBias 方向相反：>0 更紧实强混，<0 更放松轻柔。' },
  { key: 'growl', label: '嘶吼颗粒', min: 0, max: 1, defaultValue: 0, step: 0.01, unit: '', bipolar: false, color: '#8C4D69', desc: '摇滚撕裂/气泡音颗粒感，建议高潮点位 0.15–0.35。' },
  { key: 'vibratoDepthCents', label: '颤音深度', min: 0, max: 120, defaultValue: 26, step: 1, unit: 'c', bipolar: false, color: '#6D5B97', desc: '音分计颤音摆幅，长音尾段抬高更自然。' },
  { key: 'vibratoRateHz', label: '颤音速率', min: 2.5, max: 9, defaultValue: 5.5, step: 0.1, unit: 'Hz', bipolar: false, color: '#2E7A80', desc: '每秒颤音周期数，流行常见 5.0–6.0 Hz。' },
  { key: 'pitchBendCents', label: '弯音偏移', min: -400, max: 400, defaultValue: 0, step: 2, unit: 'c', bipolar: true, lowHint: '-4 半音', highHint: '+4 半音', color: '#B07628', desc: '在乐谱音高与装饰音之上叠加连续滑音偏移。' },
  { key: 'vtScale', label: '声道体型', min: 0.78, max: 1.28, defaultValue: 1, step: 0.005, unit: '×', bipolar: true, lowHint: '纤细明亮', highHint: '宽厚低沉', color: '#427A5D', desc: '动态微调声道长度缩放倍率（1.00 为原音色）。' },
];

export const DEFAULT_ADT: Required<AutoDoubleTrackOptions> = {
  copies: 2,
  spreadPan: 0.62,
  maxDelayMs: 18,
  detuneCents: 7,
  formantSpread: 0.025,
  includeCenterLead: true,
  doubleGainDb: -5,
};

export const DEFAULT_ENSEMBLE: Required<EnsembleOptions> = {
  sampleRate: 24000,
  includeStems: true,
  normalizePeak: 0.92,
  baseSeed: 42,
};

export interface EnsembleTemplate {
  id: string;
  title: string;
  subtitle: string;
  adtEnabled: boolean;
  parts: Array<{
    name: string;
    voice: PhoneticsVoice;
    style: SingingStyle;
    gainDb: number;
    pan: number;
    timingJitterMs: number;
    pitchDetuneCents: number;
    vtScaleJitter: number;
    seedOffset: number;
    key: string;
    dsl: string;
  }>;
}

export const ENSEMBLE_TEMPLATES: readonly EnsembleTemplate[] = [
  {
    id: 'solo_adt',
    title: '独唱 + 双轨 ADT',
    subtitle: '明亮主唱加宽立体声厚度',
    adtEnabled: true,
    parts: [
      {
        name: '主唱 Lead',
        voice: 'female_bright',
        style: 'pop',
        gainDb: 0,
        pan: 0,
        timingJitterMs: 0,
        pitchDetuneCents: 0,
        vtScaleJitter: 0,
        seedOffset: 0,
        key: 'D4',
        dsl: '@bpm 108 @lang zh @voice female_bright @style pop @key D4 @tonemode ornamental @leadsilence 0 @tailsilence 0.2\nD4/1 微 E4/1 风 F#4/1.5[shakuri] 吹 A4/0.5 过 | B4/1[dyn=0.95] 晴 A4/1 朗 F#4/2[falloff] 天 | 0/0.5 br G4/0.5 听 F#4/1 见 E4/1 远 D4/1 处 | E4/2 歌 D4/2 声',
      },
    ],
  },
  {
    id: 'pop_duet',
    title: '男女二重唱',
    subtitle: '三度与六度流行和声',
    adtEnabled: false,
    parts: [
      {
        name: '女声主唱',
        voice: 'female_bright',
        style: 'ballad',
        gainDb: 0,
        pan: -0.22,
        timingJitterMs: 5,
        pitchDetuneCents: 3,
        vtScaleJitter: 0.01,
        seedOffset: 1,
        key: 'C4',
        dsl: '@bpm 92 @lang zh @voice female_bright @style ballad @key C4 @tonemode ornamental @leadsilence 0 @tailsilence 0.25\nE4/1 星 G4/1 光 A4/1.5[shakuri] 落 G4/0.5 在 | C5/1.5[dyn=0.94] 窗 B4/0.5 边 A4/1 G4/1 | 0/0.5 br F4/0.5 轻 E4/1 声 D4/1 哼 C4/1 | D4/2 唱 C4/2[falloff] -',
      },
      {
        name: '男声和声',
        voice: 'male_bright',
        style: 'ballad',
        gainDb: -2.8,
        pan: 0.26,
        timingJitterMs: 8,
        pitchDetuneCents: 4.5,
        vtScaleJitter: 0.015,
        seedOffset: 2,
        key: 'C3',
        dsl: '@bpm 92 @lang zh @voice male_bright @style ballad @key C3 @tonemode neutral @leadsilence 0 @tailsilence 0.25\nC3/1 星 E3/1 光 F3/1.5 落 E3/0.5 在 | A3/1.5[dyn=0.86] 窗 G3/0.5 边 F3/1 E3/1 | 0/0.5 br D3/0.5 轻 C3/1 B2/1 A2/1 | B2/2 唱 C3/2[falloff] -',
      },
    ],
  },
  {
    id: 'satb_choir',
    title: 'SATB 四部合唱',
    subtitle: '宽声场四声部无伴奏圣咏',
    adtEnabled: false,
    parts: [
      {
        name: '女高 Soprano',
        voice: 'female_bright',
        style: 'choir',
        gainDb: -1.5,
        pan: -0.58,
        timingJitterMs: 8,
        pitchDetuneCents: 5,
        vtScaleJitter: 0.02,
        seedOffset: 1,
        key: 'C4',
        dsl: '@bpm 78 @lang ja @voice female_bright @style choir @key C4 @leadsilence 0 @tailsilence 0.35\nG4/2[dyn=0.82] あ A4/2 い | G4/2[dyn=0.92] の E4/2 う | F4/2 た G4/2 を | E4/4[falloff] -',
      },
      {
        name: '女低 Alto',
        voice: 'female_warm',
        style: 'choir',
        gainDb: -2.6,
        pan: 0.56,
        timingJitterMs: 9,
        pitchDetuneCents: 6,
        vtScaleJitter: 0.022,
        seedOffset: 2,
        key: 'C4',
        dsl: '@bpm 78 @lang ja @voice female_warm @style choir @key C4 @leadsilence 0 @tailsilence 0.35\nE4/2[dyn=0.78] あ F4/2 い | E4/2[dyn=0.86] の C4/2 う | D4/2 た D4/2 を | C4/4[falloff] -',
      },
      {
        name: '男高 Tenor',
        voice: 'male_bright',
        style: 'choir',
        gainDb: -3.2,
        pan: -0.34,
        timingJitterMs: 10,
        pitchDetuneCents: 6.5,
        vtScaleJitter: 0.018,
        seedOffset: 3,
        key: 'C3',
        dsl: '@bpm 78 @lang ja @voice male_bright @style choir @key C3 @leadsilence 0 @tailsilence 0.35\nC4/2[dyn=0.76] あ C4/2 い | C4/2[dyn=0.84] の G3/2 う | A3/2 た B3/2 を | G3/4[falloff] -',
      },
      {
        name: '男低 Bass',
        voice: 'male_deep',
        style: 'choir',
        gainDb: -2.8,
        pan: 0.36,
        timingJitterMs: 10,
        pitchDetuneCents: 5,
        vtScaleJitter: 0.018,
        seedOffset: 4,
        key: 'C2',
        dsl: '@bpm 78 @lang ja @voice male_deep @style choir @key C2 @leadsilence 0 @tailsilence 0.35\nC3/2[dyn=0.80] あ F2/2 い | C3/2[dyn=0.88] の C3/2 う | D3/2 た G2/2 を | C3/4[falloff] -',
      },
    ],
  },
  {
    id: 'anime_opera',
    title: '动漫主唱 + 歌剧高音',
    subtitle: '中英混合与花腔副旋律',
    adtEnabled: false,
    parts: [
      {
        name: '动漫主唱',
        voice: 'female_bright',
        style: 'anime',
        gainDb: 0,
        pan: 0,
        timingJitterMs: 4,
        pitchDetuneCents: 2,
        vtScaleJitter: 0.008,
        seedOffset: 10,
        key: 'D4',
        dsl: '@bpm 126 @lang ja @voice female_bright @style anime @key D4 @leadsilence 0 @tailsilence 0.25\n(F#4)G4/1[shakuri,tension=0.14] そ A4/1 ら B4/1.5[dyn=0.96] へ A4/0.5 と | D5/2[kobushi] と B4/2 べ | A4/1[lang=en] shine G4/1 high F#4/2[falloff] now',
      },
      {
        name: '歌剧花腔',
        voice: 'female',
        style: 'opera',
        gainDb: -4.2,
        pan: 0.45,
        timingJitterMs: 7,
        pitchDetuneCents: 4,
        vtScaleJitter: 0.015,
        seedOffset: 11,
        key: 'D4',
        dsl: '@bpm 126 @lang ja @voice female @style opera @key D4 @leadsilence 0 @tailsilence 0.35\n0/2 br D5/2[dyn=0.82] あ | F#5/2[dyn=0.96] あ G5/1 - F#5/1 - | E5/2 - D5/2[falloff] -',
      },
    ],
  },
];

export const IPA_KEYBOARD_GROUPS: Array<{ title: string; symbols: Array<{ char: string; hint: string }> }> = [
  {
    title: '常用元音',
    symbols: [
      { char: 'i', hint: '高前不圆' }, { char: 'y', hint: '高前圆唇' }, { char: 'ɯ', hint: '高后不圆' }, { char: 'u', hint: '高后圆唇' },
      { char: 'ɪ', hint: '次高前' }, { char: 'ʊ', hint: '次高后' }, { char: 'e', hint: '半高前' }, { char: 'ø', hint: '半高前圆' },
      { char: 'ə', hint: '央元音' }, { char: 'ɤ', hint: '半高后不圆' }, { char: 'o', hint: '半高后圆' }, { char: 'ɛ', hint: '半低前' },
      { char: 'ɔ', hint: '半低后' }, { char: 'æ', hint: '次低前' }, { char: 'ɐ', hint: '次低央' }, { char: 'a', hint: '低前' }, { char: 'ɑ', hint: '低后' },
    ],
  },
  {
    title: '常用辅音与卷舌',
    symbols: [
      { char: 'pʰ', hint: '送气双唇' }, { char: 'tʰ', hint: '送气齿龈' }, { char: 'kʰ', hint: '送气软腭' },
      { char: 'tɕ', hint: '龈腭塞擦 j' }, { char: 'tɕʰ', hint: '龈腭送气 q' }, { char: 'ɕ', hint: '龈腭擦 x' },
      { char: 'ʈʂ', hint: '卷舌 zh' }, { char: 'ʈʂʰ', hint: '卷舌 ch' }, { char: 'ʂ', hint: '卷舌 sh' }, { char: 'ʐ', hint: '卷舌 r' },
      { char: 'ts', hint: '齿龈 z' }, { char: 'tsʰ', hint: '齿龈 c' }, { char: 'ŋ', hint: '软腭鼻音' }, { char: 'ɾ', hint: '闪音' },
      { char: 'ʃ', hint: '龈后 sh' }, { char: 'ʒ', hint: '浊龈后' }, { char: 'θ', hint: '齿间清擦' }, { char: 'ð', hint: '齿间浊擦' },
      { char: 'ʔ', hint: '声门塞音' }, { char: 'x', hint: '软腭清擦' }, { char: 'ɦ', hint: '浊喉擦' },
    ],
  },
  {
    title: '五度标调与声调符',
    symbols: [
      { char: '˥˥', hint: '55 阴平' }, { char: '˧˥', hint: '35 阳平' }, { char: '˨˩˦', hint: '214 上声' }, { char: '˨˩', hint: '21 半三声' },
      { char: '˥˩', hint: '51 去声' }, { char: '˧˧', hint: '33 中平' }, { char: '˨˧', hint: '23 阳上' }, { char: '˨˨', hint: '22 阳去' },
      { char: '˥', hint: '5 高' }, { char: '˦', hint: '4 半高' }, { char: '˧', hint: '3 中' }, { char: '˨', hint: '2 半低' }, { char: '˩', hint: '1 低' },
      { char: 'ː', hint: '长音' }, { char: 'ˈ', hint: '主重音' }, { char: 'ˌ', hint: '次重音' }, { char: '|', hint: '短语停顿' },
    ],
  },
  {
    title: '汉学扩展与入声尾',
    symbols: [
      { char: 'ɿ', hint: '舌尖前 (zi)' }, { char: 'ʅ', hint: '舌尖后 (zhi)' }, { char: 'ʮ', hint: '舌尖前圆' }, { char: 'ʯ', hint: '舌尖后圆' },
      { char: '˞', hint: '儿化卷舌' }, { char: 'p̚', hint: '无除阻 -p' }, { char: 't̚', hint: '无除阻 -t' }, { char: 'k̚', hint: '无除阻 -k' },
      { char: 'i̥', hint: '清化 i' }, { char: 'ɯ̥', hint: '清化 u' }, { char: '̃', hint: '鼻化' }, { char: '͡', hint: '双调音连弧' },
    ],
  },
];

export const PLAN_PARAM_META: Array<{
  key: 'f0' | 'f1' | 'f2' | 'f3' | 'av' | 'rd' | 'ah' | 'breathyAh' | 'tiltDb' | 'wNas' | 'creak' | 'subharmonicMix';
  label: string;
  min: number;
  max: number;
  unit: string;
  color: string;
}> = [
  { key: 'f0', label: '基频 F0', min: 60, max: 650, unit: 'Hz', color: '#255C99' },
  { key: 'f1', label: '第一共振峰 F1', min: 180, max: 1100, unit: 'Hz', color: '#C26152' },
  { key: 'f2', label: '第二共振峰 F2', min: 600, max: 2900, unit: 'Hz', color: '#427A5D' },
  { key: 'f3', label: '第三共振峰 F3', min: 1500, max: 3900, unit: 'Hz', color: '#6D5B97' },
  { key: 'av', label: '浊音激励 Av', min: 0, max: 1.2, unit: '', color: '#22252A' },
  { key: 'rd', label: '声门形状 Rd', min: 0.3, max: 2.7, unit: '', color: '#B07628' },
  { key: 'ah', label: '送气噪声 Ah', min: 0, max: 1, unit: '', color: '#2E7A80' },
  { key: 'breathyAh', label: '开相气声', min: 0, max: 1, unit: '', color: '#3A7CA5' },
  { key: 'tiltDb', label: '频谱倾斜', min: -5, max: 28, unit: 'dB', color: '#995971' },
  { key: 'wNas', label: '鼻腔耦合', min: 0, max: 1, unit: '', color: '#546B82' },
  { key: 'creak', label: '挤喉气泡音', min: 0, max: 1, unit: '', color: '#8C4D69' },
  { key: 'subharmonicMix', label: '次谐波混合', min: 0, max: 1, unit: '', color: '#B85A4A' },
];

export const DEFAULT_SPEECH_TEXT = '清晨微风拂过窗台，Welcome to Shiroko Vox，にほんごも しぜんに はなせます。';

export const DEFAULT_IPA_INPUT = '/sɪk5 fɐn55 | nei23 hou35/';

export const DEFAULT_SINGING_DSL = `@bpm 86 @lang zh @voice female @style ballad @tonemode ornamental @key D4 @leadsilence 0 @tailsilence 0.25
3/1[shakuri] 好  3/0.5 一  5/0.5 朵  6/0.5 美  1'/0.5 丽  1'/0.5 的  6/0.5 -  |  5/1 茉  5/0.5 莉  6/0.5 -  5/2[falloff] 花`;
