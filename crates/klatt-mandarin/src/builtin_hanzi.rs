// Auto-generated from klatt-lf-synth/src/frontends/mandarin/builtinHanzi.ts
// Preserves 100% of original TS entries plus extended classical/opera/polyphone entries.

use crate::builtin_hanzi_data::{
    PACKED_EXTRA_HANZI, PACKED_EXTRA_POLYPHONE_PHRASES, PACKED_TRAD_TO_SIMP,
};
use std::collections::HashMap;
use std::sync::OnceLock;

pub const MANDARIN_NEUTRAL_TONE_WORDS: &[(&str, (&str, &str))] = &[
    // Core high-frequency lexical neutral-tone disyllables
    ("东西", ("dong1", "xi5")),
    ("知道", ("zhi1", "dao5")),
    ("先生", ("xian1", "sheng5")),
    ("朋友", ("peng2", "you5")),
    ("地方", ("di4", "fang5")),
    ("玻璃", ("bo1", "li5")),
    ("葡萄", ("pu2", "tao5")),
    ("时候", ("shi2", "hou5")),
    ("什么", ("shen2", "me5")),
    ("怎么", ("zen3", "me5")),
    ("喜欢", ("xi3", "huan5")),
    ("明白", ("ming2", "bai5")),
    ("我们", ("wo3", "men5")),
    ("你们", ("ni3", "men5")),
    ("他们", ("ta1", "men5")),
    ("她们", ("ta1", "men5")),
    ("它们", ("ta1", "men5")),
    ("咱们", ("zan2", "men5")),
    ("人们", ("ren2", "men5")),
    ("这个", ("zhe4", "ge5")),
    ("那个", ("na4", "ge5")),
    ("这么", ("zhe4", "me5")),
    ("那么", ("na4", "me5")),
    ("多么", ("duo1", "me5")),
    ("觉得", ("jue2", "de5")),
    ("记得", ("ji4", "de5")),
    ("懂得", ("dong3", "de5")),
    ("认识", ("ren4", "shi5")),
    ("告诉", ("gao4", "su5")),
    ("姑娘", ("gu1", "niang5")),
    ("小姐", ("xiao3", "jie5")),
    ("老虎", ("lao3", "hu5")),
    ("打点", ("da3", "dian5")),
    ("扫帚", ("sao4", "zhou5")),
    ("手脚", ("shou3", "jiao5")),
    ("打扮", ("da3", "ban5")),
    // Kinship reduplications & family
    ("爸爸", ("ba4", "ba5")),
    ("妈妈", ("ma1", "ma5")),
    ("哥哥", ("ge1", "ge5")),
    ("姐姐", ("jie3", "jie5")),
    ("弟弟", ("di4", "di5")),
    ("妹妹", ("mei4", "mei5")),
    ("爷爷", ("ye2", "ye5")),
    ("奶奶", ("nai3", "nai5")),
    ("叔叔", ("shu1", "shu5")),
    ("姥姥", ("lao3", "lao5")),
    ("婆婆", ("po2", "po5")),
    ("公公", ("gong1", "gong5")),
    ("舅舅", ("jiu4", "jiu5")),
    ("姑姑", ("gu1", "gu5")),
    ("伯伯", ("bo2", "bo5")),
    ("婶婶", ("shen3", "shen5")),
    ("嫂嫂", ("sao3", "sao5")),
    ("宝宝", ("bao3", "bao5")),
    ("娃娃", ("wa2", "wa5")),
    ("太太", ("tai4", "tai5")),
    ("丈人", ("zhang4", "ren5")),
    ("亲戚", ("qin1", "qi5")),
    ("邻居", ("lin2", "ju5")),
    // Body parts & everyday nouns
    ("眼睛", ("yan3", "jing5")),
    ("耳朵", ("er3", "duo5")),
    ("鼻子", ("bi2", "zi5")),
    ("嘴巴", ("zui3", "ba5")),
    ("下巴", ("xia4", "ba5")),
    ("尾巴", ("wei3", "ba5")),
    ("巴掌", ("ba1", "zhang5")),
    ("头发", ("tou2", "fa5")),
    ("眉毛", ("mei2", "mao5")),
    ("指甲", ("zhi3", "jia5")),
    ("屁股", ("pi4", "gu5")),
    ("胳膊", ("ge1", "bo5")),
    ("脑袋", ("nao3", "dai5")),
    ("口袋", ("kou3", "dai5")),
    ("衣服", ("yi1", "fu5")),
    ("衣裳", ("yi1", "shang5")),
    ("被窝", ("bei4", "wo5")),
    ("窗户", ("chuang1", "hu5")),
    ("月亮", ("yue4", "liang5")),
    ("太阳", ("tai4", "yang5")),
    ("星星", ("xing1", "xing5")),
    ("萝卜", ("luo2", "bo5")),
    ("豆腐", ("dou4", "fu5")),
    ("蘑菇", ("mo2", "gu5")),
    ("芝麻", ("zhi1", "ma5")),
    ("棉花", ("mian2", "hua5")),
    ("灯笼", ("deng1", "long5")),
    ("钥匙", ("yao4", "shi5")),
    ("行李", ("xing2", "li5")),
    ("家具", ("jia1", "ju5")),
    ("招牌", ("zhao1", "pai5")),
    ("喇叭", ("la3", "ba5")),
    ("篱笆", ("li2", "ba5")),
    ("抽屉", ("chou1", "ti5")),
    ("算盘", ("suan4", "pan5")),
    ("胭脂", ("yan1", "zhi5")),
    ("牡丹", ("mu3", "dan5")),
    ("玫瑰", ("mei2", "gui5")),
    ("石榴", ("shi2", "liu5")),
    ("核桃", ("he2", "tao5")),
    ("樱桃", ("ying1", "tao5")),
    ("甘蔗", ("gan1", "zhe5")),
    ("骆驼", ("luo4", "tuo5")),
    ("狐狸", ("hu2", "li5")),
    ("刺猬", ("ci4", "wei5")),
    ("苍蝇", ("cang1", "ying5")),
    ("蚊子", ("wen2", "zi5")),
    // Productive -子 nouns (explicit high-frequency set)
    ("裙子", ("qun2", "zi5")),
    ("柿子", ("shi4", "zi5")),
    ("孩子", ("hai2", "zi5")),
    ("桌子", ("zhuo1", "zi5")),
    ("椅子", ("yi3", "zi5")),
    ("名字", ("ming2", "zi5")),
    ("日子", ("ri4", "zi5")),
    ("房子", ("fang2", "zi5")),
    ("屋子", ("wu1", "zi5")),
    ("院子", ("yuan4", "zi5")),
    ("村子", ("cun1", "zi5")),
    ("样子", ("yang4", "zi5")),
    ("影子", ("ying3", "zi5")),
    ("法子", ("fa3", "zi5")),
    ("点子", ("dian3", "zi5")),
    ("路子", ("lu4", "zi5")),
    ("个子", ("ge4", "zi5")),
    ("身子", ("shen1", "zi5")),
    ("肚子", ("du4", "zi5")),
    ("脖子", ("bo2", "zi5")),
    ("嗓子", ("sang3", "zi5")),
    ("脑子", ("nao3", "zi5")),
    ("面子", ("mian4", "zi5")),
    ("里子", ("li3", "zi5")),
    ("底子", ("di3", "zi5")),
    ("胆子", ("dan3", "zi5")),
    ("性子", ("xing4", "zi5")),
    ("裤子", ("ku4", "zi5")),
    ("鞋子", ("xie2", "zi5")),
    ("袜子", ("wa4", "zi5")),
    ("帽子", ("mao4", "zi5")),
    ("袋子", ("dai4", "zi5")),
    ("盒子", ("he2", "zi5")),
    ("瓶子", ("ping2", "zi5")),
    ("杯子", ("bei1", "zi5")),
    ("盘子", ("pan2", "zi5")),
    ("筷子", ("kuai4", "zi5")),
    ("勺子", ("shao2", "zi5")),
    ("刀子", ("dao1", "zi5")),
    ("剪子", ("jian3", "zi5")),
    ("刷子", ("shua1", "zi5")),
    ("梳子", ("shu1", "zi5")),
    ("镜子", ("jing4", "zi5")),
    ("扇子", ("shan4", "zi5")),
    ("被子", ("bei4", "zi5")),
    ("毯子", ("tan3", "zi5")),
    ("垫子", ("dian4", "zi5")),
    ("箱子", ("xiang1", "zi5")),
    ("柜子", ("gui4", "zi5")),
    ("架子", ("jia4", "zi5")),
    ("篮子", ("lan2", "zi5")),
    ("桶子", ("tong3", "zi5")),
    ("炉子", ("lu2", "zi5")),
    ("盖子", ("gai4", "zi5")),
    ("扣子", ("kou4", "zi5")),
    ("带子", ("dai4", "zi5")),
    ("绳子", ("sheng2", "zi5")),
    ("链子", ("lian4", "zi5")),
    ("钉子", ("ding1", "zi5")),
    ("钩子", ("gou1", "zi5")),
    ("锤子", ("chui2", "zi5")),
    ("斧子", ("fu3", "zi5")),
    ("梯子", ("ti1", "zi5")),
    ("凳子", ("deng4", "zi5")),
    ("车子", ("che1", "zi5")),
    ("轮子", ("lun2", "zi5")),
    ("片子", ("pian4", "zi5")),
    ("本子", ("ben3", "zi5")),
    ("单子", ("dan1", "zi5")),
    ("票子", ("piao4", "zi5")),
    ("帖子", ("tie3", "zi5")),
    ("卷子", ("juan4", "zi5")),
    ("圈子", ("quan1", "zi5")),
    ("条子", ("tiao2", "zi5")),
    ("句子", ("ju4", "zi5")),
    ("调子", ("diao4", "zi5")),
    ("曲子", ("qu3", "zi5")),
    ("步子", ("bu4", "zi5")),
    ("饺子", ("jiao3", "zi5")),
    ("包子", ("bao1", "zi5")),
    ("粽子", ("zong4", "zi5")),
    ("橘子", ("ju2", "zi5")),
    ("橙子", ("cheng2", "zi5")),
    ("梨子", ("li2", "zi5")),
    ("桃子", ("tao2", "zi5")),
    ("李子", ("li3", "zi5")),
    ("杏子", ("xing4", "zi5")),
    ("枣子", ("zao3", "zi5")),
    ("瓜子", ("gua1", "zi5")),
    ("茄子", ("qie2", "zi5")),
    ("豆子", ("dou4", "zi5")),
    ("麦子", ("mai4", "zi5")),
    ("稻子", ("dao4", "zi5")),
    ("种子", ("zhong3", "zi5")),
    ("叶子", ("ye4", "zi5")),
    ("果子", ("guo3", "zi5")),
    ("狮子", ("shi1", "zi5")),
    ("猴子", ("hou2", "zi5")),
    ("兔子", ("tu4", "zi5")),
    ("鸭子", ("ya1", "zi5")),
    ("鸽子", ("ge1", "zi5")),
    ("燕子", ("yan4", "zi5")),
    ("虫子", ("chong2", "zi5")),
    ("牌子", ("pai2", "zi5")),
    ("旗子", ("qi2", "zi5")),
    ("铺子", ("pu4", "zi5")),
    ("摊子", ("tan1", "zi5")),
    ("馆子", ("guan3", "zi5")),
    ("巷子", ("xiang4", "zi5")),
    ("镇子", ("zhen4", "zi5")),
    ("板子", ("ban3", "zi5")),
    ("棍子", ("gun4", "zi5")),
    ("棒子", ("bang4", "zi5")),
    ("杆子", ("gan1", "zi5")),
    ("柱子", ("zhu4", "zi5")),
    ("管子", ("guan3", "zi5")),
    ("儿子", ("er2", "zi5")),
    ("孙子", ("sun1", "zi5")),
    ("妻子", ("qi1", "zi5")),
    ("嫂子", ("sao3", "zi5")),
    ("妹子", ("mei4", "zi5")),
    ("汉子", ("han4", "zi5")),
    ("骗子", ("pian4", "zi5")),
    ("傻子", ("sha3", "zi5")),
    ("疯子", ("feng1", "zi5")),
    ("瞎子", ("xia1", "zi5")),
    ("聋子", ("long2", "zi5")),
    ("胖子", ("pang4", "zi5")),
    ("瘦子", ("shou4", "zi5")),
    ("矮子", ("ai3", "zi5")),
    // Neutral-tone -头 nouns (distinct from full-tone 抬头/源头/码头)
    ("木头", ("mu4", "tou5")),
    ("石头", ("shi2", "tou5")),
    ("骨头", ("gu3", "tou5")),
    ("舌头", ("she2", "tou5")),
    ("拳头", ("quan2", "tou5")),
    ("枕头", ("zhen3", "tou5")),
    ("指头", ("zhi3", "tou5")),
    ("馒头", ("man2", "tou5")),
    ("罐头", ("guan4", "tou5")),
    ("里头", ("li3", "tou5")),
    ("外头", ("wai4", "tou5")),
    ("上头", ("shang4", "tou5")),
    ("下头", ("xia4", "tou5")),
    ("前头", ("qian2", "tou5")),
    ("后头", ("hou4", "tou5")),
    ("念头", ("nian4", "tou5")),
    ("劲头", ("jin4", "tou5")),
    ("甜头", ("tian2", "tou5")),
    ("苦头", ("ku3", "tou5")),
    ("盼头", ("pan4", "tou5")),
    ("奔头", ("ben4", "tou5")),
    ("个头", ("ge4", "tou5")),
    ("块头", ("kuai4", "tou5")),
    ("苗头", ("miao2", "tou5")),
    ("来头", ("lai2", "tou5")),
    ("由头", ("you2", "tou5")),
    ("派头", ("pai4", "tou5")),
    // Common neutral-tone adjectives, verbs, & abstract nouns
    ("意思", ("yi4", "si5")),
    ("故事", ("gu4", "shi5")),
    ("事情", ("shi4", "qing5")),
    ("本事", ("ben3", "shi5")),
    ("消息", ("xiao1", "xi5")),
    ("声音", ("sheng1", "yin5")),
    ("功夫", ("gong1", "fu5")),
    ("主意", ("zhu3", "yi5")),
    ("道理", ("dao4", "li5")),
    ("关系", ("guan1", "xi5")),
    ("精神", ("jing1", "shen5")),
    ("力气", ("li4", "qi5")),
    ("脾气", ("pi2", "qi5")),
    ("运气", ("yun4", "qi5")),
    ("福气", ("fu2", "qi5")),
    ("客气", ("ke4", "qi5")),
    ("生意", ("sheng1", "yi5")),
    ("大意", ("da4", "yi5")),
    ("便宜", ("pian2", "yi5")),
    ("热闹", ("re4", "nao5")),
    ("舒服", ("shu1", "fu5")),
    ("漂亮", ("piao4", "liang5")),
    ("干净", ("gan1", "jing5")),
    ("清楚", ("qing1", "chu5")),
    ("聪明", ("cong1", "ming5")),
    ("老实", ("lao3", "shi5")),
    ("暖和", ("nuan3", "huo5")),
    ("凉快", ("liang2", "kuai5")),
    ("痛快", ("tong4", "kuai5")),
    ("结实", ("jie1", "shi5")),
    ("稳当", ("wen3", "dang5")),
    ("妥当", ("tuo3", "dang5")),
    ("马虎", ("ma3", "hu5")),
    ("糊涂", ("hu2", "tu5")),
    ("迷糊", ("mi2", "hu5")),
    ("稀罕", ("xi1", "han5")),
    ("新鲜", ("xin1", "xian5")),
    ("地道", ("di4", "dao5")),
    ("实在", ("shi2", "zai5")),
    ("体面", ("ti3", "mian5")),
    ("讲究", ("jiang3", "jiu5")),
    ("委屈", ("wei3", "qu5")),
    ("辛苦", ("xin1", "ku5")),
    ("麻烦", ("ma2", "fan5")),
    ("活泼", ("huo2", "po5")),
    ("机灵", ("ji1", "ling5")),
    ("利索", ("li4", "suo5")),
    ("舒坦", ("shu1", "tan5")),
    ("自在", ("zi4", "zai5")),
    ("踏实", ("ta1", "shi5")),
    ("大方", ("da4", "fang5")),
    ("规矩", ("gui1", "ju5")),
    ("习惯", ("xi2", "guan5")),
    ("商量", ("shang1", "liang5")),
    ("打听", ("da3", "ting5")),
    ("招呼", ("zhao1", "hu5")),
    ("照顾", ("zhao4", "gu5")),
    ("收拾", ("shou1", "shi5")),
    ("琢磨", ("zuo2", "mo5")),
    ("寻思", ("xun2", "si5")),
    ("盘算", ("pan2", "suan5")),
    ("打算", ("da3", "suan5")),
    ("指望", ("zhi3", "wang5")),
    ("惦记", ("dian4", "ji5")),
    ("答应", ("da1", "ying5")),
    ("原谅", ("yuan2", "liang5")),
    ("佩服", ("pei4", "fu5")),
    ("羡慕", ("xian4", "mu5")),
    ("埋怨", ("man2", "yuan5")),
    ("欺负", ("qi1", "fu5")),
    ("伺候", ("ci4", "hou5")),
    ("将就", ("jiang1", "jiu5")),
    ("凑合", ("cou4", "he5")),
    ("应付", ("ying4", "fu5")),
    ("对付", ("dui4", "fu5")),
    ("折腾", ("zhe1", "teng5")),
    ("动静", ("dong4", "jing5")),
    ("名堂", ("ming2", "tang5")),
    ("花样", ("hua1", "yang5")),
    ("笑话", ("xiao4", "hua5")),
    ("咳嗽", ("ke2", "sou5")),
    ("喷嚏", ("pen1", "ti5")),
    ("哈欠", ("ha1", "qian5")),
    ("唠叨", ("lao2", "dao5")),
    ("嘟囔", ("du1", "nang5")),
    ("哆嗦", ("duo1", "suo5")),
    ("恍惚", ("huang3", "hu5")),
    ("扎实", ("zha1", "shi5")),
    ("能耐", ("neng2", "nai5")),
    ("外面", ("wai4", "mian5")),
    ("里面", ("li3", "mian5")),
    ("上面", ("shang4", "mian5")),
    ("下面", ("xia4", "mian5")),
    ("前面", ("qian2", "mian5")),
    ("后面", ("hou4", "mian5")),
    ("旁边", ("pang2", "bian5")),
    ("这里", ("zhe4", "li5")),
    ("那里", ("na4", "li5")),
    ("哪里", ("na3", "li5")),
    ("屋里", ("wu1", "li5")),
    ("心里", ("xin1", "li5")),
    ("手里", ("shou3", "li5")),
    ("眼里", ("yan3", "li5")),
    ("嘴里", ("zui3", "li5")),
    ("家里", ("jia1", "li5")),
    ("夜里", ("ye4", "li5")),
    ("早上", ("zao3", "shang5")),
    ("晚上", ("wan3", "shang5")),
    ("大夫", ("dai4", "fu5")),
    ("丈母", ("zhang4", "mu5")),
    ("学生", ("xue2", "sheng5")),
    ("伙计", ("huo3", "ji5")),
    ("徒弟", ("tu2", "di5")),
    ("师傅", ("shi1", "fu5")),
    ("裁缝", ("cai2", "feng5")),
    ("木匠", ("mu4", "jiang5")),
    ("铁匠", ("tie3", "jiang5")),
    ("石匠", ("shi2", "jiang5")),
];

static NEUTRAL_TONE_WORD_MAP: OnceLock<HashMap<&'static str, (&'static str, &'static str)>> =
    OnceLock::new();
static TRAD_TO_SIMP_MAP: OnceLock<HashMap<char, char>> = OnceLock::new();

pub fn lookup_neutral_tone_word(word: &str) -> Option<(&'static str, &'static str)> {
    let map = NEUTRAL_TONE_WORD_MAP.get_or_init(|| {
        let mut m = HashMap::with_capacity(MANDARIN_NEUTRAL_TONE_WORDS.len());
        for &(w, pair) in MANDARIN_NEUTRAL_TONE_WORDS {
            // Only insert genuine neutral-tone entries (tone 5 on 2nd syllable)
            if pair.1.ends_with('5') {
                m.insert(w, pair);
            }
        }
        m
    });
    map.get(word).copied()
}

pub fn get_trad_to_simp_map() -> &'static HashMap<char, char> {
    TRAD_TO_SIMP_MAP.get_or_init(|| {
        let mut m = HashMap::with_capacity(3000);
        let mut it = PACKED_TRAD_TO_SIMP.chars();
        while let (Some(tc), Some(sc)) = (it.next(), it.next()) {
            m.insert(tc, sc);
        }
        m
    })
}

#[inline]
pub fn trad_to_simp_char(ch: char) -> char {
    get_trad_to_simp_map().get(&ch).copied().unwrap_or(ch)
}

pub fn trad_to_simp_str(s: &str) -> String {
    let map = get_trad_to_simp_map();
    s.chars()
        .map(|c| map.get(&c).copied().unwrap_or(c))
        .collect()
}

pub const PACKED_BUILTIN_HANZI: &str = "a1:阿|a5:啊|ai1:哀哎唉埃挨|ai2:癌皑|ai3:矮蔼霭|ai4:爱碍艾隘|an1:安氨鞍|an3:俺|an4:岸按暗案胺|ang1:肮|ang2:昂|ang4:盎|ao1:凹|ao2:嚣敖熬翱|ao3:袄|ao4:傲奥懊澳|ba1:八叭巴扒捌疤笆芭|ba2:拔跋|ba3:把靶|ba4:坝爸罢霸|ba5:吧|bai2:白|bai3:佰摆柏百|bai4:拜稗败|ban1:扳搬斑班般颁|ban3:板版|ban4:伴办半扮拌瓣绊|bang1:帮梆邦|bang3:榜绑膀|bang4:傍棒磅蚌谤镑|bao1:剥包胞苞褒|bao2:薄雹|bao3:保堡宝饱|bao4:报抱暴爆豹鲍|bei1:卑悲杯碑|bei3:北|bei4:倍备惫焙狈背被贝辈钡|ben1:奔|ben3:本苯|ben4:笨|beng1:崩绷|beng2:甭|beng4:泵蹦迸|bi1:逼|bi2:鼻|bi3:彼比笔鄙|bi4:壁币庇弊必敝毕毖毙痹碧臂蓖蔽避闭陛|bian1:编边鞭|bian3:扁贬|bian4:便卞变辨辩辫遍|biao1:彪标膘|biao3:表|bie1:憋鳖|bie2:别|bie3:瘪|bin1:宾彬斌滨濒缤槟傧玢|bin4:摈|bing1:兵冰|bing3:丙柄炳秉饼|bing4:并病|bo1:拨播波玻菠钵|bo2:伯勃博帛搏泊渤箔簿脖膊舶铂驳钹礴|bu3:卜哺捕补|bu4:不埠布怖步部|ca1:擦|cai1:猜|cai2:才材裁财|cai3:彩睬踩采|cai4:菜蔡|can1:参餐|can2:惭残蚕|can3:惨|can4:灿|cang1:仓沧舱苍|cang2:藏|cao1:操糙|cao2:曹槽|cao3:草|ce4:侧册厕测策|ceng2:层曾|ceng4:蹭|cha1:叉插|cha2:察搽查碴茬茶|cha4:刹岔差诧|chai1:拆钗|chai2:柴豺|chan1:掺搀|chan2:婵缠蝉谗馋|chan3:产铲阐|chan4:颤|chang1:昌猖|chang2:偿尝常肠长|chang3:厂场敞|chang4:倡唱怅畅|chao1:抄超钞|chao2:嘲巢朝潮|chao3:吵炒|che1:车|che3:扯|che4:彻掣撤澈|chen1:郴|chen2:尘忱晨沉臣辰陈|chen4:衬趁|cheng1:撑称|cheng2:乘呈城惩成承橙澄程诚丞枨埕酲|cheng3:逞骋|cheng4:秤|chi1:吃痴魑嗤鸱螭媸|chi2:匙弛持池迟驰|chi3:侈尺耻齿|chi4:斥炽翅赤|chong1:充冲|chong2:崇虫|chong3:宠|chou1:抽|chou2:仇惆愁畴稠筹绸踌酬俦帱|chou3:丑瞅|chou4:臭|chu1:出初|chu2:厨橱滁躇锄除雏|chu3:储楚础|chu4:处搐畜矗触|chuai1:揣|chuan1:川穿|chuan2:传椽船|chuan3:喘|chuan4:串钏|chuang1:疮窗|chuang2:床|chuang3:闯|chuang4:创|chui1:吹炊|chui2:垂捶锤|chun1:春椿|chun2:唇淳纯醇|chun3:蠢|chuo1:戳|chuo4:绰|ci1:疵|ci2:慈瓷磁茨词辞雌|ci3:此|ci4:刺次赐|cong1:匆囱聪葱|cong2:丛从|cou4:凑|cu1:粗|cu4:促簇醋|cuan1:蹿|cuan4:窜篡|cui1:催崔摧|cui4:淬瘁粹翠脆悴萃啐|cun1:村|cun2:存|cun4:寸|cuo1:搓撮磋蹉|cuo4:挫措错|da1:搭哒|da2:答达|da3:打|da4:大|da5:瘩|dai1:呆|dai3:傣歹逮|dai4:代带待怠戴殆袋贷黛|dan1:丹单担耽郸|dan3:掸胆|dan4:但惮旦氮淡蛋诞萏啖澹|dang1:当|dang3:党挡|dang4:档荡|dao1:刀|dao3:倒导岛捣祷蹈|dao4:到悼盗稻道|de2:德|de5:得的|deng1:灯登蹬|deng3:等|deng4:凳瞪邓|di1:低堤滴|di2:嫡敌涤狄笛迪|di3:底抵|di4:地帝弟第缔蒂递|dian1:掂滇颠|dian3:典点碘|dian4:佃垫奠店惦殿淀电甸靛|diao1:凋刁叼碉雕|diao4:吊掉调钓|die1:爹跌|die2:叠碟蝶谍迭|ding1:丁叮盯钉仃玎疔|ding3:顶鼎酊|ding4:定订锭|diu1:丢|dong1:东冬|dong3:懂董|dong4:侗冻动恫栋洞|dou1:兜都|dou3:抖陡|dou4:斗痘豆逗|du1:督|du2:毒犊独读|du3:堵睹赌|du4:妒度杜渡肚镀|duan1:端|duan3:短|duan4:断段缎锻|dui1:堆|dui4:兑对队|dun1:吨墩敦蹲|dun4:盾遁钝顿|duo1:哆多掇|duo2:夺|duo3:朵躲|duo4:剁垛堕惰舵跺|e2:俄娥峨蛾讹额鹅|e4:厄恶扼遏鄂饿腭愕萼鹗锷鳄噩|en1:恩|er2:儿而|er3:尔洱耳饵珥迩|er4:二贰|fa1:发|fa2:乏伐筏罚阀|fa3:法|fa4:珐|fan1:帆番翻藩|fan2:凡樊烦矾繁钒|fan3:反返|fan4:泛犯范贩饭|fang1:坊方芳|fang2:妨房肪防|fang3:仿纺访|fang4:放|fei1:啡菲非飞|fei2:肥|fei3:匪翡诽|fei4:吠废沸肺费|fen1:分吩氛纷芬酚|fen2:坟汾焚|fen3:粉|fen4:份奋忿愤粪|feng1:丰封峰枫烽疯蜂锋风|feng2:冯逢|feng3:讽|feng4:凤奉缝俸|fo2:佛|fou3:否|fu1:夫孵敷肤|fu2:伏俘幅弗扶拂服氟浮涪福符袱辐芙怫绂绋罘茯莩菔蜉蝠蚨|fu3:俯府抚斧甫腐腑辅釜|fu4:付傅副咐复妇富父缚腹覆讣负赋赴阜附驸馥蝮鲋赙|ga2:噶|ga3:嘎|gai1:该|gai3:改|gai4:概溉盖钙|gan1:干杆柑甘竿肝|gan3:感敢秆赶|gan4:赣|gang1:冈刚纲缸肛钢|gang3:岗港|gang4:杠|gao1:皋篙糕羔膏高|gao3:搞稿|gao4:告|ge1:割咯哥戈搁歌疙胳鸽|ge2:格阁隔革|ge3:葛|ge4:个各铬|gei3:给|gen1:根跟|geng1:庚羹耕|geng3:埂梗耿哽绠鲠|geng4:更|gong1:公功宫工弓恭攻躬龚|gong3:巩拱汞|gong4:供共贡|gou1:勾沟钩|gou3:狗苟|gou4:垢够构购|gu1:估咕姑孤沽箍菇辜鸪酤菰蛄觚|gu3:古股蛊谷骨鼓|gu4:固故雇顾|gua1:刮瓜|gua3:剐寡|gua4:挂褂|guai1:乖|guai3:拐|guai4:怪|guan1:关冠官棺观|guan3:管馆|guan4:惯灌罐贯|guang1:光|guang3:广|guang4:逛|gui1:圭归瑰硅规闺龟|gui3:癸诡轨鬼|gui4:刽柜桂贵跪|gun3:滚辊|gun4:棍|guo1:郭锅|guo2:国|guo3:果裹|guo5:过|ha1:哈|ha2:蛤|hai1:咳|hai2:孩还骸|hai3:海|hai4:亥害氦骇|han1:憨酣|han2:函含寒涵邯韩|han3:喊罕|han4:悍憾捍撼旱汉汗瀚焊翰菡颔|hang1:夯|hang2:杭航|hao2:嚎壕毫豪|hao3:好郝|hao4:号浩耗镐|he1:呵喝|he2:何合和核河涸盒禾荷菏阂颌阖劾盍|he4:壑褐贺赫鹤|hei1:嘿黑|hen2:痕|hen3:很狠|hen4:恨|heng1:亨哼|heng2:恒横衡|hong1:烘轰|hong2:宏弘洪红虹鸿|hong3:哄|hou2:侯喉猴|hou3:吼|hou4:候厚后|hu1:乎呼忽|hu2:壶弧湖狐瑚糊胡葫蝴醐猢槲|hu3:唬琥虎|hu4:互户护沪|hua1:花|hua2:华哗滑猾|hua4:划化画话|huai2:徊怀槐淮|huai4:坏|huan1:欢|huan2:桓环鬟寰缳锾萑|huan3:缓|huan4:唤宦幻患换涣焕痪豢|huang1:慌荒|huang2:凰惶煌皇磺簧蝗黄徨湟遑潢|huang3:幌恍谎|huang4:晃|hui1:徽恢挥晖灰辉|hui2:回蛔|hui3:悔毁|hui4:会卉惠慧晦汇烩秽绘讳诲贿|hun1:婚昏荤|hun2:浑魂|hun4:混|huo1:豁|huo2:活|huo3:伙火|huo4:惑或祸获货霍|ji1:击圾基姬机激畸积稽箕缉肌讥饥鸡玑乩跻羁|ji2:即及吉嫉急极棘楫汲疾籍级辑集|ji3:几己挤脊|ji4:伎冀剂妓季寂寄忌悸技既济祭纪继绩蓟计记迹际髻霁荠觊骥芰|jia1:佳加嘉家枷葭|jia2:夹荚颊|jia3:假甲贾钾|jia4:价嫁架稼驾|jian1:兼坚奸尖歼煎监笺缄肩艰蒹间|jian3:俭减剪拣捡柬检硷碱简茧|jian4:件健剑建涧渐溅箭舰荐见贱践鉴键饯|jiang1:僵姜将江浆疆|jiang3:奖桨蒋讲|jiang4:匠酱降|jiao1:交娇椒浇焦礁胶蕉郊骄|jiao2:嚼|jiao3:侥剿搅狡矫绞缴脚角铰饺|jiao4:叫教窖轿较酵|jie1:接揭皆秸街阶|jie2:劫截捷杰洁睫竭结节|jie3:姐解|jie4:介借届戒界疥芥藉诫|jin1:今巾斤津筋襟金|jin3:仅紧谨锦瑾槿|jin4:劲尽晋浸烬禁近进靳|jing1:京兢惊晶睛粳精经茎荆鲸|jing3:井景警颈|jing4:净境径敬痉竞竟镜靖静|jiong3:炯窘|jiu1:揪究纠鸠|jiu3:久九灸玖酒韭|jiu4:厩咎就救旧疚臼舅|ju1:居拘狙疽鞠驹雎裾|ju2:局桔橘菊|ju3:举沮矩|ju4:俱具剧句巨惧拒据炬聚距踞锯|juan1:娟捐鹃|juan4:倦卷眷绢|jue1:撅|jue2:决抉掘攫爵绝觉诀玦谲矍崛|jue4:倔|jun1:军君均菌钧|jun4:俊峻浚竣郡骏|ka1:咖喀|ka3:卡|kai1:开揩|kai3:凯慨楷|kan1:刊勘堪|kan3:坎槛砍侃|kan4:看|kang1:康慷糠|kang2:扛|kang4:亢抗炕|kao3:拷烤考|kao4:靠|ke1:坷柯棵磕科苛颗|ke2:壳|ke3:可渴|ke4:克刻客课|ken3:啃垦恳肯|keng1:吭坑|kong1:空|kong3:孔恐|kong4:控|kou1:抠|kou3:口|kou4:寇扣|ku1:哭枯窟|ku3:苦|ku4:库裤酷绔喾|kua1:夸|kua3:垮|kua4:挎胯跨|kuai4:侩块快筷|kuan1:宽|kuan3:款|kuang1:匡筐|kuang2:狂|kuang4:况旷框眶矿|kui1:亏岿盔窥|kui2:奎葵魁|kui3:傀|kui4:愧溃馈|kun1:坤昆|kun3:捆|kun4:困|kuo4:廓扩括阔|la1:啦喇垃拉|la4:腊蜡辣|lai2:来莱|lai4:赖|lan2:兰婪岚拦栏澜篮蓝谰阑斓|lan3:懒揽缆览|lan4:滥烂|lang2:廊榔狼琅郎|lang3:朗|lang4:浪|lao1:捞|lao2:劳牢|lao3:佬姥老|lao4:涝烙酪|le4:乐勒|le5:了|lei2:镭雷|lei3:儡垒磊蕾|lei4:擂泪类累肋|leng2:棱楞|leng3:冷|li1:哩|li2:厘梨漓犁狸璃离篱黎鹂蓠嫠藜骊罹|li3:李理礼里鲤|li4:丽例俐傈利力励历厉吏栗沥痢砾立粒荔莉隶俪唳枥雳|lia3:俩|lian2:帘廉怜涟联莲连镰|lian3:敛脸|lian4:恋炼练链潋楝殓|liang2:凉梁粮粱良|liang3:两魉魎|liang4:亮晾谅辆量|liao2:僚嘹寥撩潦燎疗聊辽|liao4:廖撂料镣|lie4:列劣烈猎裂|lin1:拎|lin2:临林淋琳磷邻霖鳞麟粼嶙遴|lin3:凛|lin4:吝赁|ling2:伶凌灵玲羚菱铃陵零龄绫泠聆翎蛉苓瓴囹|ling3:岭领|ling4:令另|liu1:溜|liu2:刘榴流琉留瘤硫馏|liu3:柳|liu4:六|long2:咙珑窿笼聋隆龙胧栊茏|long3:垄拢陇|lou2:娄楼|lou3:搂篓|lou4:漏陋|lu2:卢庐炉芦颅|lu3:卤掳橹虏鲁|lu4:录戮潞碌禄赂路陆露鹭鹿麓|luan2:孪峦挛滦|luan3:卵|luan4:乱|lun1:抡|lun2:仑伦沦纶轮|lun4:论|luo2:箩罗萝螺逻锣骡|luo3:裸|luo4:洛络落骆珞荦摞|lv2:驴|lv3:侣吕屡履旅缕铝偻膂|lv4:律氯滤率绿虑|lve4:掠略|ma1:妈|ma2:麻|ma3:玛码蚂马|ma4:骂|ma5:吗嘛|mai2:埋|mai3:买|mai4:卖脉迈麦|man2:瞒蛮馒|man3:满|man4:慢曼漫蔓谩|mang2:忙氓盲芒茫|mang3:莽|mao1:猫|mao2:毛矛茅锚|mao3:卯铆|mao4:冒帽茂貌贸|me5:么|mei2:媒枚梅没煤玫眉酶霉湄楣莓|mei3:每美镁|mei4:妹媚寐昧魅袂|men1:闷|men2:门|men5:们|meng2:檬盟萌蒙朦瞢虻|meng3:猛锰|meng4:孟梦|mi1:眯|mi2:弥糜谜迷醚靡|mi3:米|mi4:密幂泌秘蜜觅|mian2:棉眠绵|mian3:免冕勉娩缅|mian4:面|miao2:描瞄苗|miao3:淼渺秒缈藐|miao4:妙庙|mie4:灭蔑|min2:民|min3:悯抿敏皿闽|ming2:名明茗螟铭鸣|ming4:命|miu4:谬|mo1:摸|mo2:摩摹模磨膜蘑魔|mo3:抹|mo4:墨寞末沫漠茉莫貉陌默|mou2:眸谋缪侔|mou3:某|mu3:亩姆拇母牡|mu4:募墓幕慕暮木牟牧目睦穆|na2:拿|na3:哪|na4:呐娜纳那钠|nai3:乃奶氖|nai4:奈耐|nan2:南男难|nang2:囊|nao2:挠|nao3:恼脑瑙|nao4:淖闹|ne5:呢|nei3:馁|nei4:内|nen4:嫩|neng2:能|ni1:妮|ni2:倪尼泥霓|ni3:你拟旎祢|ni4:匿溺腻逆|nian1:拈蔫|nian2:年粘|nian3:捻撵碾辗|nian4:念|niang2:娘|niang4:酿|niao3:鸟袅茑嬲|niao4:尿|nie1:捏|nie4:啮孽涅聂镊镍|nin2:您|ning2:凝宁柠狞|ning3:拧|ning4:泞佞|niu2:牛|niu3:扭纽钮|nong2:农浓脓侬哝|nong4:弄|nu2:奴|nu3:努|nu4:怒|nuan3:暖|nuo2:挪|nuo4:懦糯诺|nv3:女|nve4:疟虐|o1:喔噢|o2:哦|ou1:欧殴沤鸥|ou3:偶呕藕|pa1:啪趴|pa2:爬琶耙|pa4:帕怕|pai1:拍|pai2:徘排牌俳|pai4:派湃|pan1:攀潘|pan2:盘磐|pan4:判叛畔盼|pang1:乓|pang2:庞旁彷螃|pang3:耪|pang4:胖|pao1:抛|pao2:刨咆袍|pao3:跑|pao4:泡炮|pei1:呸胚醅|pei2:培裴赔陪|pei4:佩沛配珮帔旆|pen1:喷|pen2:盆|peng1:抨烹砰|peng2:彭朋棚澎硼篷膨蓬鹏|peng3:捧|peng4:碰|pi1:劈坯批披砒霹|pi2:啤毗琵疲皮脾貔鼙枇|pi3:匹痞|pi4:僻屁譬辟|pian1:偏篇|pian4:片骗|piao1:漂缥飘|piao2:瓢|piao4:票|pie1:瞥|pie3:撇|pin1:拼|pin2:贫频|pin3:品|pin4:聘|ping1:乒娉俜|ping2:凭坪屏平瓶苹萍评|po1:坡泼颇|po2:婆|po4:珀破粕迫魄|pou1:剖|pu1:扑|pu2:仆脯莆菩葡蒲|pu3:圃埔普朴浦谱|pu4:曝瀑铺|qi1:七凄妻戚期柒栖欺沏漆|qi2:其奇崎旗棋歧畦祁祈脐骑齐麒琪祺|qi3:乞企启岂起绮杞|qi4:器契弃气汽泣砌讫迄|qia1:掐|qia4:恰洽|qian1:仟千扦牵签谦迁钎铅|qian2:乾前潜钱钳黔|qian3:浅谴遣缱|qian4:堑嵌欠歉倩茜|qiang1:枪羌腔|qiang2:墙强蔷|qiang3:抢|qiang4:呛|qiao1:悄敲橇锹|qiao2:乔侨桥瞧憔谯樵|qiao3:巧|qiao4:俏峭撬窍翘鞘|qie2:茄|qie3:且|qie4:切怯窃|qin1:亲侵钦|qin2:勤擒琴禽秦芹|qin3:寝|qin4:沁|qing1:倾卿氢清轻青蜻圊|qing2:情擎晴氰|qing3:请顷|qing4:庆磬罄|qiong2:琼穷|qiu1:丘秋邱|qiu2:囚求泅球酋逑虬俅裘|qu1:区屈蛆趋躯驱岖祛|qu2:渠|qu3:取娶曲龋|qu4:去趣|quan1:圈|quan2:全拳权泉痊醛颧|quan3:犬绻|quan4:券劝|que1:炔缺|que2:瘸|que4:却榷确雀鹊|qun2:群裙|ran2:然燃|ran3:冉染|rang2:瓤|rang3:嚷壤攘|rang4:让|rao2:饶|rao3:扰|rao4:绕|re3:惹|re4:热|ren2:人仁壬|ren3:忍|ren4:任刃妊纫认韧|reng1:扔|reng2:仍|ri4:日|rong2:容戎溶熔绒茸荣蓉融嵘榕蝾|rong3:冗|rou2:揉柔|rou4:肉|ru2:儒如孺茹蠕|ru3:乳汝辱|ru4:入褥|ruan3:软阮|rui3:蕊|rui4:瑞锐|run4:润闰|ruo4:弱若偌箬|sa1:撒|sa3:洒|sa4:萨|sai1:塞腮鳃|sai4:赛|san1:三叁|san3:伞|san4:散|sang1:桑|sang3:嗓|sang4:丧|sao1:搔骚|sao3:嫂扫|se4:涩瑟色|sen1:森|seng1:僧|sha1:杀沙砂纱莎|sha2:啥|sha3:傻|sha4:厦煞|shai1:筛|shai4:晒|shan1:删山杉栅煽珊苫衫潸姗跚|shan3:闪陕|shan4:善扇擅汕缮膳赡|shang1:伤商墒觞殇熵|shang2:裳|shang3:晌赏|shang4:上尚|shao1:捎梢烧稍|shao2:勺芍韶|shao3:少|shao4:哨绍邵|she1:奢赊|she2:舌蛇|she4:射慑摄涉社舍设赦|shei2:谁|shen1:伸呻娠深申砷绅身|shen2:什神|shen3:婶审沈|shen4:慎渗甚肾|sheng1:升声牲生甥笙|sheng2:绳|sheng3:省|sheng4:剩圣盛胜|shi1:失尸师施湿狮虱诗|shi2:十实拾时石蚀识食|shi3:使史始屎矢驶|shi4:世事仕侍势嗜噬士室市式恃拭是柿氏示视誓试适逝释饰轼弑谥筮|shou1:收|shou3:守手首|shou4:兽受售寿授瘦|shu1:书叔抒枢梳殊淑疏舒蔬输|shu2:孰熟赎|shu3:属暑曙署薯蜀黍鼠|shu4:墅庶恕戍数术束树漱竖述|shua1:刷|shua3:耍|shuai1:摔衰|shuai3:甩|shuai4:帅蟀|shuan1:拴栓|shuang1:双霜|shuang3:爽|shui3:水|shui4:睡税|shun3:吮|shun4:瞬舜顺|shuo1:说|shuo4:朔烁硕|si1:丝司嘶思撕斯私咝厮缌澌锶|si3:死|si4:伺似嗣四寺巳肆饲俟涘祀驷|song1:松|song3:怂耸|song4:宋讼诵送颂|sou1:搜艘|sou3:擞|sou4:嗽|su1:苏酥|su2:俗|su4:僳塑宿溯粟素肃诉速夙愫谡|suan1:酸|suan4:算蒜|sui1:虽|sui2:绥隋随|sui3:髓|sui4:岁碎祟穗遂隧|sun1:孙|sun3:损笋|suo1:唆梭缩蓑|suo3:所琐索锁唢|ta1:他塌她它|ta3:塔獭|ta4:挞踏蹋|tai1:胎|tai2:台抬苔|tai4:太态汰泰酞|tan1:坍摊滩瘫贪|tan2:坛弹檀潭痰谈谭|tan3:坦毯袒|tan4:叹探炭碳|tang1:汤|tang2:唐堂塘搪棠糖膛|tang3:倘淌躺傥帑|tang4:烫趟|tao1:掏涛滔绦饕韬叨|tao2:桃淘萄逃陶|tao3:讨|tao4:套|te4:特|teng2:疼腾藤誊|ti1:剔梯踢锑|ti2:啼提蹄题醍缇鹈|ti3:体|ti4:剃嚏屉惕替涕倜|tian1:天添|tian2:填恬甜田|tian3:腆舔|tiao1:挑|tiao2:条迢|tiao4:眺跳|tie1:帖贴|tie3:铁|ting1:厅听汀烃|ting2:亭停庭廷蜓婷霆莛|ting3:挺艇|tong1:通|tong2:同彤桐瞳童酮铜|tong3:捅桶筒统|tong4:痛|tou1:偷|tou2:头投|tou4:透|tu1:凸秃突|tu2:图屠徒涂途|tu3:吐土|tu4:兔|tuan1:湍|tuan2:团|tui1:推|tui2:颓|tui3:腿|tui4:蜕褪退|tun1:吞|tun2:囤屯臀|tuo1:托拖脱|tuo2:陀驮驼鸵跎坨沱|tuo3:妥椭|tuo4:唾拓|wa1:哇挖洼蛙|wa2:娃|wa3:瓦|wa4:袜|wai1:歪|wai4:外|wan1:弯湾豌蜿剜|wan2:丸完烷玩顽纨芄|wan3:婉宛惋挽晚皖碗|wan4:万腕|wang1:汪|wang2:亡王|wang3:往枉网魍惘罔辋|wang4:妄忘旺望|wei1:危威巍微薇偎崴|wei2:唯围惟桅潍维违韦|wei3:伟伪委尾纬苇萎|wei4:为位卫味喂尉慰未渭畏胃蔚谓魏|wen1:温瘟|wen2:文纹蚊闻雯阌|wen3:吻稳紊|wen4:问|weng1:嗡翁|weng4:瓮|wo1:挝涡窝蜗倭莴|wo3:我|wo4:卧握斡沃|wu1:乌呜屋巫污诬钨|wu2:吴吾无梧毋芜唔蜈鹀|wu3:五伍侮午捂武舞鹉妩忤庑怃仵|wu4:务勿坞悟戊晤物误雾寤兀阢|xi1:兮吸嘻夕希息悉惜昔晰析汐溪烯熄熙牺犀矽硒稀膝西锡蟋唏羲曦熹蹊|xi2:习媳席檄袭|xi3:喜洗|xi4:戏系细隙|xia1:瞎虾|xia2:侠匣峡暇狭辖霞|xia4:下吓夏|xian1:仙先掀纤锨鲜|xian2:咸嫌弦涎舷衔贤闲|xian3:显铣险|xian4:县宪献现线羡腺限陷馅|xiang1:乡厢湘相箱襄镶香|xiang2:祥翔详|xiang3:享响想|xiang4:像向巷橡象项|xiao1:削宵消潇硝箫萧销霄|xiao2:淆|xiao3:小晓|xiao4:哮啸孝效校笑肖|xie1:些楔歇蝎|xie2:协挟携斜胁谐邪鞋偕撷勰|xie3:写|xie4:卸屑懈械榭泄泻蟹谢|xin1:心忻新欣芯薪辛锌|xin4:信衅|xing1:兴惺星猩腥|xing2:刑型形行邢|xing3:醒|xing4:姓幸性杏|xiong1:兄凶匈汹胸|xiong2:熊雄|xiu1:休修羞貅馐庥|xiu3:朽|xiu4:嗅秀绣袖锈|xu1:吁嘘墟戌虚需须|xu2:徐|xu3:许|xu4:叙婿序恤旭絮绪续蓄酗|xuan1:喧宣轩|xuan2:悬旋玄璇漩|xuan3:癣选|xuan4:眩绚泫炫楦|xue1:薛靴|xue2:学穴|xue3:雪|xue4:血|xun1:勋熏醺薰曛|xun2:寻巡循旬询洵峋浔恂|xun4:殉汛训讯迅逊驯|ya1:丫压押鸦鸭桠|ya2:崖涯牙芽蚜衙|ya3:哑雅|ya4:亚讶轧|ya5:呀|yan1:淹烟焉阉嫣鄢湮胭|yan2:严岩延檐沿炎盐研蜒言阎颜|yan3:奄掩演眼衍俨偃魇兖|yan4:厌咽唁堰宴彦焰燕砚艳谚雁验滟赝|yang1:央殃秧鸯|yang2:佯扬杨洋疡羊阳|yang3:仰养氧痒|yang4:样漾|yao1:妖腰邀|yao2:姚尧摇瑶窑谣遥|yao3:咬舀窈杳|yao4:耀药要钥|ye1:噎椰耶|ye2:爷|ye3:也冶野|ye4:业叶夜掖曳液腋页|yi1:一伊依医壹揖漪衣铱|yi2:仪夷姨宜彝沂疑移胰遗颐|yi3:乙以倚已椅矣蚁旖迤舣|yi4:义亦亿屹异役忆意抑易毅溢疫益绎翌翼肄臆艺裔议译诣谊逸邑|yin1:因姻殷茵阴音氤堙洇|yin2:吟寅淫银龈垠夤骃|yin3:尹引隐饮|yin4:印荫|ying1:婴应樱缨英莺鹰鹦璎嘤膺|ying2:盈荧莹萤营蝇赢迎|ying3:影颖|ying4:映硬|yo1:哟|yong1:佣庸拥痈臃雍|yong3:勇咏恿永泳涌蛹踊|yong4:用|you1:优幽忧悠|you2:尤油游犹由邮铀|you3:友有酉|you4:佑又右幼诱釉|yu1:淤迂|yu2:于余俞娱愉愚榆渔渝盂舆虞逾隅鱼瑜谀腴|yu3:与予宇屿禹羽语雨|yu4:喻域寓峪御愈欲浴狱玉育芋裕誉豫遇郁预驭|yuan1:冤渊鸳|yuan2:元原员园圆垣援源猿缘袁辕|yuan3:远|yuan4:怨愿苑院|yue1:曰约|yue4:岳悦月粤越跃阅|yun1:晕氲赟|yun2:云匀耘郧|yun3:允陨|yun4:孕蕴运酝韵|za1:匝|za2:杂砸|za3:咋|zai1:哉栽灾|zai3:仔宰载|zai4:再在|zan2:咱|zan3:攒|zan4:暂赞|zang1:脏赃|zang4:葬|zao1:糟遭|zao2:凿|zao3:早枣澡藻蚤|zao4:噪灶燥皂躁造|ze2:则择泽责|zei2:贼|zen3:怎|zeng1:增憎|zeng4:赠|zha1:喳扎渣|zha2:札铡闸|zha3:眨|zha4:乍柞榨炸诈|zhai1:摘斋|zhai2:宅翟|zhai3:窄|zhai4:债寨|zhan1:毡沾瞻詹|zhan3:展崭斩盏|zhan4:占战栈湛站绽蘸|zhang1:张彰樟漳章璋|zhang3:掌涨|zhang4:丈仗帐杖瘴胀账障|zhao1:招昭|zhao3:找沼|zhao4:兆召照罩肇赵|zhe1:遮|zhe2:哲折蛰辙|zhe3:者锗|zhe4:浙蔗这鹧|zhe5:着|zhen1:侦帧斟珍甄真砧臻贞针|zhen3:枕疹诊|zhen4:振镇阵震|zheng1:争征怔狰睁筝蒸峥钲铮|zheng3:拯整|zheng4:挣政正症证郑|zhi1:之只吱支枝汁知织肢脂芝蜘|zhi2:侄值执植殖直职|zhi3:址徵指旨止纸趾咫芷沚|zhi4:制峙帜志挚掷智治滞炙痔秩稚窒置至致质|zhong1:中忠盅终衷钟|zhong3:种肿|zhong4:仲众重|zhou1:周州洲粥舟诌|zhou2:轴|zhou3:帚肘|zhou4:咒宙昼皱骤|zhu1:朱株猪珠蛛诛诸|zhu2:烛竹逐|zhu3:主嘱拄渚煮瞩|zhu4:住助柱注祝筑著蛀贮铸驻伫苎炷|zhua1:抓|zhua3:爪|zhuai4:拽|zhuan1:专砖|zhuan3:转|zhuan4:撰篆赚|zhuang1:妆庄桩装|zhuang4:壮幢撞状|zhui1:椎追锥|zhui4:坠缀赘|zhun1:谆|zhun3:准|zhuo1:拙捉桌倬|zhuo2:卓啄浊灼琢茁酌镯擢濯|zi1:兹咨姿孜淄滋资|zi3:子滓籽紫|zi4:字渍自|zong1:宗棕综踪鬃|zong3:总|zong4:纵|zou1:邹|zou3:走|zou4:奏揍|zu1:租|zu2:卒族足|zu3:祖组诅阻俎|zuan3:纂|zuan4:钻|zui3:咀嘴|zui4:最罪醉|zun1:尊遵樽鳟|zuo2:昨|zuo3:佐左|zuo4:作做坐座|en4:嗯|ei4:欸诶|tie4:餮|e1:婀屙|ze4:仄昃啧帻|zan1:簪糌|tiao3:窕|cuo2:嵯痤鹾|cui3:璀璨|ming3:酩瞑|lou5:喽|bei5:呗|bo5:啵|lei5:嘞";

pub const PACKED_SINGING_POLYPHONE_PHRASES: &str = "一只|一日还:. . huan2|一曲|一朝:. zhao1|一行:. hang2|一行泪:. hang2 .|一行行:. hang2 hang2|一重:. chong2|七只|万重:. chong2|万重山:. chong2 .|三只|三更:. geng1|下降|不了情:. liao3 .|不少|不知不觉|不行|两只|两行:. hang2|两行泪:. hang2 .|为了|为什么|为你|为我|为谁|乐呵|乐器:yue4 .|乐园|乐坛:yue4 .|乐声:yue4 .|乐意|乐曲:yue4 .|乐观|乐趣|乐队:yue4 .|乐音:yue4 .|乐章:yue4 .|九重:. chong2|九重天:. chong2 .|了不起:liao3 bu5 .|了解:liao3 .|五更:. geng1|交响乐:. . yue4|享乐|今朝:. zhao1|仙乐:. yue4|以为:. wei2|传统|传记:zhuan4 .|伴着|似水|似的:shi4 .|便宜:pian2 yi5|保重|修行|假如|假期:jia4 .|健儿|偿还:. huan2|兄长:. zhang3|兴奋|兴趣:xing4 .|内行:. hang2|减少|凝重|几只|几重:. chong2|出发|出塞:. sai4|前行|力量|劫数|化为:. wei2|千行:. hang2|千行热泪:. hang2 . .|千重:. chong2|千重浪:. chong2 .|午觉:. jiao4|历数:. shu3|厚重|反应:. ying4|反省:. xing3|发现|发觉|古乐:. yue4|古都:. du1|只因:zhi3 .|只好:zhi3 .|只怕:zhi3 .|只愿:zhi3 .|只是:zhi3 .|只有:zhi3 .|只要:zhi3 .|只记:zhi3 .|只记今朝:zhi3 . . zhao1|只身|可乐|同行:. hang2|听着|命数|哭着|唐朝|商量:. liang5|喜乐|四海为家:. . wei2 .|回应:. ying4|因为|国乐:. yue4|塞北:sai4 .|塞外:sai4 .|声乐:. yue4|声调|外行:. hang2|多多少少|多少|天长地久|头发:. fa5|奉还:. huan2|奏乐:. yue4|女儿|好似|娱乐|婴儿|婵娟|子弹:. dan4|孩儿|安乐|宋朝|定数|宝藏:. zang4|宰相:. xiang4|家长:. zhang3|寒假:. jia4|对白|导弹:. dan4|将进酒:qiang1 . .|尊重|小曲|小调|少侠:shao4 .|少儿:shao4 .|少壮:shao4 .|少女:shao4 .|少年:shao4 .|少年行:shao4 . .|少数|少林:shao4 .|少爷:shao4 ye5|少见|少许|层层重重:. . chong2 chong2|山重水复:. chong2 . .|山高水长|师长:. zhang3|干净|干活:gan4 .|年少:. shao4|年长:. zhang3|庄重|应用:ying4 .|应该|弦乐:. yue4|弯曲:. qu1|弹唱|弹奏|弹琴|归还:. huan2|徘徊|忘不了:. . liao3|快乐|恰似|悄悄地:. . de5|悠长|患难:. nan4|情未了:. . liao3|情深义重|情长|惆怅|意气风发|慢慢地:. . de5|戏曲|成为:. wei2|成都:. du1|成长:. zhang3|执着:. zhuo2|投降:. xiang2|排行:. hang2|收藏|放假:. jia4|效率|教书:jiao1 .|教育|散发:. fa4|敬重|数一数:shu3 . shu3|数不尽:shu3 . .|数不清:shu3 . .|数九:shu3 .|数字|数学|数星星:shu3 . .|数着:shu3 .|数花朵:shu3 . .|数落:shu3 .|数量|方便|旅行|无数|明朝:. zhao1|明白|春燕|春眠不觉|暑假:. jia4|曲径:qu1 .|曲折:qu1 .|曲终人散|曲调|更加|更好|更深:geng1 .|更远|月白|有朝一日:. zhao1 . .|朝云:zhao1 .|朝代|朝向|朝圣|朝夕:zhao1 .|朝廷|朝思暮想:zhao1 . . .|朝拜|朝日:zhao1 .|朝晖:zhao1 .|朝暮:zhao1 .|朝朝暮暮:zhao1 zhao1 . .|朝气:zhao1 .|朝着|朝阳:zhao1 .|朝霞:zhao1 .|朝露:zhao1 .|未了:. liao3|李白|村长:. zhang3|来日方长|极乐|校长:. zhang3|次数|欢乐|歌曲|歌行|歌行体|民乐:. yue4|水长|汉朝|沉没:. mo4|沉着:. zhuo2|沉重|没有|沧海一声|沧茫|洁白|流行|测量:. liang2|浩渺|深重|淹没:. mo4|渐渐地:. . de5|漫长|潇湘|炸弹:. dan4|照我还:. . huan2|燕京:yan1 .|燕子:. zi5|燕山:yan1 .|独白|独行|率领:shuai4 .|王朝|珍重|琵琶|琵琶行|生还:. huan2|生长:. zhang3|男儿|男女老少:. . . shao4|白云|白发:. fa4|白天|白头|白昼|白月光|白衣|白雪|白露|白首|白鹭|皇朝|相伴|相依为命:. . wei2 .|相信|相守|相思|相见|相逢|相遇|看着|真相:. xiang4|着急:zhao2 .|着迷:zhao2 .|睡着:. zhao2|睡觉:. jiao4|知了:. liao3|知觉|磨难:. nan4|礼乐:. yue4|稀少|空调:. tiao2|笑着|等着|管弦乐:. . yue4|细数:. shu3|终不还:. . huan2|经过:. guo4|结束|结果:jie2 .|绵长|缥缈|缺少|老少:. shao4|自传:. zhuan4|舍不得:she3 bu5 .|船只|船长:. zhang3|花朝:. zhao1|苍白|苍茫|苦难:. nan4|蒹葭|蓝调|行业:hang2 .|行云|行云流水|行人|行列:hang2 .|行走|行长:hang2 zhang3|表白|西藏:. zang4|觉得|词曲|请假:. jia4|调和:tiao2 .|调整:tiao2 .|调查|调皮:tiao2 .|调节:tiao2 .|质量|走着|超过:. guo4|轻弹|轻轻地:. . de5|轻重|边塞:. sai4|过去:guo4 .|过程:guo4 .|返还:. huan2|还会|还俗:huan2 .|还剩|还在|还好|还家:huan2 .|还乡:huan2 .|还愿:huan2 .|还是:. shi5|还有|还能|还要|还记|还魂:huan2 .|远行|退还:. huan2|送行|适应:. ying4|通过:. guo4|都市:du1 .|配乐:. yue4|采样率|重启:chong2 .|重唱:chong2 .|重回:chong2 .|重复:chong2 .|重奏:chong2 .|重新:chong2 .|重来:chong2 .|重温:chong2 .|重演:chong2 .|重点|重现:chong2 .|重生:chong2 .|重聚:chong2 .|重要|重要重来:. . chong2 .|重返:chong2 .|重逢:chong2 .|重重:chong2 chong2|重量|重阳:chong2 .|重霄:chong2 .|银行:. hang2|银行行长:. hang2 hang2 zhang3|长久|长亭|长剑|长发:. fa4|长句|长句子:. . zi5|长叹|长城|长夜|长大:zhang3 .|长大长短:zhang3 . . .|长女:zhang3 .|长子:zhang3 .|长安|长幼:zhang3 .|长恨|长文|长文本|长文章|长歌|长江|长相依|长相守|长相思|长短|长空|长笛|长篇|长街|长袖|长路|长辈:zhang3 .|长远|长风|阑珊|院长:. zhang3|隆重|随着|难忘|难舍:. she3|难过:. guo4|青发:. fa4|静静地:. . de5|面朝|音乐:. yue4|音乐快乐:. yue4 . .|音调|频率|风调雨顺:. tiao2 . .|飞燕|飞行|首都:. du1|高兴:. xing4|鹤发:. fa4|黑发:. fa4|中状元:zhong4 zhuang4 yuan2|中举:zhong4 ju3|中标:zhong4 biao1|中奖:zhong4 jiang3|命中:ming4 zhong4|看中:kan4 zhong4|打中:da3 zhong4|猜中:cai1 zhong4|选中:xuan3 zhong4|着红袍:zhuo2 hong2 pao2|穿着:chuan1 zhuo2|衣着:yi1 zhuo2|着装:zhuo2 zhuang1|着落:zhuo2 luo4|着陆:zhuo2 lu4|着手:zhuo2 shou3|着眼:zhuo2 yan3|着重:zhuo2 zhong4|着实:zhuo2 shi2|着火:zhao2 huo3|着凉:zhao2 liang2|女驸马:nv3 fu4 ma3|为救:wei4 jiu4|作为:zuo4 wei2|视为:shi4 wei2|称为:cheng1 wei2|变为:bian4 wei2|沦为:lun2 wei2|灾难:zai1 nan4|遇难:yu4 nan4|避难:bi4 nan4|落难:luo4 nan4|逃难:tao2 nan4|空难:kong1 nan4|海难:hai3 nan4|受难:shou4 nan4|大难:da4 nan4|难民:nan4 min2|困难:kun4 nan2|艰难:jian1 nan2|为难:wei2 nan2|难受:nan2 shou4|难道:nan2 dao4|难免:nan2 mian3|难得:nan2 de2|目的:mu4 di4|标的:biao1 di4|众矢之的:zhong4 shi3 zhi1 di4|有的放矢:you3 di4 fang4 shi3|的确:di2 que4|飞快地:fei1 kuai4 de5|高兴地:gao1 xing4 de5|认真地:ren4 zhen1 de5|默默地:mo4 mo4 de5|深深地:shen1 shen1 de5|好好地:hao3 hao3 de5|得到:de2 dao4|获得:huo4 de2|取得:qu3 de2|赢得:ying2 de2|值得:zhi2 de2|心得:xin1 de2|懂得:dong3 de5|记得:ji4 de5|不得:bu4 de2|不得了:bu4 de2 liao3|来得及:lai2 de5 ji2|总得:zong3 dei3|非得:fei1 dei3|必须得:bi4 xu1 dei3|还得去:hai2 dei3 qu4|跑得快:pao3 de5 kuai4|说得好:shuo1 de5 hao3|唱得好:chang4 de5 hao3|受不了:shou4 bu5 liao3|大不了:da4 bu4 liao3|了结:liao3 jie2|了却:liao3 que4|了断:liao3 duan4|一目了然:yi1 mu4 liao3 ran2|部长:bu4 zhang3|市长:shi4 zhang3|省长:sheng3 zhang3|县长:xian4 zhang3|组长:zu3 zhang3|班长:ban1 zhang3|队长:dui4 zhang3|厂长:chang3 zhang3|站长:zhan4 zhang3|馆长:guan3 zhang3|大夫:dai4 fu5";

pub const PACKED_CITATION_PHRASE_OVERRIDES: &str = "一个:. .|一天:. .|一起:. .|上海:. .|不去:. .|不对:. .|不是:. .|不要:. .|不错:. .|世界:. .|东西:. .|中国:. .|买水果:. . .|了不起:liao3 . .|今天:. .|他们:. men2|你们:. men2|你好:. .|便宜:pian2 .|先生:. .|公园:. .|其实:. .|准备:. .|北京:. .|厉害:. .|名字:. .|咱们:. men2|商量:. liang2|喜欢:. .|地方:. .|天气:. .|头发:. fa4|她们:. men2|妈妈:. .|姑娘:. .|孩子:. .|它们:. men2|容易:. .|少爷:shao4 .|展览馆:. . .|我们:. men2|我很好:. . .|散步:. .|日子:. .|时候:. .|普通话:. . .|朋友:. .|柿子:. .|桌子:. .|椅子:. .|燕子:. .|爸爸:. .|现在:. .|玻璃:. .|知道:. .|纸老虎:. . .|舍不得:she3 . de2|葡萄:. .|裙子:. .|觉得:. de2|解决:. .|还是:. .|这个:. .|那个:. .|长句子:. . .|问题:. .";

pub const PACKED_SPEECH_NEUTRAL_PHRASE_OVERRIDES: &str = "一个:. .|一天:. .|一起:. .|上海:. .|不去:. .|不对:. .|不是:. .|不要:. .|不错:. .|世界:. .|东西:. xi5|中国:. .|买水果:. . .|什么:. .|今天:. .|他们:. .|你们:. .|你好:. .|先生:. sheng5|公园:. .|其实:. .|准备:. .|北京:. .|厉害:. .|名字:. zi5|听不见:. bu5 .|咱们:. .|喜欢:. huan5|地方:. fang5|天气:. .|她们:. .|妈妈:. ma5|姑娘:. niang5|孩子:. zi5|它们:. .|容易:. .|对不起:. bu5 .|展览馆:. . .|差不多:. bu5 .|怎么:. .|我们:. .|我很好:. . .|散步:. .|日子:. zi5|时候:. hou5|明白:. bai5|普通话:. . .|朋友:. you5|来不及:. bu5 .|柿子:. zi5|桌子:. zi5|椅子:. zi5|爸爸:. ba5|现在:. .|玻璃:. li5|看不见:. bu5 .|知道:. dao5|纸老虎:. . .|葡萄:. tao5|裙子:. zi5|解决:. .|还是:. .|这个:. ge5|这么:. .|那个:. ge5|那么:. .|问题:. .";

pub const SINGING_SINGLE_CHAR_OVERRIDES: &[(char, &str)] = &[
    ('只', "zhi3"),
    ('朝', "zhao1"),
    ('塞', "sai4"),
    ('过', "guo4"),
    ('啊', "a1"),
    ('呀', "ya1"),
];

pub const CITATION_SINGLE_CHAR_OVERRIDES: &[(char, &str)] = &[('过', "guo4"), ('啊', "a1")];

pub const POLYPHONE_CANDIDATES: &[(char, &[&str])] = &[
    ('行', &["xing2", "hang2", "hang4", "heng2"]),
    ('长', &["chang2", "zhang3"]),
    ('乐', &["le4", "yue4"]),
    ('重', &["zhong4", "chong2"]),
    ('少', &["shao3", "shao4"]),
    ('难', &["nan2", "nan4"]),
    ('还', &["hai2", "huan2"]),
    ('着', &["zhe5", "zhao2", "zhuo2", "zhao1"]),
    ('了', &["le5", "liao3"]),
    ('的', &["de5", "di4", "di2"]),
    ('地', &["di4", "de5"]),
    ('得', &["de5", "de2", "dei3"]),
    ('一', &["yi1", "yi2", "yi4"]),
    ('不', &["bu4", "bu2", "bu5"]),
    ('大', &["da4", "dai4"]),
    ('中', &["zhong1", "zhong4"]),
    ('为', &["wei4", "wei2"]),
    ('朝', &["chao2", "zhao1"]),
    ('数', &["shu4", "shu3", "shuo4"]),
    ('只', &["zhi1", "zhi3"]),
    ('发', &["fa1", "fa4"]),
    ('都', &["dou1", "du1"]),
    ('相', &["xiang1", "xiang4"]),
    ('传', &["chuan2", "zhuan4"]),
    ('弹', &["tan2", "dan4"]),
    ('降', &["jiang4", "xiang2"]),
    ('假', &["jia3", "jia4"]),
    ('调', &["diao4", "tiao2"]),
    ('量', &["liang4", "liang2"]),
    ('率', &["lv4", "shuai4"]),
    ('便', &["bian4", "pian2"]),
    ('盛', &["sheng4", "cheng2"]),
    ('省', &["sheng3", "xing3"]),
    ('参', &["can1", "shen1", "cen1"]),
    ('差', &["cha4", "cha1", "chai1", "ci1"]),
    ('藏', &["cang2", "zang4"]),
    ('塞', &["sai1", "sai4", "se4"]),
    ('燕', &["yan4", "yan1"]),
    ('曲', &["qu3", "qu1"]),
    ('更', &["geng4", "geng1"]),
    ('似', &["si4", "shi4"]),
    ('没', &["mei2", "mo4"]),
    ('觉', &["jue2", "jiao4"]),
    ('解', &["jie3", "jie4", "xie4"]),
    ('兴', &["xing1", "xing4"]),
    ('应', &["ying1", "ying4"]),
    ('给', &["gei3", "ji3"]),
    ('好', &["hao3", "hao4"]),
    ('看', &["kan4", "kan1"]),
    ('教', &["jiao4", "jiao1"]),
    ('正', &["zheng4", "zheng1"]),
    ('处', &["chu4", "chu3"]),
    ('分', &["fen1", "fen4"]),
    ('干', &["gan1", "gan4"]),
    ('空', &["kong1", "kong4"]),
    ('种', &["zhong3", "zhong4"]),
    ('转', &["zhuan3", "zhuan4"]),
    ('背', &["bei4", "bei1"]),
    ('称', &["cheng1", "chen4"]),
    ('倒', &["dao3", "dao4"]),
    ('担', &["dan1", "dan4"]),
    ('当', &["dang1", "dang4"]),
    ('斗', &["dou4", "dou3"]),
    ('度', &["du4", "duo2"]),
    ('恶', &["e4", "wu4", "e3"]),
    ('缝', &["feng4", "feng2"]),
    ('供', &["gong4", "gong1"]),
    ('冠', &["guan1", "guan4"]),
    ('划', &["hua4", "hua2"]),
    ('晃', &["huang4", "huang3"]),
    ('会', &["hui4", "kuai4"]),
    ('奇', &["qi2", "ji1"]),
    ('几', &["ji3", "ji1"]),
    ('系', &["xi4", "ji4"]),
    ('结', &["jie2", "jie1"]),
    ('尽', &["jin4", "jin3"]),
    ('禁', &["jin4", "jin1"]),
    ('劲', &["jin4", "jing4"]),
    ('卷', &["juan4", "juan3"]),
    ('壳', &["ke2", "qiao4"]),
    ('露', &["lu4", "lou4"]),
    ('落', &["luo4", "lao4", "la4"]),
    ('模', &["mo2", "mu2"]),
    ('抹', &["mo3", "mo4", "ma1"]),
    ('宁', &["ning2", "ning4"]),
    ('弄', &["nong4", "long4"]),
    ('迫', &["po4", "pai3"]),
    ('铺', &["pu4", "pu1"]),
    ('强', &["qiang2", "qiang3", "jiang4"]),
    ('切', &["qie4", "qie1"]),
    ('亲', &["qin1", "qing4"]),
    ('圈', &["quan1", "juan4"]),
    ('撒', &["sa1", "sa3"]),
    ('散', &["san4", "san3"]),
    ('丧', &["sang4", "sang1"]),
    ('扫', &["sao3", "sao4"]),
    ('扇', &["shan4", "shan1"]),
    ('舍', &["she4", "she3"]),
    ('什', &["shen2", "shi2"]),
    ('识', &["shi2", "zhi4"]),
    ('宿', &["su4", "xiu3", "xiu4"]),
    ('挑', &["tiao1", "tiao3"]),
    ('帖', &["tie1", "tie3", "tie4"]),
    ('吐', &["tu3", "tu4"]),
    ('吓', &["xia4", "he4"]),
    ('鲜', &["xian1", "xian3"]),
    ('削', &["xiao1", "xue1"]),
    ('血', &["xue4", "xie3"]),
    ('咽', &["yan4", "yan1", "ye4"]),
    ('饮', &["yin3", "yin4"]),
    ('载', &["zai3", "zai4"]),
    ('脏', &["zang1", "zang4"]),
    ('扎', &["zha1", "za1", "zha2"]),
    ('占', &["zhan4", "zhan1"]),
    ('折', &["zhe2", "zhe1", "she2"]),
    ('挣', &["zheng4", "zheng1"]),
    ('钻', &["zuan4", "zuan1"]),
    ('作', &["zuo4", "zuo1"]),
    ('过', &["guo5", "guo4"]),
    ('啊', &["a5", "a1"]),
    ('呀', &["ya5", "ya1"]),
    ('吗', &["ma5", "ma3"]),
    ('呢', &["ne5", "ni2"]),
    ('吧', &["ba5", "ba1"]),
];

static SPEECH_CHAR_MAP: OnceLock<HashMap<char, &'static str>> = OnceLock::new();
static CITATION_CHAR_MAP: OnceLock<HashMap<char, &'static str>> = OnceLock::new();
static SINGING_CHAR_MAP: OnceLock<HashMap<char, &'static str>> = OnceLock::new();
static SINGING_PHRASES: OnceLock<HashMap<String, Vec<String>>> = OnceLock::new();
static SINGING_BUCKETS: OnceLock<[Vec<String>; 3]> = OnceLock::new();
static SPEECH_NEUTRAL_PHRASES: OnceLock<HashMap<String, Vec<String>>> = OnceLock::new();
static SPEECH_NEUTRAL_KEYS: OnceLock<Vec<String>> = OnceLock::new();
static CITATION_PHRASES: OnceLock<HashMap<String, Vec<String>>> = OnceLock::new();
static CITATION_KEYS: OnceLock<Vec<String>> = OnceLock::new();
static POLYPHONE_MAP: OnceLock<HashMap<char, &'static [&'static str]>> = OnceLock::new();

pub fn get_polyphone_candidates(ch: char) -> Option<&'static [&'static str]> {
    let map = POLYPHONE_MAP.get_or_init(|| {
        let mut m = HashMap::with_capacity(POLYPHONE_CANDIDATES.len());
        for &(c, arr) in POLYPHONE_CANDIDATES {
            m.insert(c, arr);
        }
        m
    });
    map.get(&ch).copied()
}

pub fn get_builtin_hanzi_map(lexical_neutral_tone: bool) -> &'static HashMap<char, &'static str> {
    let speech = SPEECH_CHAR_MAP.get_or_init(|| {
        let mut m = HashMap::with_capacity(9000);
        // Load extended 8,105+ Hanzi table first, then let original PACKED_BUILTIN_HANZI
        // take precedence so existing curated tones are 100% preserved.
        for packed in [PACKED_EXTRA_HANZI, PACKED_BUILTIN_HANZI] {
            for grp in packed.split('|') {
                if let Some((py, chars)) = grp.split_once(':') {
                    if !py.is_empty() {
                        for ch in chars.chars() {
                            m.insert(ch, py);
                        }
                    }
                }
            }
        }
        m
    });
    if lexical_neutral_tone {
        return speech;
    }
    CITATION_CHAR_MAP.get_or_init(|| {
        let mut m = speech.clone();
        for &(ch, py) in CITATION_SINGLE_CHAR_OVERRIDES {
            m.insert(ch, py);
        }
        m
    })
}

#[inline]
pub fn lookup_builtin_hanzi_char(
    map: &HashMap<char, &'static str>,
    ch: char,
) -> Option<&'static str> {
    if let Some(&py) = map.get(&ch) {
        return Some(py);
    }
    let simp = trad_to_simp_char(ch);
    if simp != ch {
        return map.get(&simp).copied();
    }
    None
}

pub fn get_builtin_singing_hanzi_map() -> &'static HashMap<char, &'static str> {
    SINGING_CHAR_MAP.get_or_init(|| {
        let mut m = get_builtin_hanzi_map(true).clone();
        for &(ch, py) in SINGING_SINGLE_CHAR_OVERRIDES {
            m.insert(ch, py);
        }
        m
    })
}

fn unpack_phrase_string_into(
    packed: &str,
    base_char_map: &HashMap<char, &'static str>,
    target: &mut HashMap<String, Vec<String>>,
) {
    if packed.is_empty() {
        return;
    }
    for entry in packed.split('|') {
        let (phrase, raw_parts): (&str, Vec<&str>) = match entry.split_once(':') {
            Some((p, r)) if !p.is_empty() => (p, r.split(' ').collect()),
            _ => (entry, Vec::new()),
        };
        let chars: Vec<char> = phrase.chars().collect();
        let mut resolved = Vec::with_capacity(chars.len());
        for (k, &ch) in chars.iter().enumerate() {
            let tok = raw_parts.get(k).copied().unwrap_or(".");
            if tok == "." {
                resolved.push((*base_char_map.get(&ch).unwrap_or(&"a1")).to_string());
            } else {
                resolved.push(tok.to_string());
            }
        }
        target.insert(phrase.to_string(), resolved);
    }
}

pub fn get_builtin_singing_polyphone_phrases() -> &'static HashMap<String, Vec<String>> {
    SINGING_PHRASES.get_or_init(|| {
        let base = get_builtin_hanzi_map(true);
        let mut dict = HashMap::with_capacity(3200);
        unpack_phrase_string_into(PACKED_EXTRA_POLYPHONE_PHRASES, base, &mut dict);
        unpack_phrase_string_into(PACKED_SINGING_POLYPHONE_PHRASES, base, &mut dict);
        dict
    })
}

pub fn get_builtin_singing_phrase_buckets() -> &'static [Vec<String>; 3] {
    SINGING_BUCKETS.get_or_init(|| {
        let phrases = get_builtin_singing_polyphone_phrases();
        let mut b4 = Vec::new();
        let mut b3 = Vec::new();
        let mut b2 = Vec::new();
        for k in phrases.keys() {
            match k.chars().count() {
                4 => b4.push(k.clone()),
                3 => b3.push(k.clone()),
                2 => b2.push(k.clone()),
                _ => {}
            }
        }
        b4.sort();
        b3.sort();
        b2.sort();
        [b4, b3, b2]
    })
}

pub fn get_builtin_speech_phrases(
    lexical_neutral_tone: bool,
) -> &'static HashMap<String, Vec<String>> {
    if lexical_neutral_tone {
        return SPEECH_NEUTRAL_PHRASES.get_or_init(|| {
            let base = get_builtin_hanzi_map(true);
            let mut dict = get_builtin_singing_polyphone_phrases().clone();
            unpack_phrase_string_into(PACKED_SPEECH_NEUTRAL_PHRASE_OVERRIDES, base, &mut dict);
            dict
        });
    }
    CITATION_PHRASES.get_or_init(|| {
        let base = get_builtin_hanzi_map(true);
        let mut dict = get_builtin_singing_polyphone_phrases().clone();
        unpack_phrase_string_into(PACKED_CITATION_PHRASE_OVERRIDES, base, &mut dict);
        dict
    })
}

pub fn get_builtin_speech_phrase_keys(lexical_neutral_tone: bool) -> &'static [String] {
    if lexical_neutral_tone {
        return SPEECH_NEUTRAL_KEYS.get_or_init(|| {
            let mut keys: Vec<String> = get_builtin_speech_phrases(true).keys().cloned().collect();
            keys.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
            keys
        });
    }
    CITATION_KEYS.get_or_init(|| {
        let mut keys: Vec<String> = get_builtin_speech_phrases(false).keys().cloned().collect();
        keys.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
        keys
    })
}

#[inline]
fn is_numeral_char(ch: char) -> bool {
    matches!(
        ch,
        '一' | '二'
            | '两'
            | '三'
            | '四'
            | '五'
            | '六'
            | '七'
            | '八'
            | '九'
            | '十'
            | '百'
            | '千'
            | '万'
            | '几'
            | '多'
            | '数'
    )
}

pub fn apply_contextual_polyphone_rules(chars: &[char], pinyins: &mut [String], locked: &[bool]) {
    let n = chars.len();
    for i in 0..n {
        if locked[i] {
            continue;
        }
        let ch = chars[i];
        let prev = if i > 0 { Some(chars[i - 1]) } else { None };
        let next = if i + 1 < n { Some(chars[i + 1]) } else { None };

        match ch {
            '数' => {
                if let Some(nx) = next {
                    if "星花月羊人鸟船帆雁云山树叶滴声步点钱着一清尽".contains(nx)
                    {
                        pinyins[i] = "shu3".to_string();
                        continue;
                    }
                }
                if let Some(pv) = prev {
                    if "无多少定命劫次礼".contains(pv) {
                        pinyins[i] = "shu4".to_string();
                    }
                }
            }
            '长' => {
                let next_hit = next.is_some_and(|nx| "大辈子女幼官老".contains(nx));
                let prev_hit = prev.is_some_and(|pv| {
                    "成生年船行家校村院师兄首消助部市省县组班队厂站馆".contains(pv)
                });
                if next_hit || prev_hit {
                    pinyins[i] = "zhang3".to_string();
                } else {
                    pinyins[i] = "chang2".to_string();
                }
            }
            '朝' => {
                let chao_next = next.is_some_and(|nx| "着向拜圣廷代野".contains(nx));
                let chao_prev = prev.is_some_and(|pv| "唐汉宋元清皇王面北南东".contains(pv));
                let zhao_next = next.is_some_and(|nx| "霞阳露气夕暮晖日云雪辞".contains(nx));
                let zhao_prev = prev.is_some_and(|pv| "今明一花历连".contains(pv));
                if chao_next || chao_prev {
                    pinyins[i] = "chao2".to_string();
                } else if zhao_next || zhao_prev {
                    pinyins[i] = "zhao1".to_string();
                }
            }
            '重' => {
                let prev_num = prev.is_some_and(is_numeral_char);
                let next_chong =
                    next.is_some_and(|nx| "逢来温现启演唱奏阳霄回返聚生新复山浪云叠".contains(nx));
                if prev_num || next_chong {
                    pinyins[i] = "chong2".to_string();
                } else {
                    pinyins[i] = "zhong4".to_string();
                }
            }
            '行' => {
                let num_line = prev.is_some_and(is_numeral_char)
                    && next.is_none_or(|nx| "泪雁鹭树字诗柳".contains(nx));
                let prev_hang = prev.is_some_and(|pv| "银同内外排各".contains(pv));
                let next_hang = next.is_some_and(|nx| "业列家".contains(nx));
                if num_line || prev_hang || next_hang {
                    pinyins[i] = "hang2".to_string();
                } else {
                    pinyins[i] = "xing2".to_string();
                }
            }
            '还' => {
                let next_huan = next.is_some_and(|nx| "乡家俗魂愿债原款钱".contains(nx));
                let prev_huan =
                    next.is_none() && prev.is_some_and(|pv| "日我不未归生奉退返偿".contains(pv));
                if next_huan || prev_huan {
                    pinyins[i] = "huan2".to_string();
                } else {
                    pinyins[i] = "hai2".to_string();
                }
            }
            '少' => {
                let next_shao4 = next.is_some_and(|nx| "年女壮侠爷妇林儿校将尉".contains(nx));
                let prev_shao4 = prev.is_some_and(|pv| "年老".contains(pv));
                if next_shao4 || prev_shao4 {
                    pinyins[i] = "shao4".to_string();
                } else {
                    pinyins[i] = "shao3".to_string();
                }
            }
            '乐' => {
                let prev_yue = prev.is_some_and(|pv| "音民古仙奏配声弦国礼器".contains(pv));
                let next_yue = next.is_some_and(|nx| "曲章器队声坛音谱理团".contains(nx));
                if prev_yue || next_yue {
                    pinyins[i] = "yue4".to_string();
                } else {
                    pinyins[i] = "le4".to_string();
                }
            }
            '难' => {
                let prev_nan4 =
                    prev.is_some_and(|pv| "苦磨患灾遇避落逃空海矿受殉责发大国".contains(pv));
                let next_nan4 = next.is_some_and(|nx| "民友属".contains(nx));
                if prev_nan4 || next_nan4 {
                    pinyins[i] = "nan4".to_string();
                } else {
                    pinyins[i] = "nan2".to_string();
                }
            }
            '地' => {
                if i >= 2 && chars[i - 1] == chars[i - 2] {
                    pinyins[i] = "de5".to_string();
                } else if let Some(pv) = prev {
                    if "慢快轻轻静静默默深深好好认真高兴飞快迅速不断渐渐悄悄慢慢仔细".contains(pv)
                        && next.is_some_and(|nx| !"方球面区图震铁址铁主位域势".contains(nx))
                    {
                        // Leave default unless AB地 adverbial pattern
                        if i >= 2
                            && matches!(
                                (chars[i - 2], chars[i - 1]),
                                ('认', '真')
                                    | ('仔', '细')
                                    | ('迅', '速')
                                    | ('不', '断')
                                    | ('飞', '快')
                                    | ('高', '兴')
                                    | ('安', '静')
                                    | ('耐', '心')
                                    | ('热', '情')
                                    | ('激', '动')
                                    | ('紧', '张')
                                    | ('轻', '松')
                            )
                        {
                            pinyins[i] = "de5".to_string();
                        }
                    }
                }
            }
            '得' => {
                if prev.is_some_and(|pv| "总非须必还就只".contains(pv))
                    && next.is_some_and(|nx| !"到分罪力体意利失知".contains(nx))
                {
                    pinyins[i] = "dei3".to_string();
                } else if next.is_some_and(|nx| "到分罪力体意利失知胜".contains(nx))
                    || prev.is_some_and(|pv| "获取值赢心难不求".contains(pv))
                {
                    pinyins[i] = "de2".to_string();
                }
            }
            '为' => {
                let prev_wei2 =
                    prev.is_some_and(|pv| "成作视称变化沦作以认行修人无所".contains(pv));
                let next_wei2 = next.is_some_and(|nx| "人难止主先首期善恶".contains(nx));
                let next_wei4 = next.is_some_and(|nx| "了什何谁我你他她此着救".contains(nx));
                if next_wei4 {
                    pinyins[i] = "wei4".to_string();
                } else if prev_wei2 || next_wei2 {
                    pinyins[i] = "wei2".to_string();
                }
            }
            '发' => {
                let prev_fa4 =
                    prev.is_some_and(|pv| "头白黑青长短卷理美染烫洗剪鹤须银华披脱".contains(pv));
                let next_fa4 = next.is_some_and(|nx| "型丝廊梢夹际卡胶".contains(nx));
                if prev_fa4 || next_fa4 {
                    pinyins[i] = "fa4".to_string();
                }
            }
            '都' => {
                let prev_du1 = prev.is_some_and(|pv| "首古成故帝魔建迁京国".contains(pv));
                let next_du1 = next.is_some_and(|nx| "市城会督".contains(nx));
                if prev_du1 || next_du1 {
                    pinyins[i] = "du1".to_string();
                }
            }
            '调' => {
                let prev_tiao2 = prev.is_some_and(|pv| "空协烹微烹".contains(pv));
                let next_tiao2 = next.is_some_and(|nx| "整节和皮味料解剂试养色理停".contains(nx));
                if prev_tiao2 || next_tiao2 {
                    pinyins[i] = "tiao2".to_string();
                }
            }
            '干' => {
                let next_gan4 = next.is_some_and(|nx| "部活事嘛啥架劲脆线渠涉扰".contains(nx));
                let prev_gan4 = prev.is_some_and(|pv| "才骨能主躯树枝实苦埋".contains(pv));
                if next_gan4 || prev_gan4 {
                    pinyins[i] = "gan4".to_string();
                }
            }
            '空' => {
                let next_kong4 = next.is_some_and(|nx| "地白缺闲余格槽隙位儿".contains(nx));
                let prev_kong4 = prev.is_some_and(|pv| "有抽没腾留填".contains(pv));
                if next_kong4 || prev_kong4 {
                    pinyins[i] = "kong4".to_string();
                }
            }
            '种' => {
                let next_zhong4 = next.is_some_and(|nx| "树花草菜地田植粮瓜豆果麦稻".contains(nx));
                let prev_zhong4 = prev.is_some_and(|pv| "播耕栽移试广".contains(pv));
                if next_zhong4 || prev_zhong4 {
                    pinyins[i] = "zhong4".to_string();
                }
            }
            '倒' => {
                let next_dao4 = next.is_some_and(|nx| "车水茶酒立霉退流转影挂计悬贴".contains(nx));
                let prev_dao4 = prev.is_some_and(|pv| "颠倾反".contains(pv));
                if next_dao4 || prev_dao4 {
                    pinyins[i] = "dao4".to_string();
                }
            }
            '血' => {
                let prev_xie3 = prev.is_some_and(|pv| "流抽验献补止放吐咳出".contains(pv));
                let next_xie3 = next.is_some_and(|nx| "块丝淋".contains(nx));
                if prev_xie3 || next_xie3 {
                    pinyins[i] = "xie3".to_string();
                }
            }
            '给' => {
                let prev_ji3 = prev.is_some_and(|pv| "供自配补薪".contains(pv));
                let next_ji3 = next.is_some_and(|nx| "予养".contains(nx));
                if prev_ji3 || next_ji3 {
                    pinyins[i] = "ji3".to_string();
                }
            }
            '白' => {
                pinyins[i] = "bai2".to_string();
            }
            _ => {}
        }
    }
}
